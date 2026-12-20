use std::str::FromStr;
use std::sync::{Arc, RwLock};

use clipboard_core::{ClipboardContent, ClipboardItem, ClipboardProvider};
use clipboard_storage::{
    ClipboardStorage, DashboardStats, DuplicatePolicy, InsertOutcome, ItemFilter, StoredItem,
};
use serde::{Deserialize, Serialize};
use shortcuts::{GlobalShortcutExt, Shortcut};
use tauri::{AppHandle, Emitter, Manager, State};
use uuid::Uuid;

/// Shared application state exposed to Tauri commands and background tasks.
pub struct AppState {
    pub storage: Arc<ClipboardStorage>,
    pub provider: Arc<dyn ClipboardProvider>,
    pub duplicate_policy: Arc<RwLock<DuplicatePolicy>>,
}

/// Tracks the shortcut currently registered with the operating system.
pub struct ShortcutState {
    popup_shortcut: RwLock<String>,
}

impl Default for ShortcutState {
    fn default() -> Self {
        Self {
            popup_shortcut: RwLock::new(shortcuts::DEFAULT_POPUP_SHORTCUT.to_string()),
        }
    }
}

#[derive(Deserialize, Serialize)]
struct ShortcutConfig {
    popup_shortcut: String,
}

fn shortcut_config_path<R: tauri::Runtime>(app: &AppHandle<R>) -> Result<std::path::PathBuf, String> {
    app.path()
        .app_config_dir()
        .map(|dir| dir.join("shortcuts.json"))
        .map_err(|error| format!("could not locate the app settings directory: {error}"))
}

/// Reads the native shortcut preference. This is intentionally separate from
/// the webview's local storage so it is available before the Wayland portal
/// creates its session during startup.
pub fn saved_popup_shortcut<R: tauri::Runtime>(app: &AppHandle<R>) -> Option<String> {
    let path = shortcut_config_path(app).ok()?;
    let contents = std::fs::read_to_string(path).ok()?;
    let config: ShortcutConfig = serde_json::from_str(&contents).ok()?;
    Shortcut::from_str(&config.popup_shortcut).ok()?;
    Some(config.popup_shortcut)
}

fn save_popup_shortcut<R: tauri::Runtime>(app: &AppHandle<R>, shortcut: &str) -> Result<(), String> {
    let path = shortcut_config_path(app)?;
    let parent = path.parent().ok_or_else(|| "invalid app settings path".to_string())?;
    std::fs::create_dir_all(parent)
        .map_err(|error| format!("could not create the app settings directory: {error}"))?;
    let contents = serde_json::to_string(&ShortcutConfig {
        popup_shortcut: shortcut.to_string(),
    })
    .map_err(|error| format!("could not serialize shortcut settings: {error}"))?;
    std::fs::write(path, contents)
        .map_err(|error| format!("could not save shortcut settings: {error}"))
}

impl AppState {
    pub fn new(storage: Arc<ClipboardStorage>, provider: Arc<dyn ClipboardProvider>) -> Self {
        Self {
            storage,
            provider,
            duplicate_policy: Arc::new(RwLock::new(DuplicatePolicy::Bump)),
        }
    }

    pub fn current_policy(&self) -> DuplicatePolicy {
        *self
            .duplicate_policy
            .read()
            .expect("duplicate_policy lock poisoned")
    }
}

/// Persists a newly captured clipboard item into SQLite.
///
/// Updates `item.id` when an existing duplicate is bumped so downstream
/// listeners (such as the UI) reference the canonical database row ID.
/// Returns `Ok(true)` if the item should be emitted to listeners, or
/// `Ok(false)` when ignored by `DuplicatePolicy::Ignore`.
pub fn persist_captured_item(
    storage: &ClipboardStorage,
    item: &mut ClipboardItem,
    policy: DuplicatePolicy,
) -> Result<bool, String> {
    let outcome = storage
        .insert_item(item, policy)
        .map_err(|e| e.to_string())?;

    match outcome {
        InsertOutcome::Inserted(_) => Ok(true),
        InsertOutcome::Bumped(existing_id) => {
            item.id = existing_id;
            Ok(true)
        }
        InsertOutcome::Ignored(_) => Ok(false),
    }
}

fn parse_uuid(id: &str) -> Result<Uuid, String> {
    Uuid::parse_str(id).map_err(|e| format!("invalid item id '{id}': {e}"))
}

fn notify_changed(app: &AppHandle) {
    let _ = app.emit("clipboard://changed", ());
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListItemsRequest {
    pub content_type: Option<String>,
    #[serde(default)]
    pub pinned_only: bool,
    pub tag: Option<String>,
    pub limit: Option<usize>,
    pub offset: Option<usize>,
}

/// Saves a clipboard item directly to the database (e.g., from manual/frontend actions).
#[tauri::command]
pub fn save_clipboard_item(
    app: AppHandle,
    state: State<'_, AppState>,
    content: ClipboardContent,
    source_app: Option<String>,
) -> Result<StoredItem, String> {
    let mut item = ClipboardItem::new(content);
    if let Some(source) = source_app {
        item = item.with_source_app(source);
    }

    let outcome = state
        .storage
        .insert_item(&item, state.current_policy())
        .map_err(|e| e.to_string())?;

    let stored = state
        .storage
        .get_item(outcome.id())
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "inserted item not found in database".to_string())?;

    notify_changed(&app);
    Ok(stored)
}

/// Lists clipboard items from SQLite with optional filtering and pagination.
#[tauri::command]
pub fn list_clipboard_items(
    state: State<'_, AppState>,
    filter: Option<ListItemsRequest>,
) -> Result<Vec<StoredItem>, String> {
    let item_filter = match filter {
        Some(req) => ItemFilter {
            content_type: req.content_type,
            pinned_only: req.pinned_only,
            tag: req.tag,
            limit: req.limit.unwrap_or(100),
            offset: req.offset.unwrap_or(0),
        },
        None => ItemFilter::default(),
    };

    state
        .storage
        .list_items(&item_filter)
        .map_err(|e| e.to_string())
}

/// Fetches a single clipboard item by UUID.
#[tauri::command]
pub fn get_clipboard_item(
    state: State<'_, AppState>,
    id: String,
) -> Result<Option<StoredItem>, String> {
    let uuid = parse_uuid(&id)?;
    state.storage.get_item(uuid).map_err(|e| e.to_string())
}

/// Searches clipboard items using the SQLite FTS5 index.
#[tauri::command]
pub fn search_clipboard_items(
    state: State<'_, AppState>,
    query: String,
    limit: Option<usize>,
) -> Result<Vec<StoredItem>, String> {
    state
        .storage
        .search_items(&query, limit.unwrap_or(50))
        .map_err(|e| e.to_string())
}

/// Pins or unpins a clipboard item.
#[tauri::command]
pub fn set_clipboard_item_pinned(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    pinned: bool,
) -> Result<bool, String> {
    let uuid = parse_uuid(&id)?;
    let updated = state
        .storage
        .set_pinned(uuid, pinned)
        .map_err(|e| e.to_string())?;
    if updated {
        notify_changed(&app);
    }
    Ok(updated)
}

/// Sets or clears the optional user-facing title of a clipboard item.
#[tauri::command]
pub fn set_clipboard_item_title(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    title: Option<String>,
) -> Result<bool, String> {
    let uuid = parse_uuid(&id)?;
    let updated = state
        .storage
        .set_title(uuid, title.as_deref())
        .map_err(|e| e.to_string())?;
    if updated {
        notify_changed(&app);
    }
    Ok(updated)
}

/// Deletes a single clipboard item by UUID.
#[tauri::command]
pub fn delete_clipboard_item(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<bool, String> {
    let uuid = parse_uuid(&id)?;
    let deleted = state.storage.delete_item(uuid).map_err(|e| e.to_string())?;
    if deleted {
        notify_changed(&app);
    }
    Ok(deleted)
}

/// Deletes all unpinned clipboard items, returning the number removed.
#[tauri::command]
pub fn clear_unpinned_items(app: AppHandle, state: State<'_, AppState>) -> Result<usize, String> {
    let removed = state.storage.clear_unpinned().map_err(|e| e.to_string())?;
    if removed > 0 {
        notify_changed(&app);
    }
    Ok(removed)
}

/// Attaches a tag to a clipboard item.
#[tauri::command]
pub fn add_clipboard_item_tag(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    tag: String,
) -> Result<(), String> {
    let uuid = parse_uuid(&id)?;
    state
        .storage
        .add_tag(uuid, &tag)
        .map_err(|e| e.to_string())?;
    notify_changed(&app);
    Ok(())
}

/// Removes a tag from a clipboard item.
#[tauri::command]
pub fn remove_clipboard_item_tag(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    tag: String,
) -> Result<bool, String> {
    let uuid = parse_uuid(&id)?;
    let removed = state
        .storage
        .remove_tag(uuid, &tag)
        .map_err(|e| e.to_string())?;
    if removed {
        notify_changed(&app);
    }
    Ok(removed)
}

/// Enforces the maximum number of unpinned items retained in SQLite.
#[tauri::command]
pub fn enforce_history_limit(
    app: AppHandle,
    state: State<'_, AppState>,
    max_items: usize,
) -> Result<usize, String> {
    let removed = state
        .storage
        .enforce_max_history(max_items)
        .map_err(|e| e.to_string())?;
    if removed > 0 {
        notify_changed(&app);
    }
    Ok(removed)
}

/// Prunes unpinned items older than `max_age_days`.
#[tauri::command]
pub fn prune_old_items(
    app: AppHandle,
    state: State<'_, AppState>,
    max_age_days: u32,
) -> Result<usize, String> {
    let removed = state
        .storage
        .prune_older_than(max_age_days)
        .map_err(|e| e.to_string())?;
    if removed > 0 {
        notify_changed(&app);
    }
    Ok(removed)
}

/// Updates the duplicate policy used when capturing copied items.
#[tauri::command]
pub fn set_duplicate_policy(
    state: State<'_, AppState>,
    policy: DuplicatePolicy,
) -> Result<(), String> {
    let mut guard = state
        .duplicate_policy
        .write()
        .expect("duplicate_policy lock poisoned");
    *guard = policy;
    Ok(())
}

/// Replaces the global shortcut used to open the quick clipboard popup.
///
/// The registration is attempted before the previous shortcut is removed, so
/// an unavailable system shortcut cannot leave the user without a hotkey.
#[tauri::command]
pub fn set_popup_shortcut(
    app: AppHandle,
    state: State<'_, ShortcutState>,
    shortcut: String,
) -> Result<String, String> {
    if !shortcuts::supports_runtime_shortcut_updates() {
        let shortcut = shortcut.trim().to_string();
        Shortcut::from_str(&shortcut)
            .map_err(|_| "Use a key combination such as Control+Shift+V.".to_string())?;
        save_popup_shortcut(&app, &shortcut)?;
        *state
            .popup_shortcut
            .write()
            .expect("popup shortcut lock poisoned") = shortcut.clone();
        return Ok(shortcut);
    }

    let shortcut = shortcut.trim().to_string();
    let next = Shortcut::from_str(&shortcut)
        .map_err(|_| "Use a key combination such as Control+Shift+V.".to_string())?;
    let mut current = state
        .popup_shortcut
        .write()
        .expect("popup shortcut lock poisoned");

    let previous = Shortcut::from_str(&*current)
        .map_err(|error| format!("saved shortcut is invalid: {error}"))?;
    if next == previous {
        *current = shortcut.clone();
        return Ok(shortcut);
    }
    let shortcuts = app.global_shortcut();

    shortcuts
        .register(next)
        .map_err(|error| format!("That shortcut is unavailable: {error}"))?;

    if let Err(error) = shortcuts.unregister(previous) {
        let _ = shortcuts.unregister(next);
        return Err(format!("Could not replace the current shortcut: {error}"));
    }

    *current = shortcut.clone();
    Ok(shortcut)
}

/// Shows and focuses the dashboard window, optionally navigating to a tab, and hides the popup.
#[tauri::command]
pub fn open_dashboard_window(app: AppHandle, tab: Option<String>) -> Result<(), String> {
    if let Some(popup) = app.get_webview_window("popup") {
        let popup_for_main = popup.clone();
        let _ = popup.run_on_main_thread(move || {
            let _ = popup_for_main.hide();
        });
    }
    if let Some(dashboard) = app.get_webview_window("dashboard") {
        let dashboard_for_main = dashboard.clone();
        dashboard
            .run_on_main_thread(move || {
                let _ = dashboard_for_main.unminimize();
                if let Err(error) = dashboard_for_main.show() {
                    eprintln!("[dashboard] failed to show dashboard window: {error}");
                    return;
                }
                if let Err(error) = dashboard_for_main.set_focus() {
                    eprintln!("[dashboard] failed to focus dashboard window: {error}");
                }
            })
            .map_err(|e| e.to_string())?;
    }
    if let Some(target_tab) = tab {
        let _ = app.emit("app://navigate", target_tab);
    }
    Ok(())
}

/// Shows and focuses the quick-paste popup window.
#[tauri::command]
pub fn open_popup_window(app: AppHandle) -> Result<(), String> {
    if let Some(popup) = app.get_webview_window("popup") {
        let popup_for_main = popup.clone();
        popup
            .run_on_main_thread(move || {
                if let Err(error) = popup_for_main.show() {
                    eprintln!("[popup] failed to show quick-paste window: {error}");
                    return;
                }
                if let Err(error) = popup_for_main.set_focus() {
                    eprintln!("[popup] failed to focus quick-paste window: {error}");
                }
            })
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Hides the quick-paste popup window.
#[tauri::command]
pub fn hide_popup_window(app: AppHandle) -> Result<(), String> {
    if let Some(popup) = app.get_webview_window("popup") {
        popup.hide().map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Writes a stored clipboard item back to the OS clipboard via the native provider.
#[tauri::command]
pub async fn write_clipboard_item(
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    let uuid = parse_uuid(&id)?;
    let stored = state
        .storage
        .get_item(uuid)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("clipboard item '{id}' not found"))?;

    state
        .provider
        .write_content(&stored.item.content)
        .await
        .map_err(|e| e.to_string())
}

/// Returns aggregate statistics for the dashboard overview.
#[tauri::command]
pub fn get_dashboard_stats(state: State<'_, AppState>) -> Result<DashboardStats, String> {
    state
        .storage
        .get_dashboard_stats()
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persists_captured_item_and_updates_bumped_id() {
        let storage = ClipboardStorage::open_in_memory().unwrap();

        let mut first = ClipboardItem::new(ClipboardContent::Text("copied text".into()));
        let first_id = first.id;
        assert!(persist_captured_item(&storage, &mut first, DuplicatePolicy::Bump).unwrap());
        assert_eq!(storage.count_items().unwrap(), 1);

        let mut duplicate = ClipboardItem::new(ClipboardContent::Text("copied text".into()));
        assert!(persist_captured_item(&storage, &mut duplicate, DuplicatePolicy::Bump).unwrap());
        assert_eq!(duplicate.id, first_id);
        assert_eq!(storage.count_items().unwrap(), 1);
        assert_eq!(storage.get_item(first_id).unwrap().unwrap().copy_count, 2);

        let mut ignored = ClipboardItem::new(ClipboardContent::Text("copied text".into()));
        assert!(!persist_captured_item(&storage, &mut ignored, DuplicatePolicy::Ignore).unwrap());
    }
}
