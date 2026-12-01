#[cfg(target_os = "linux")]
mod wayland;

use std::str::FromStr;
use std::sync::Arc;

use tauri::{AppHandle, Runtime, plugin::TauriPlugin};
pub use tauri_plugin_global_shortcut::{
    Code, Error, GlobalShortcut, GlobalShortcutExt, Modifiers, Shortcut, ShortcutEvent,
    ShortcutState,
};

/// Default key combination for opening ClipVault's quick popup.
///
/// Windows reserves `Super+V` for its built-in clipboard history, so use a
/// non-reserved shortcut there. Users can change this from ClipVault settings.
#[cfg(target_os = "windows")]
pub const DEFAULT_POPUP_SHORTCUT: &str = "Control+Shift+V";

/// Default key combination for opening ClipVault's quick popup.
#[cfg(not(target_os = "windows"))]
pub const DEFAULT_POPUP_SHORTCUT: &str = "Super+V";

/// Returns whether shortcuts can be changed without restarting the app.
///
/// The XDG portal used on Wayland binds shortcuts for the lifetime of its
/// session, while the native global shortcut backend used by Windows and X11
/// supports registering and unregistering shortcuts at runtime.
pub fn supports_runtime_shortcut_updates() -> bool {
    #[cfg(target_os = "linux")]
    {
        !wayland::is_wayland()
    }

    #[cfg(not(target_os = "linux"))]
    {
        true
    }
}

type HandlerFn<R> = dyn Fn(&AppHandle<R>, &Shortcut, ShortcutEvent) + Send + Sync + 'static;

/// Types that can be converted into a [`Shortcut`].
pub trait IntoShortcut {
    fn into_shortcut(self) -> Result<Shortcut, Error>;
}

impl IntoShortcut for Shortcut {
    fn into_shortcut(self) -> Result<Shortcut, Error> {
        Ok(self)
    }
}

impl IntoShortcut for &str {
    fn into_shortcut(self) -> Result<Shortcut, Error> {
        Shortcut::from_str(self).map_err(|e| Error::GlobalHotkey(e.to_string()))
    }
}

impl IntoShortcut for String {
    fn into_shortcut(self) -> Result<Shortcut, Error> {
        Shortcut::from_str(&self).map_err(|e| Error::GlobalHotkey(e.to_string()))
    }
}

/// Builder for configuring global shortcuts across Wayland and X11/macOS/Windows.
pub struct Builder<R: Runtime> {
    shortcuts: Vec<Shortcut>,
    handler: Option<Arc<HandlerFn<R>>>,
}

impl<R: Runtime> Default for Builder<R> {
    fn default() -> Self {
        Self {
            shortcuts: Vec::new(),
            handler: None,
        }
    }
}

impl<R: Runtime> Builder<R> {
    /// Creates a new [`Builder`] with no shortcuts or handler configured.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a shortcut to be registered.
    pub fn with_shortcut<T: IntoShortcut>(mut self, shortcut: T) -> Result<Self, Error> {
        self.shortcuts.push(shortcut.into_shortcut()?);
        Ok(self)
    }

    /// Adds multiple shortcuts to be registered.
    pub fn with_shortcuts<S, T>(mut self, shortcuts: S) -> Result<Self, Error>
    where
        S: IntoIterator<Item = T>,
        T: IntoShortcut,
    {
        for shortcut in shortcuts {
            self.shortcuts.push(shortcut.into_shortcut()?);
        }
        Ok(self)
    }

    /// Specifies a global shortcut handler triggered for registered shortcuts.
    pub fn with_handler<F>(mut self, handler: F) -> Self
    where
        F: Fn(&AppHandle<R>, &Shortcut, ShortcutEvent) + Send + Sync + 'static,
    {
        self.handler = Some(Arc::new(handler));
        self
    }

    /// Builds the Tauri plugin, using XDG Desktop Portal on Wayland and
    /// `tauri-plugin-global-shortcut` on X11, macOS, and Windows.
    pub fn build(self) -> TauriPlugin<R> {
        #[cfg(target_os = "linux")]
        if wayland::is_wayland() {
            let shortcuts = self.shortcuts;
            let handler = self.handler;
            return tauri::plugin::Builder::<R>::new("global-shortcut")
                .setup(move |app, _api| {
                    let handle = app.clone();
                    let shortcuts = shortcuts.clone();
                    let handler = handler.clone();
                    tauri::async_runtime::spawn(async move {
                        wayland::run_wayland_shortcuts(handle, shortcuts, handler).await;
                    });
                    Ok(())
                })
                .build();
        }

        let mut inner = tauri_plugin_global_shortcut::Builder::<R>::new();
        for shortcut in self.shortcuts {
            inner = inner
                .with_shortcut(shortcut)
                .expect("validated shortcut should convert");
        }
        if let Some(handler) = self.handler {
            inner = inner.with_handler(move |app, shortcut, event| {
                handler(app, shortcut, event);
            });
        }
        inner.build()
    }
}

/// Initializes the global shortcut plugin with default settings.
pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new().build()
}

/// Creates a new [`Builder`] for configuring global shortcuts.
pub fn builder<R: Runtime>() -> Builder<R> {
    Builder::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_shortcut_parsing() {
        let shortcut = Shortcut::from_str(DEFAULT_POPUP_SHORTCUT);
        assert!(shortcut.is_ok(), "Super+V should parse successfully");
        let sc = shortcut.unwrap();
        assert_eq!(sc.key, Code::KeyV);
    }
}
