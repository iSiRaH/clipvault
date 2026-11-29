use std::sync::{Arc, RwLock};

use clipboard_core::{ClipboardContent, ClipboardItem};
use clipboard_storage::{ClipboardStorage, DuplicatePolicy, InsertOutcome, ItemFilter, StoredItem};
use serde::Deserialize;
use tauri::State;
use uuid::Uuid;

/// Shared application state exposed to Tauri commands and background tasks.
pub struct AppState {
    pub storage: Arc<ClipboardStorage>,
    pub duplicate_policy: Arc<RwLock<DuplicatePolicy>>,
}

impl AppState {
    pub fn new(storage: Arc<ClipboardStorage>) -> Self {
        Self {
            storage,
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
    state: State<'_, AppState>,
    content: ClipboardContent,
    source_app: Option<String>,
) -> Result<StoredItem, String> {
    let mut item = ClipboardItem::new(content);
    if let Some(app) = source_app {
        item = item.with_source_app(app);
    }

    let outcome = state
        .storage
        .insert_item(&item, state.current_policy())
        .map_err(|e| e.to_string())?;

    state
        .storage
        .get_item(outcome.id())
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "inserted item not found in database".to_string())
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
    state: State<'_, AppState>,
    id: String,
    pinned: bool,
) -> Result<bool, String> {
    let uuid = parse_uuid(&id)?;
    state
        .storage
        .set_pinned(uuid, pinned)
        .map_err(|e| e.to_string())
}

/// Sets or clears the optional user-facing title of a clipboard item.
#[tauri::command]
pub fn set_clipboard_item_title(
    state: State<'_, AppState>,
    id: String,
    title: Option<String>,
) -> Result<bool, String> {
    let uuid = parse_uuid(&id)?;
    state
        .storage
        .set_title(uuid, title.as_deref())
        .map_err(|e| e.to_string())
}

/// Deletes a single clipboard item by UUID.
#[tauri::command]
pub fn delete_clipboard_item(state: State<'_, AppState>, id: String) -> Result<bool, String> {
    let uuid = parse_uuid(&id)?;
    state.storage.delete_item(uuid).map_err(|e| e.to_string())
}

/// Deletes all unpinned clipboard items, returning the number removed.
#[tauri::command]
pub fn clear_unpinned_items(state: State<'_, AppState>) -> Result<usize, String> {
    state.storage.clear_unpinned().map_err(|e| e.to_string())
}

/// Attaches a tag to a clipboard item.
#[tauri::command]
pub fn add_clipboard_item_tag(
    state: State<'_, AppState>,
    id: String,
    tag: String,
) -> Result<(), String> {
    let uuid = parse_uuid(&id)?;
    state
        .storage
        .add_tag(uuid, &tag)
        .map_err(|e| e.to_string())
}

/// Removes a tag from a clipboard item.
#[tauri::command]
pub fn remove_clipboard_item_tag(
    state: State<'_, AppState>,
    id: String,
    tag: String,
) -> Result<bool, String> {
    let uuid = parse_uuid(&id)?;
    state
        .storage
        .remove_tag(uuid, &tag)
        .map_err(|e| e.to_string())
}

/// Enforces the maximum number of unpinned items retained in SQLite.
#[tauri::command]
pub fn enforce_history_limit(
    state: State<'_, AppState>,
    max_items: usize,
) -> Result<usize, String> {
    state
        .storage
        .enforce_max_history(max_items)
        .map_err(|e| e.to_string())
}

/// Prunes unpinned items older than `max_age_days`.
#[tauri::command]
pub fn prune_old_items(state: State<'_, AppState>, max_age_days: u32) -> Result<usize, String> {
    state
        .storage
        .prune_older_than(max_age_days)
        .map_err(|e| e.to_string())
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

