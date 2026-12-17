mod controllers;
mod single_instance;

use clipboard_storage::ClipboardStorage;
use controllers::{AppState, persist_captured_item};
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tauri::{Emitter, Listener, Manager};
use tokio::sync::watch;

use platform_linux::make_provider;

static POPUP_TIMING: Mutex<(Option<Instant>, Option<Instant>)> = Mutex::new((None, None));
// Global-shortcut backends may report key-repeat as additional `Pressed` events.
// A popup is a toggle, so only the first press in each press/release cycle may
// change its visibility.
static POPUP_SHORTCUT_HELD: AtomicBool = AtomicBool::new(false);

fn handle_popup_shortcut(
    app: &tauri::AppHandle,
    event: shortcuts::ShortcutEvent,
    activation_token: Option<&str>,
) {
    match event.state {
        shortcuts::ShortcutState::Pressed => {
            if !POPUP_SHORTCUT_HELD.swap(true, Ordering::AcqRel) {
                toggle_popup(app, activation_token);
            }
        }
        shortcuts::ShortcutState::Released => {
            POPUP_SHORTCUT_HELD.store(false, Ordering::Release);
        }
    }
}

fn toggle_popup(app: &tauri::AppHandle, activation_token: Option<&str>) {
    {
        let mut timing = POPUP_TIMING.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        if let Some(last_toggle) = timing.0 {
            if now.duration_since(last_toggle) < Duration::from_millis(250) {
                return;
            }
        }
        timing.0 = Some(now);
    }

    let Some(popup) = app.get_webview_window("popup") else {
        eprintln!("[popup] quick-paste window is unavailable");
        return;
    };
    let activation_token = activation_token.map(str::to_owned);
    let popup_for_main = popup.clone();
    if let Err(error) = popup.run_on_main_thread(move || {
        match popup_for_main.is_visible() {
            Ok(true) => {
                if let Err(error) = popup_for_main.hide() {
                    eprintln!("[popup] failed to hide quick-paste window: {error}");
                }
            }
            Ok(false) => {
                {
                    let mut timing = POPUP_TIMING.lock().unwrap_or_else(|e| e.into_inner());
                    timing.1 = Some(Instant::now());
                }
                #[cfg(target_os = "linux")]
                if let Some(token) = activation_token.as_deref() {
                    use gtk::prelude::GtkWindowExt;
                    if let Ok(window) = popup_for_main.gtk_window() {
                        window.set_startup_id(token);
                    }
                }
                if let Err(error) = popup_for_main.show() {
                    eprintln!("[popup] failed to show quick-paste window: {error}");
                    return;
                }
                if let Err(error) = popup_for_main.set_focus() {
                    eprintln!("[popup] failed to focus quick-paste window: {error}");
                }
            }
            Err(error) => eprintln!("[popup] failed to read quick-paste window visibility: {error}"),
        }
    }) {
        eprintln!("[popup] could not schedule quick-paste window update: {error}");
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let instance_guard = match single_instance::acquire() {
        single_instance::InstanceLock::Primary(guard) => guard,
        single_instance::InstanceLock::Secondary => return,
    };

    println!("[TEST] Hello from Rust!");
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(controllers::ShortcutState::default())
        .plugin(
            shortcuts::builder()
                .with_shortcut(shortcuts::DEFAULT_POPUP_SHORTCUT)
                .expect("failed to register default popup shortcut")
                .with_shortcut_resolver(|app, shortcuts| {
                    if let Some(saved) = controllers::saved_popup_shortcut(app) {
                        if let Ok(shortcut) = std::str::FromStr::from_str(&saved) {
                            shortcuts.clear();
                            shortcuts.push(shortcut);
                        }
                    }
                })
                .with_handler(|app, _shortcut, event| {
                    handle_popup_shortcut(app, event, None);
                })
                .with_wayland_handler(|app, _shortcut, event, activation_token| {
                    handle_popup_shortcut(app, event, activation_token);
                })
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            controllers::save_clipboard_item,
            controllers::list_clipboard_items,
            controllers::get_clipboard_item,
            controllers::search_clipboard_items,
            controllers::set_clipboard_item_pinned,
            controllers::set_clipboard_item_title,
            controllers::delete_clipboard_item,
            controllers::clear_unpinned_items,
            controllers::add_clipboard_item_tag,
            controllers::remove_clipboard_item_tag,
            controllers::enforce_history_limit,
            controllers::prune_old_items,
            controllers::set_duplicate_policy,
            controllers::set_popup_shortcut,
            controllers::open_dashboard_window,
            controllers::open_popup_window,
            controllers::hide_popup_window,
            controllers::write_clipboard_item,
            controllers::get_dashboard_stats,
        ])
        .on_window_event(|window, event| {
            match window.label() {
                "popup" => match event {
                    tauri::WindowEvent::Focused(false) => {
                        // On Wayland the portal can report focus loss immediately after it
                        // activates a global shortcut. Hiding here makes the popup flash or
                        // continually disappear while the shortcut is held.
                        #[cfg(not(target_os = "linux"))]
                        {
                            let within_grace = POPUP_TIMING
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .1
                                .is_some_and(|shown| shown.elapsed() < Duration::from_millis(350));
                            if !within_grace && window.is_visible().unwrap_or(false) {
                                if let Err(error) = window.hide() {
                                    eprintln!(
                                        "[popup] failed to hide quick-paste window on blur: {error}"
                                    );
                                }
                            }
                        }
                    }
                    tauri::WindowEvent::CloseRequested { api, .. } => {
                        api.prevent_close();
                        if let Err(error) = window.hide() {
                            eprintln!(
                                "[popup] failed to hide quick-paste window on close: {error}"
                            );
                        }
                    }
                    _ => {}
                },
                "dashboard" => {
                    if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                        api.prevent_close();
                        if let Err(error) = window.hide() {
                            eprintln!(
                                "[dashboard] failed to hide dashboard window on close: {error}"
                            );
                        }
                    }
                }
                _ => {}
            }
        })
        .setup(move |app| {
            if let Some(guard) = instance_guard {
                guard.spawn_listener(app.handle().clone());
            }
            let db_path = app.path().app_data_dir()?.join("clipvault.db");
            let storage = Arc::new(ClipboardStorage::open(&db_path)?);
            let provider = make_provider();
            let state = AppState::new(Arc::clone(&storage), Arc::clone(&provider));
            let duplicate_policy = Arc::clone(&state.duplicate_policy);
            app.manage(state);

            let handle = app.handle().clone();
            let (shutdown_tx, shutdown_rx) = watch::channel(false);
            let (event_tx, mut event_rx) = tokio::sync::mpsc::channel(100);

            // Persist captured items to SQLite and emit to the frontend.
            tauri::async_runtime::spawn(async move {
                while let Some(event) = event_rx.recv().await {
                    match event {
                        clipboard_core::ClipboardEvent::ItemCaptured(mut item) => {
                            let policy = *duplicate_policy
                                .read()
                                .expect("duplicate_policy lock poisoned");
                            match persist_captured_item(&storage, &mut item, policy) {
                                Ok(true) => {
                                    let _ = handle.emit("clipboard://item", item);
                                }
                                Ok(false) => {}
                                Err(err) => {
                                    let _ = handle.emit("clipboard://error", err);
                                }
                            }
                        }
                        clipboard_core::ClipboardEvent::BackendError(err) => {
                            let _ = handle.emit("clipboard://error", err);
                        }
                    }
                }
            });

            // Spawn monitoring engine on every supported desktop platform.
            tauri::async_runtime::spawn(async move {
                clipboard_core::monitor_clipboard(
                    provider,
                    event_tx,
                    shutdown_rx,
                    Duration::from_millis(500),
                )
                .await;
            });

            // Ensure clean shutdown when the application exits.
            let app_handle = app.handle().clone();
            let shutdown_tx = Arc::new(tokio::sync::Mutex::new(Some(shutdown_tx)));
            app_handle.once("tauri://destroyed", move |_| {
                let shutdown_tx = shutdown_tx.clone();
                tauri::async_runtime::spawn(async move {
                    if let Some(tx) = shutdown_tx.lock().await.take() {
                        let _ = tx.send(true);
                    }
                });
            });

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
