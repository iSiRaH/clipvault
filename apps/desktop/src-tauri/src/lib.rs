use std::sync::Arc;
use std::time::Duration;
use tauri::{Emitter, Listener};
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
                .with_handler(|_app, shortcut, event| {
                    if event.state == shortcuts::ShortcutState::Pressed {
                        println!("[TEST] Super + V key combination pressed: {:?}", shortcut);
                    }
                })
                .build(),
        )
        .invoke_handler(tauri::generate_handler![])
        .setup(|app| {
            #[cfg(target_os = "linux")]
            {
                let handle = app.handle().clone();
                let (shutdown_tx, shutdown_rx) = watch::channel(false);
                let (event_tx, mut event_rx) = tokio::sync::mpsc::channel(100);

                // Spawn event receiver to emit to frontend
                tauri::async_runtime::spawn(async move {
                    while let Some(event) = event_rx.recv().await {
                        match event {
                            clipboard_core::ClipboardEvent::ItemCaptured(item) => {
                                let _ = handle.emit("clipboard://item", item);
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
