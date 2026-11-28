use tauri::{plugin::TauriPlugin, Runtime};
pub use tauri_plugin_global_shortcut::{
    Builder, Code, Error, GlobalShortcut, GlobalShortcutExt, Modifiers, Shortcut, ShortcutEvent,
    ShortcutState,
};

/// Key combination for Super + V.
pub const SHORTCUT_SUPER_V: &str = "Super+V";

/// Initializes the global shortcut plugin with default settings.
pub fn init<R: Runtime>() -> TauriPlugin<R> {
    tauri_plugin_global_shortcut::Builder::new().build()
}

/// Creates a new `Builder` for configuring the global shortcut plugin.
pub fn builder<R: Runtime>() -> Builder<R> {
    tauri_plugin_global_shortcut::Builder::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    #[test]
    fn test_super_v_shortcut_parsing() {
        let shortcut = Shortcut::from_str(SHORTCUT_SUPER_V);
        assert!(shortcut.is_ok(), "Super+V should parse successfully");
        let sc = shortcut.unwrap();
        assert_eq!(sc.mods, Modifiers::SUPER);
        assert_eq!(sc.key, Code::KeyV);
    }
}
