use arboard::{Clipboard, Error as ArboardError, ImageData};
use async_trait::async_trait;
use clipboard_core::{ClipboardContent, ClipboardError, ClipboardProvider};
use image::{codecs::png::PngEncoder, ExtendedColorType, ImageEncoder, ImageFormat};
use std::borrow::Cow;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use zbus::{Connection, Proxy};

const GNOME_EXT_UUID: &str = "clipvault-clipboard@clipvault.com";
const GNOME_EXT_METADATA: &str = include_str!("../gnome-extension/metadata.json");
const GNOME_EXT_JS: &str = include_str!("../gnome-extension/extension.js");
const GNOME_BRIDGE_BUS: &str = "com.clipvault.GnomeBridge";
const GNOME_BRIDGE_PATH: &str = "/com/clipvault/GnomeBridge";
const GNOME_BRIDGE_IFACE: &str = "com.clipvault.GnomeBridge";

fn encode_clipboard_image(
    image: arboard::ImageData<'_>,
) -> Result<ClipboardContent, ClipboardError> {
    let width = u32::try_from(image.width)
        .map_err(|_| ClipboardError::Backend("Clipboard image width is too large".into()))?;
    let height = u32::try_from(image.height)
        .map_err(|_| ClipboardError::Backend("Clipboard image height is too large".into()))?;
    let mut data = Vec::new();

    PngEncoder::new(&mut data)
        .write_image(image.bytes.as_ref(), width, height, ExtendedColorType::Rgba8)
        .map_err(|error| ClipboardError::Backend(format!("Could not encode clipboard image: {error}")))?;

    Ok(ClipboardContent::Image {
        mime_type: "image/png".into(),
        data,
        width: Some(width),
        height: Some(height),
    })
}

/// Desktop clipboard provider for Linux and Windows.
///
/// Clipboard access is performed on a blocking thread because
/// desktop clipboard operations are synchronous.
#[derive(Debug, Clone, Default)]
pub struct DesktopClipboardProvider;

impl DesktopClipboardProvider {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait]
impl ClipboardProvider for DesktopClipboardProvider {
    async fn read_content(&self) -> Result<Option<ClipboardContent>, ClipboardError> {
        tokio::task::spawn_blocking(|| {
            let mut clipboard =
                Clipboard::new().map_err(|error| ClipboardError::Backend(error.to_string()))?;

            // Prefer the image representation when available. Some applications
            // publish an image together with a text caption or an empty fallback.
            match clipboard.get_image() {
                Ok(image) => return encode_clipboard_image(image).map(Some),
                Err(ArboardError::ContentNotAvailable) => {}
                Err(error) => return Err(ClipboardError::Backend(error.to_string())),
            }

            match clipboard.get_text() {
                Ok(text) if !text.is_empty() => Ok(Some(ClipboardContent::Text(text))),
                Ok(_) | Err(ArboardError::ContentNotAvailable) => Ok(None),
                Err(error) => Err(ClipboardError::Backend(error.to_string())),
            }
        })
        .await
        .map_err(|error| ClipboardError::Task(error.to_string()))?
    }

    async fn write_content(&self, content: &ClipboardContent) -> Result<(), ClipboardError> {
        if is_gnome_desktop() && gnome_bridge_write(content).await.is_ok() {
            return Ok(());
        }

        let content = content.clone();
        tokio::task::spawn_blocking(move || {
            let mut clipboard =
                Clipboard::new().map_err(|error| ClipboardError::Backend(error.to_string()))?;

            match content {
                ClipboardContent::Text(text) => clipboard
                    .set_text(text)
                    .map_err(|error| ClipboardError::Backend(error.to_string())),
                ClipboardContent::Html(html) => clipboard
                    .set_html(html, None)
                    .map_err(|error| ClipboardError::Backend(error.to_string())),
                ClipboardContent::Image { data, .. } => {
                    let decoded = image::load_from_memory_with_format(&data, ImageFormat::Png)
                        .or_else(|_| image::load_from_memory(&data))
                        .map_err(|error| {
                            ClipboardError::Backend(format!(
                                "Could not decode clipboard image: {error}"
                            ))
                        })?;
                    let rgba = decoded.to_rgba8();
                    let (width, height) = rgba.dimensions();
                    clipboard
                        .set_image(ImageData {
                            width: width as usize,
                            height: height as usize,
                            bytes: Cow::Owned(rgba.into_raw()),
                        })
                        .map_err(|error| ClipboardError::Backend(error.to_string()))
                }
                ClipboardContent::Files(paths) => clipboard
                    .set_text(paths.join("\n"))
                    .map_err(|error| ClipboardError::Backend(error.to_string())),
            }
        })
        .await
        .map_err(|error| ClipboardError::Task(error.to_string()))?
    }
}

/// Wayland clipboard provider backed by `wl-paste` and `wl-copy`
/// (`wlr-data-control` / `ext-data-control`), which work without window focus.
#[derive(Debug, Clone, Default)]
pub struct WaylandClipboardProvider {
    data_control_support: Arc<OnceLock<Result<(), String>>>,
    gnome_ext_install_attempted: Arc<OnceLock<Result<(), String>>>,
}

impl WaylandClipboardProvider {
    pub fn new() -> Self {
        Self::default()
    }
}

/// Probes whether the Wayland compositor supports `wlr-data-control` without
/// triggering `wl-paste`'s temporary `xdg_toplevel` focus-stealing fallback.
fn probe_data_control() -> Result<(), String> {
    let mut child = Command::new("wl-paste")
        .args(["--watch", "true"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                "wl-paste is not installed (install wl-clipboard for Wayland support)".to_string()
            } else {
                format!("Failed to run wl-paste: {error}")
            }
        })?;

    for _ in 0..20 {
        std::thread::sleep(Duration::from_millis(25));
        match child.try_wait() {
            Ok(None) => continue,
            Ok(Some(status)) => {
                if status.success() {
                    return Ok(());
                }
                let output = child.wait_with_output();
                let stderr = output
                    .as_ref()
                    .map(|o| String::from_utf8_lossy(&o.stderr).into_owned())
                    .unwrap_or_default();
                return Err(map_wayland_protocol_error(&stderr).to_string());
            }
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("Failed to check wl-paste status: {error}"));
            }
        }
    }

    let _ = child.kill();
    let _ = child.wait();
    Ok(())
}

fn is_gnome_desktop() -> bool {
    std::env::var("XDG_CURRENT_DESKTOP")
        .map(|desktop| desktop.to_ascii_lowercase().contains("gnome"))
        .unwrap_or(false)
}

fn is_empty_wayland_clipboard_error(stderr: &str) -> bool {
    let lower = stderr.to_ascii_lowercase();
    lower.contains("nothing is copied") || lower.contains("no selection")
}

fn map_wayland_protocol_error(stderr: &str) -> ClipboardError {
    let trimmed = stderr.trim();
    let lower = trimmed.to_ascii_lowercase();
    if lower.contains("doesn't support")
        || lower.contains("data-control")
        || lower.contains("data_control")
    {
        if is_gnome_desktop() {
            return ClipboardError::Backend(
                "GNOME Wayland does not support wlr-data-control/ext-data-control; \
                 run with GDK_BACKEND=x11 or use a GNOME Shell clipboard extension"
                    .into(),
            );
        }
        return ClipboardError::Backend(format!(
            "Wayland compositor does not support data-control protocol: {trimmed}"
        ));
    }

    if trimmed.is_empty() {
        ClipboardError::Backend("wl-paste failed with an unknown error".into())
    } else {
        ClipboardError::Backend(trimmed.to_string())
    }
}

fn select_wayland_mime<'a>(mime_types: &'a [String]) -> Option<(&'a str, bool)> {
    const IMAGE_MIMES: &[&str] = &["image/png"];
    const TEXT_MIMES: &[&str] = &[
        "text/plain;charset=utf-8",
        "text/plain",
        "UTF8_STRING",
        "STRING",
        "TEXT",
    ];

    for preferred in IMAGE_MIMES {
        if let Some(found) = mime_types.iter().find(|m| m.as_str() == *preferred) {
            return Some((found.as_str(), true));
        }
    }

    for preferred in TEXT_MIMES {
        if let Some(found) = mime_types.iter().find(|m| m.as_str() == *preferred) {
            return Some((found.as_str(), false));
        }
    }

    None
}

fn run_wl_paste(args: &[&str]) -> Result<Vec<u8>, ClipboardError> {
    let output = Command::new("wl-paste")
        .args(args)
        .output()
        .map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                ClipboardError::Backend(
                    "wl-paste is not installed (install wl-clipboard for Wayland support)".into(),
                )
            } else {
                ClipboardError::Backend(format!("Failed to run wl-paste: {error}"))
            }
        })?;

    if output.status.success() {
        return Ok(output.stdout);
    }

    let stderr = String::from_utf8_lossy(&output.stderr);
    if is_empty_wayland_clipboard_error(&stderr) {
        return Ok(Vec::new());
    }

    Err(map_wayland_protocol_error(&stderr))
}

fn run_wl_copy(mime: &str, bytes: &[u8]) -> Result<(), ClipboardError> {
    let mut child = Command::new("wl-copy")
        .args(["--type", mime])
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                ClipboardError::Backend(
                    "wl-copy is not installed (install wl-clipboard for Wayland support)".into(),
                )
            } else {
                ClipboardError::Backend(format!("Failed to run wl-copy: {error}"))
            }
        })?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(bytes)
            .map_err(|error| ClipboardError::Backend(format!("Failed to write to wl-copy: {error}")))?;
    }

    let output = child
        .wait_with_output()
        .map_err(|error| ClipboardError::Backend(format!("wl-copy failed: {error}")))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(map_wayland_protocol_error(&stderr));
    }
    Ok(())
}

fn install_and_enable_gnome_extension() -> Result<(), String> {
    let data_home = std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .filter(|v| !v.is_empty())
                .map(|home| PathBuf::from(home).join(".local/share"))
        })
        .ok_or_else(|| "Could not determine XDG_DATA_HOME or HOME".to_string())?;

    let ext_dir = data_home.join("gnome-shell/extensions").join(GNOME_EXT_UUID);
    std::fs::create_dir_all(&ext_dir)
        .map_err(|e| format!("Failed to create GNOME extension directory: {e}"))?;

    let meta_path = ext_dir.join("metadata.json");
    if std::fs::read_to_string(&meta_path).ok().as_deref() != Some(GNOME_EXT_METADATA) {
        std::fs::write(&meta_path, GNOME_EXT_METADATA)
            .map_err(|e| format!("Failed to write {}: {e}", meta_path.display()))?;
    }

    let js_path = ext_dir.join("extension.js");
    if std::fs::read_to_string(&js_path).ok().as_deref() != Some(GNOME_EXT_JS) {
        std::fs::write(&js_path, GNOME_EXT_JS)
            .map_err(|e| format!("Failed to write {}: {e}", js_path.display()))?;
    }

    let _ = Command::new("gnome-extensions")
        .args(["enable", GNOME_EXT_UUID])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();

    Ok(())
}

async fn gnome_bridge_read() -> Result<Option<ClipboardContent>, ClipboardError> {
    let conn = Connection::session()
        .await
        .map_err(|e| ClipboardError::Backend(format!("Session D-Bus unavailable: {e}")))?;
    let proxy = Proxy::new(&conn, GNOME_BRIDGE_BUS, GNOME_BRIDGE_PATH, GNOME_BRIDGE_IFACE)
        .await
        .map_err(|e| ClipboardError::Backend(format!("GNOME clipboard bridge unavailable: {e}")))?;

    let (content_type, _mime_type, data): (String, String, Vec<u8>) = proxy
        .call("GetClipboard", &())
        .await
        .map_err(|e| ClipboardError::Backend(format!("GNOME clipboard bridge call failed: {e}")))?;

    if data.is_empty() || content_type.is_empty() {
        return Ok(None);
    }

    if content_type == "image" {
        let decoded = image::load_from_memory_with_format(&data, ImageFormat::Png)
            .map_err(|error| {
                ClipboardError::Backend(format!(
                    "Could not decode GNOME clipboard image: {error}"
                ))
            })?;
        return Ok(Some(ClipboardContent::Image {
            mime_type: "image/png".into(),
            data,
            width: Some(decoded.width()),
            height: Some(decoded.height()),
        }));
    }

    let text = String::from_utf8(data).map_err(|error| {
        ClipboardError::Backend(format!("GNOME clipboard text was not valid UTF-8: {error}"))
    })?;
    if text.is_empty() {
        Ok(None)
    } else {
        Ok(Some(ClipboardContent::Text(text)))
    }
}

async fn gnome_bridge_write(content: &ClipboardContent) -> Result<(), ClipboardError> {
    let (mime, bytes): (&str, Vec<u8>) = match content {
        ClipboardContent::Text(text) => ("text/plain;charset=utf-8", text.as_bytes().to_vec()),
        ClipboardContent::Html(html) => ("text/html", html.as_bytes().to_vec()),
        ClipboardContent::Image {
            mime_type, data, ..
        } => (mime_type.as_str(), data.clone()),
        ClipboardContent::Files(paths) => (
            "text/plain;charset=utf-8",
            paths.join("\n").into_bytes(),
        ),
    };

    let conn = Connection::session()
        .await
        .map_err(|e| ClipboardError::Backend(format!("Session D-Bus unavailable: {e}")))?;
    let proxy = Proxy::new(&conn, GNOME_BRIDGE_BUS, GNOME_BRIDGE_PATH, GNOME_BRIDGE_IFACE)
        .await
        .map_err(|e| ClipboardError::Backend(format!("GNOME clipboard bridge unavailable: {e}")))?;

    proxy
        .call::<_, _, ()>("SetClipboard", &(mime, bytes))
        .await
        .map_err(|e| ClipboardError::Backend(format!("GNOME clipboard bridge write failed: {e}")))
}

#[async_trait]
impl ClipboardProvider for WaylandClipboardProvider {
    async fn read_content(&self) -> Result<Option<ClipboardContent>, ClipboardError> {
        if is_gnome_desktop() {
            match gnome_bridge_read().await {
                Ok(content) => return Ok(content),
                Err(bridge_err) => {
                    let installer = Arc::clone(&self.gnome_ext_install_attempted);
                    let install_result = tokio::task::spawn_blocking(move || {
                        installer
                            .get_or_init(install_and_enable_gnome_extension)
                            .clone()
                    })
                    .await;
                    if let Ok(Err(err)) = install_result {
                        eprintln!("[clipboard] failed to install GNOME extension: {err}");
                    } else {
                        eprintln!(
                            "[clipboard] GNOME bridge unavailable ({bridge_err}); installed/enabled {GNOME_EXT_UUID}. Log out and back in once to activate background clipboard capture."
                        );
                    }
                    return Err(ClipboardError::Backend(
                        "GNOME Shell clipboard extension installed (clipvault-clipboard@clipvault.com). \
                         Log out and back in once to enable background clipboard capture on GNOME Wayland."
                            .into(),
                    ));
                }
            }
        }

        let data_control_supported = match self.data_control_support.get() {
            Some(res) => res.clone(),
            None => {
                let support = Arc::clone(&self.data_control_support);
                tokio::task::spawn_blocking(move || support.get_or_init(probe_data_control).clone())
                    .await
                    .map_err(|error| ClipboardError::Task(error.to_string()))?
            }
        };

        if let Err(message) = data_control_supported {
            return Err(ClipboardError::Backend(message));
        }

        tokio::task::spawn_blocking(move || {
            let raw_types = run_wl_paste(&["--list-types"])?;
            if raw_types.is_empty() {
                return Ok(None);
            }

            let mime_types: Vec<String> = String::from_utf8_lossy(&raw_types)
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .map(ToOwned::to_owned)
                .collect();

            let Some((mime, is_image)) = select_wayland_mime(&mime_types) else {
                return Ok(None);
            };

            let payload = run_wl_paste(&["--no-newline", "--type", mime])?;
            if payload.is_empty() {
                return Ok(None);
            }

            if is_image {
                let decoded = image::load_from_memory_with_format(&payload, ImageFormat::Png)
                    .map_err(|error| {
                        ClipboardError::Backend(format!(
                            "Could not decode Wayland clipboard image: {error}"
                        ))
                    })?;
                return Ok(Some(ClipboardContent::Image {
                    mime_type: "image/png".into(),
                    data: payload,
                    width: Some(decoded.width()),
                    height: Some(decoded.height()),
                }));
            }

            let text = String::from_utf8(payload).map_err(|error| {
                ClipboardError::Backend(format!("Clipboard text was not valid UTF-8: {error}"))
            })?;
            if text.is_empty() {
                Ok(None)
            } else {
                Ok(Some(ClipboardContent::Text(text)))
            }
        })
        .await
        .map_err(|error| ClipboardError::Task(error.to_string()))?
    }

    async fn write_content(&self, content: &ClipboardContent) -> Result<(), ClipboardError> {
        if is_gnome_desktop() && gnome_bridge_write(content).await.is_ok() {
            return Ok(());
        }

        let content = content.clone();
        tokio::task::spawn_blocking(move || match content {
            ClipboardContent::Text(text) => run_wl_copy("text/plain;charset=utf-8", text.as_bytes()),
            ClipboardContent::Html(html) => run_wl_copy("text/html", html.as_bytes()),
            ClipboardContent::Image {
                mime_type, data, ..
            } => run_wl_copy(&mime_type, &data),
            ClipboardContent::Files(paths) => {
                run_wl_copy("text/plain;charset=utf-8", paths.join("\n").as_bytes())
            }
        })
        .await
        .map_err(|error| ClipboardError::Task(error.to_string()))?
    }
}

/// Creates the appropriate clipboard provider for the current Linux display session.
pub fn make_provider() -> Arc<dyn ClipboardProvider> {
    match detect_session() {
        LinuxSession::Wayland => Arc::new(WaylandClipboardProvider::new()),
        LinuxSession::X11 | LinuxSession::Unknown => Arc::new(DesktopClipboardProvider::new()),
    }
}

/// Backwards-compatible name for the desktop clipboard provider.
///
/// New code should use [`DesktopClipboardProvider`].
pub type LinuxClipboardProvider = DesktopClipboardProvider;

/// Detects the current Linux display session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinuxSession {
    Wayland,
    X11,
    Unknown,
}

pub fn detect_session() -> LinuxSession {
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        LinuxSession::Wayland
    } else if std::env::var_os("DISPLAY").is_some() {
        LinuxSession::X11
    } else {
        LinuxSession::Unknown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_can_be_created() {
        let _provider = DesktopClipboardProvider::new();
    }

    #[test]
    fn session_detection_returns_a_valid_value() {
        let session = detect_session();

        assert!(matches!(
            session,
            LinuxSession::Wayland | LinuxSession::X11 | LinuxSession::Unknown
        ));
    }

    #[test]
    fn encodes_rgba_clipboard_images_as_png() {
        let image = arboard::ImageData {
            width: 1,
            height: 1,
            bytes: vec![0, 255, 0, 255].into(),
        };

        let content = encode_clipboard_image(image).unwrap();
        let ClipboardContent::Image {
            mime_type,
            data,
            width,
            height,
        } = content
        else {
            panic!("expected image content");
        };

        assert_eq!(mime_type, "image/png");
        assert_eq!((width, height), (Some(1), Some(1)));
        assert_eq!(&data[..8], b"\x89PNG\r\n\x1a\n");
    }

    #[test]
    fn make_provider_succeeds() {
        let _provider = make_provider();
    }

    #[test]
    fn selects_image_before_text_on_wayland() {
        let mimes = vec![
            "text/plain;charset=utf-8".to_string(),
            "image/png".to_string(),
        ];
        assert_eq!(select_wayland_mime(&mimes), Some(("image/png", true)));
    }

    #[test]
    fn selects_utf8_text_on_wayland() {
        let mimes = vec!["STRING".to_string(), "text/plain;charset=utf-8".to_string()];
        assert_eq!(
            select_wayland_mime(&mimes),
            Some(("text/plain;charset=utf-8", false))
        );
    }

    #[test]
    fn recognizes_empty_wayland_clipboard_stderr() {
        assert!(is_empty_wayland_clipboard_error("Nothing is copied\n"));
        assert!(!is_empty_wayland_clipboard_error(
            "Compositor doesn't support the protocol wlr-data-control"
        ));
    }
}
