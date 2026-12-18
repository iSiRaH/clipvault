use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use futures_lite::StreamExt;
use futures_lite::future::race;
use tauri::{AppHandle, Runtime};
use tauri_plugin_global_shortcut::{Code, Modifiers, Shortcut, ShortcutEvent, ShortcutState};
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Str, Value};
use zbus::{Connection, Proxy};

pub type HandlerFn<R> = dyn Fn(&AppHandle<R>, &Shortcut, ShortcutEvent) + Send + Sync + 'static;
pub type ActivationHandlerFn<R> =
    dyn Fn(&AppHandle<R>, &Shortcut, ShortcutEvent, Option<&str>) + Send + Sync + 'static;

const PORTAL_BUS_NAME: &str = "org.freedesktop.portal.Desktop";
const PORTAL_OBJECT_PATH: &str = "/org/freedesktop/portal/desktop";
const GLOBAL_SHORTCUTS_IFACE: &str = "org.freedesktop.portal.GlobalShortcuts";
const HOST_REGISTRY_IFACE: &str = "org.freedesktop.host.portal.Registry";
const REQUEST_IFACE: &str = "org.freedesktop.portal.Request";

static TOKEN_COUNTER: AtomicU64 = AtomicU64::new(1);

/// Returns `true` when running inside a Wayland session.
pub fn is_wayland() -> bool {
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        return true;
    }
    matches!(
        std::env::var("XDG_SESSION_TYPE").ok().as_deref(),
        Some("wayland")
    )
}

fn next_token(prefix: &str) -> String {
    let n = TOKEN_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("clipvault_{prefix}_{}_{n}", std::process::id())
}

fn request_object_path(unique_name: &str, token: &str) -> String {
    let sender = unique_name.trim_start_matches(':').replace('.', "_");
    format!("/org/freedesktop/portal/desktop/request/{sender}/{token}")
}

/// Converts a [`Shortcut`] into an XDG Shortcuts Specification trigger string
/// (e.g. `Super+V` -> `LOGO+v`).
pub fn shortcut_to_xdg_trigger(shortcut: &Shortcut) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();

    if shortcut.mods.contains(Modifiers::SUPER) || shortcut.mods.contains(Modifiers::META) {
        parts.push("LOGO");
    }
    if shortcut.mods.contains(Modifiers::CONTROL) {
        parts.push("CTRL");
    }
    if shortcut.mods.contains(Modifiers::ALT) {
        parts.push("ALT");
    }
    if shortcut.mods.contains(Modifiers::SHIFT) {
        parts.push("SHIFT");
    }

    let key = code_to_xkb_keysym(shortcut.key)?;
    parts.push(key);

    Some(parts.join("+"))
}

fn code_to_xkb_keysym(code: Code) -> Option<&'static str> {
    match code {
        Code::KeyA => Some("a"),
        Code::KeyB => Some("b"),
        Code::KeyC => Some("c"),
        Code::KeyD => Some("d"),
        Code::KeyE => Some("e"),
        Code::KeyF => Some("f"),
        Code::KeyG => Some("g"),
        Code::KeyH => Some("h"),
        Code::KeyI => Some("i"),
        Code::KeyJ => Some("j"),
        Code::KeyK => Some("k"),
        Code::KeyL => Some("l"),
        Code::KeyM => Some("m"),
        Code::KeyN => Some("n"),
        Code::KeyO => Some("o"),
        Code::KeyP => Some("p"),
        Code::KeyQ => Some("q"),
        Code::KeyR => Some("r"),
        Code::KeyS => Some("s"),
        Code::KeyT => Some("t"),
        Code::KeyU => Some("u"),
        Code::KeyV => Some("v"),
        Code::KeyW => Some("w"),
        Code::KeyX => Some("x"),
        Code::KeyY => Some("y"),
        Code::KeyZ => Some("z"),
        Code::Digit0 => Some("0"),
        Code::Digit1 => Some("1"),
        Code::Digit2 => Some("2"),
        Code::Digit3 => Some("3"),
        Code::Digit4 => Some("4"),
        Code::Digit5 => Some("5"),
        Code::Digit6 => Some("6"),
        Code::Digit7 => Some("7"),
        Code::Digit8 => Some("8"),
        Code::Digit9 => Some("9"),
        Code::Space => Some("space"),
        Code::Enter => Some("Return"),
        Code::Escape => Some("Escape"),
        Code::Tab => Some("Tab"),
        Code::Backspace => Some("BackSpace"),
        Code::Delete => Some("Delete"),
        Code::Insert => Some("Insert"),
        Code::Home => Some("Home"),
        Code::End => Some("End"),
        Code::PageUp => Some("Page_Up"),
        Code::PageDown => Some("Page_Down"),
        Code::ArrowUp => Some("Up"),
        Code::ArrowDown => Some("Down"),
        Code::ArrowLeft => Some("Left"),
        Code::ArrowRight => Some("Right"),
        Code::F1 => Some("F1"),
        Code::F2 => Some("F2"),
        Code::F3 => Some("F3"),
        Code::F4 => Some("F4"),
        Code::F5 => Some("F5"),
        Code::F6 => Some("F6"),
        Code::F7 => Some("F7"),
        Code::F8 => Some("F8"),
        Code::F9 => Some("F9"),
        Code::F10 => Some("F10"),
        Code::F11 => Some("F11"),
        Code::F12 => Some("F12"),
        _ => None,
    }
}

async fn receive_request_stream<'a>(
    conn: &'a Connection,
    request_path: &'a str,
) -> zbus::Result<zbus::proxy::SignalStream<'a>> {
    let request_proxy = Proxy::new(conn, PORTAL_BUS_NAME, request_path, REQUEST_IFACE).await?;
    request_proxy.receive_signal("Response").await
}

async fn wait_for_portal_response(
    stream: &mut zbus::proxy::SignalStream<'_>,
) -> Result<HashMap<String, OwnedValue>, String> {
    let msg = stream
        .next()
        .await
        .ok_or_else(|| "portal request stream closed before response".to_string())?;

    let (code, results): (u32, HashMap<String, OwnedValue>) = msg
        .body()
        .deserialize()
        .map_err(|e| format!("failed to deserialize portal response: {e}"))?;

    if code != 0 {
        return Err(format!(
            "portal request failed or was cancelled (code {code})"
        ));
    }

    Ok(results)
}

fn extract_session_handle(
    results: &HashMap<String, OwnedValue>,
) -> Result<OwnedObjectPath, String> {
    let value = results
        .get("session_handle")
        .ok_or_else(|| "portal CreateSession response missing session_handle".to_string())?;

    if let Ok(s) = value.downcast_ref::<Str>() {
        return ObjectPath::try_from(s.as_str())
            .map(OwnedObjectPath::from)
            .map_err(|e| format!("invalid session_handle path: {e}"));
    }

    if let Ok(p) = value.downcast_ref::<ObjectPath>() {
        return Ok(OwnedObjectPath::from(p.clone()));
    }

    Err("unexpected type for session_handle in portal response".to_string())
}

pub async fn run_wayland_shortcuts<R: Runtime>(
    app: AppHandle<R>,
    shortcuts: Vec<Shortcut>,
    handler: Option<Arc<HandlerFn<R>>>,
    activation_handler: Option<Arc<ActivationHandlerFn<R>>>,
) {
    if shortcuts.is_empty() {
        return;
    }

    if let Err(err) = run_wayland_shortcuts_inner(app, shortcuts, handler, activation_handler).await {
        eprintln!("[shortcuts] Wayland GlobalShortcuts error: {err}");
    }
}

fn desktop_entry_dirs() -> Vec<std::path::PathBuf> {
    let mut dirs = Vec::new();
    if let Some(data_home) = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
        dirs.push(std::path::PathBuf::from(data_home).join("applications"));
    } else if let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) {
        dirs.push(
            std::path::PathBuf::from(home)
                .join(".local/share/applications"),
        );
    }

    let data_dirs = std::env::var("XDG_DATA_DIRS")
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".to_string());
    for dir in std::env::split_paths(&data_dirs) {
        dirs.push(dir.join("applications"));
    }
    dirs
}

fn ensure_desktop_entry(app_id: &str, app_name: &str) {
    let filename = format!("{app_id}.desktop");
    let dirs = desktop_entry_dirs();
    if dirs.iter().any(|dir| dir.join(&filename).exists()) {
        return;
    }

    let Some(user_apps_dir) = dirs.into_iter().next() else {
        return;
    };
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    if std::fs::create_dir_all(&user_apps_dir).is_err() {
        return;
    }

    let entry = format!(
        "[Desktop Entry]\nType=Application\nName={app_name}\nExec=\"{}\"\nNoDisplay=true\n",
        exe.display()
    );
    let path = user_apps_dir.join(filename);
    if let Err(err) = std::fs::write(&path, entry) {
        eprintln!(
            "[shortcuts] failed to write desktop entry {}: {err}",
            path.display()
        );
    }
}

async fn run_wayland_shortcuts_inner<R: Runtime>(
    app: AppHandle<R>,
    shortcuts: Vec<Shortcut>,
    handler: Option<Arc<HandlerFn<R>>>,
    activation_handler: Option<Arc<ActivationHandlerFn<R>>>,
) -> Result<(), String> {
    let conn = Connection::session()
        .await
        .map_err(|e| format!("failed to connect to session D-Bus: {e}"))?;

    let unique_name = conn
        .unique_name()
        .ok_or_else(|| "D-Bus connection has no unique name".to_string())?
        .to_string();

    // Register the app_id with org.freedesktop.host.portal.Registry for unsandboxed apps.
    // xdg-desktop-portal 1.20+ also requires a matching `<app_id>.desktop` file to resolve app info.
    let app_id = app.config().identifier.clone();
    let app_name = app
        .config()
        .product_name
        .clone()
        .unwrap_or_else(|| "ClipVault".to_string());
    ensure_desktop_entry(&app_id, &app_name);

    if let Ok(registry) = Proxy::new(
        &conn,
        PORTAL_BUS_NAME,
        PORTAL_OBJECT_PATH,
        HOST_REGISTRY_IFACE,
    )
    .await
    {
        let opts: HashMap<&str, Value<'_>> = HashMap::new();
        if let Err(err) = registry
            .call::<_, _, ()>("Register", &(app_id.as_str(), opts))
            .await
        {
            eprintln!("[shortcuts] host portal Registry.Register({app_id}) failed: {err}");
        }
    }

    let portal = Proxy::new(
        &conn,
        PORTAL_BUS_NAME,
        PORTAL_OBJECT_PATH,
        GLOBAL_SHORTCUTS_IFACE,
    )
    .await
    .map_err(|e| format!("failed to create GlobalShortcuts proxy: {e}"))?;

    // 1. CreateSession
    let create_token = next_token("create");
    let session_token = next_token("session");
    let create_req_path = request_object_path(&unique_name, &create_token);
    let mut create_stream = receive_request_stream(&conn, &create_req_path)
        .await
        .map_err(|e| format!("failed to subscribe to CreateSession response: {e}"))?;

    let mut create_opts: HashMap<&str, Value<'_>> = HashMap::new();
    create_opts.insert("handle_token", Value::from(create_token.as_str()));
    create_opts.insert("session_handle_token", Value::from(session_token.as_str()));

    portal
        .call::<_, _, OwnedObjectPath>("CreateSession", &(create_opts,))
        .await
        .map_err(|e| {
            format!(
                "CreateSession call failed (is xdg-desktop-portal GlobalShortcuts supported?): {e}"
            )
        })?;

    let create_results = wait_for_portal_response(&mut create_stream).await?;
    let session_handle = extract_session_handle(&create_results)?;

    // 2. Subscribe to Activated / Deactivated before binding so no events are missed
    let mut activated_stream = portal
        .receive_signal("Activated")
        .await
        .map_err(|e| format!("failed to subscribe to Activated signal: {e}"))?;
    let mut deactivated_stream = portal
        .receive_signal("Deactivated")
        .await
        .map_err(|e| format!("failed to subscribe to Deactivated signal: {e}"))?;

    // 3. BindShortcuts
    let bind_token = next_token("bind");
    let bind_req_path = request_object_path(&unique_name, &bind_token);
    let mut bind_stream = receive_request_stream(&conn, &bind_req_path)
        .await
        .map_err(|e| format!("failed to subscribe to BindShortcuts response: {e}"))?;

    let mut shortcut_map: HashMap<String, Shortcut> = HashMap::new();
    let mut portal_shortcuts: Vec<(String, HashMap<&str, Value<'_>>)> = Vec::new();

    for (idx, shortcut) in shortcuts.into_iter().enumerate() {
        let id = format!("clipvault-shortcut-{idx}");
        let trigger = shortcut_to_xdg_trigger(&shortcut);
        let description = match &trigger {
            Some(t) => format!("ClipVault shortcut ({t})"),
            None => "ClipVault shortcut".to_string(),
        };

        let mut props: HashMap<&str, Value<'_>> = HashMap::new();
        props.insert("description", Value::from(description));
        if let Some(t) = trigger {
            props.insert("preferred_trigger", Value::from(t));
        }

        shortcut_map.insert(id.clone(), shortcut);
        portal_shortcuts.push((id, props));
    }

    let mut bind_opts: HashMap<&str, Value<'_>> = HashMap::new();
    bind_opts.insert("handle_token", Value::from(bind_token.as_str()));

    let session_ref: ObjectPath<'_> = session_handle.as_ref();
    portal
        .call::<_, _, OwnedObjectPath>(
            "BindShortcuts",
            &(session_ref, portal_shortcuts, "", bind_opts),
        )
        .await
        .map_err(|e| format!("BindShortcuts call failed: {e}"))?;

    let bind_results = wait_for_portal_response(&mut bind_stream).await?;
    let bound: Vec<(String, HashMap<String, OwnedValue>)> = bind_results
        .get("shortcuts")
        .ok_or_else(|| "portal BindShortcuts response did not include bound shortcuts".to_string())?
        .try_clone()
        .map_err(|e| format!("could not read bound shortcuts: {e}"))?
        .try_into()
        .map_err(|e| format!("invalid bound shortcuts response: {e}"))?;
    let bound_ids: std::collections::HashSet<_> = bound.into_iter().map(|(id, _)| id).collect();
    eprintln!("[shortcuts] Wayland BindShortcuts granted: {:?}", bound_ids);
    shortcut_map.retain(|id, _| bound_ids.contains(id));
    if shortcut_map.is_empty() {
        return Err("the desktop portal did not grant the requested shortcut; choose another shortcut in the portal dialog".to_string());
    }

    // 4. Listen for Activated / Deactivated signals
    loop {
        let next_event = race(
            async {
                activated_stream
                    .next()
                    .await
                    .map(|m| (ShortcutState::Pressed, m))
            },
            async {
                deactivated_stream
                    .next()
                    .await
                    .map(|m| (ShortcutState::Released, m))
            },
        )
        .await;

        let Some((state, msg)) = next_event else {
            break;
        };

        let Ok((sig_session, shortcut_id, _timestamp, options)) =
            msg.body()
                .deserialize::<(OwnedObjectPath, String, u64, HashMap<String, OwnedValue>)>()
        else {
            continue;
        };

        if sig_session.as_str() != session_handle.as_str() {
            continue;
        }

        if let Some(shortcut) = shortcut_map.get(&shortcut_id) {
            eprintln!("[shortcuts] Wayland signal {:?} for {} ({:?})", state, shortcut_id, shortcut);
            let event = ShortcutEvent {
                id: shortcut.id(),
                state,
            };
            let activation_token = options
                .get("activation_token")
                .and_then(|value| value.downcast_ref::<Str>().ok())
                .map(|value| value.to_string());
            if let Some(ref cb) = activation_handler {
                cb(&app, shortcut, event, activation_token.as_deref());
            } else if let Some(ref cb) = handler {
                cb(&app, shortcut, event);
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    #[test]
    fn test_super_v_to_xdg_trigger() {
        let sc = Shortcut::from_str("Super+V").unwrap();
        assert_eq!(shortcut_to_xdg_trigger(&sc).as_deref(), Some("LOGO+v"));
    }

    #[test]
    fn test_ctrl_shift_c_to_xdg_trigger() {
        let sc = Shortcut::from_str("Control+Shift+C").unwrap();
        assert_eq!(
            shortcut_to_xdg_trigger(&sc).as_deref(),
            Some("CTRL+SHIFT+c")
        );
    }

    #[test]
    fn test_request_object_path_formatting() {
        assert_eq!(
            request_object_path(":1.234", "clipvault_create_1"),
            "/org/freedesktop/portal/desktop/request/1_234/clipvault_create_1"
        );
    }
}
