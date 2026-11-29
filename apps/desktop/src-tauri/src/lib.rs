mod controllers;

use clipboard_storage::ClipboardStorage;
use controllers::{AppState, persist_captured_item};
use std::sync::Arc;
use std::time::Duration;
use tauri::{Emitter, Listener, Manager};
use tokio::sync::watch;

#[cfg(target_os = "linux")]
use platform_linux::LinuxClipboardProvider;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    println!("[TEST] Hello from Rust!");
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(
            shortcuts::builder()
                .with_shortcut(shortcuts::SHORTCUT_SUPER_V)
                .expect("failed to register Super+V shortcut")
                .with_handler(|app, _shortcut, event| {
                    if event.state == shortcuts::ShortcutState::Pressed {
                        if let Some(popup) = app.get_webview_window("popup") {
                            let is_visible = popup.is_visible().unwrap_or(false);
                            if is_visible {
                                let _ = popup.hide();
                            } else {
                                let _ = popup.show();
                                let _ = popup.set_focus();
                            }
                        }
                    }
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
            controllers::open_dashboard_window,
            controllers::hide_popup_window,
            controllers::get_dashboard_stats,
        ])
        .setup(|app| {
            let db_path = app.path().app_data_dir()?.join("clipvault.db");
            let storage = Arc::new(ClipboardStorage::open(&db_path)?);
            let state = AppState::new(Arc::clone(&storage));
            let duplicate_policy = Arc::clone(&state.duplicate_policy);
            app.manage(state);

            #[cfg(target_os = "linux")]
            {
                let handle = app.handle().clone();
                let (shutdown_tx, shutdown_rx) = watch::channel(false);
                let (event_tx, mut event_rx) = tokio::sync::mpsc::channel(100);

                // Persist captured items to SQLite and emit to the frontend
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

                // Spawn monitoring engine
                tauri::async_runtime::spawn(async move {
                    let provider = Arc::new(LinuxClipboardProvider::new());
                    clipboard_core::monitor_clipboard(
                        provider,
                        event_tx,
                        shutdown_rx,
                        Duration::from_millis(500),
                    )
                    .await;
                });

                // Ensure clean shutdown when the application exits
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
            }

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
