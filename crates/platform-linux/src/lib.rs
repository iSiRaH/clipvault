use arboard::Clipboard;
use async_trait::async_trait;
use clipboard_core::{ClipboardContent, ClipboardError, ClipboardProvider};
use image::{codecs::png::PngEncoder, ExtendedColorType, ImageEncoder};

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
            if let Ok(image) = clipboard.get_image() {
                return encode_clipboard_image(image).map(Some);
            }

            match clipboard.get_text() {
                Ok(text) if !text.is_empty() => Ok(Some(ClipboardContent::Text(text))),
                Ok(_) | Err(_) => Ok(None),
            }
        })
        .await
        .map_err(|error| ClipboardError::Task(error.to_string()))?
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
}
