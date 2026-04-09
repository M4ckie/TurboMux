use serde::Deserialize;

/// User configuration loaded from `~/.config/turbomux/config.toml`.
///
/// Every field is optional so a partial or missing file still produces a
/// valid value via `Default`.
#[derive(Debug, Deserialize, Default)]
pub struct TurbomuxConfig {
    /// Override editor command (e.g. "helix", "nvim", "/usr/bin/vim -u NONE").
    /// Takes precedence over the $VISUAL / $EDITOR environment variables.
    pub editor: Option<String>,
    /// Status-bar theme name (case-insensitive, e.g. "Dark").
    pub theme: Option<String>,
    /// Initial sidebar width as a percentage of total width (0–99).
    pub sidebar_width: Option<u16>,
    /// Whether the sidebar is visible on start.
    pub sidebar_visible: Option<bool>,
    /// Initial terminal-panel height as a percentage of available height (0–99).
    pub terminal_panel_height: Option<u16>,
    /// Whether the terminal panel is visible on start.
    pub terminal_panel_visible: Option<bool>,
    /// Glob patterns to ignore in the file finder (reserved for future use).
    #[allow(dead_code)]
    pub file_finder_ignore: Option<Vec<String>>,
}

impl TurbomuxConfig {
    /// Load config from `~/.config/turbomux/config.toml`.
    ///
    /// Returns `Default` if the file does not exist or cannot be parsed.
    /// Never panics or propagates errors to the caller.
    pub fn load() -> Self {
        let path = match dirs_path() {
            Some(p) => p,
            None => return Self::default(),
        };

        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            // File absent — not an error, just use defaults.
            Err(_) => return Self::default(),
        };

        match toml::from_str::<Self>(&text) {
            Ok(cfg) => cfg,
            // Malformed TOML — fall back to defaults, do not crash.
            Err(e) => {
                log::warn!("Failed to parse {:?}: {e}. Using defaults.", path);
                Self::default()
            }
        }
    }
}

/// Return the expected config file path, or None if the home dir is unknown.
fn dirs_path() -> Option<std::path::PathBuf> {
    // Use $HOME rather than pulling in the `dirs` crate.
    let home = std::env::var("HOME").ok()?;
    Some(std::path::PathBuf::from(home).join(".config").join("turbomux").join("config.toml"))
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_has_all_fields_none() {
        let cfg = TurbomuxConfig::default();
        assert!(cfg.editor.is_none());
        assert!(cfg.theme.is_none());
        assert!(cfg.sidebar_width.is_none());
        assert!(cfg.sidebar_visible.is_none());
        assert!(cfg.terminal_panel_height.is_none());
        assert!(cfg.terminal_panel_visible.is_none());
        assert!(cfg.file_finder_ignore.is_none());
    }

    #[test]
    fn load_with_nonexistent_file_returns_default() {
        // Point HOME at a temp dir that has no config file.
        let tmp = tempfile::tempdir().unwrap();
        // Safety: env var mutation is test-only, single-threaded in this test.
        unsafe { std::env::set_var("HOME", tmp.path()); }
        let cfg = TurbomuxConfig::load();
        assert!(cfg.editor.is_none());
        assert!(cfg.sidebar_width.is_none());
        unsafe { std::env::remove_var("HOME"); }
    }

    #[test]
    fn valid_toml_populates_fields() {
        let toml = r#"
editor = "helix"
theme = "Dark"
sidebar_width = 30
sidebar_visible = false
terminal_panel_height = 40
terminal_panel_visible = true
file_finder_ignore = ["target", ".git"]
"#;
        let cfg: TurbomuxConfig = toml::from_str(toml).unwrap();
        assert_eq!(cfg.editor.as_deref(), Some("helix"));
        assert_eq!(cfg.theme.as_deref(), Some("Dark"));
        assert_eq!(cfg.sidebar_width, Some(30));
        assert_eq!(cfg.sidebar_visible, Some(false));
        assert_eq!(cfg.terminal_panel_height, Some(40));
        assert_eq!(cfg.terminal_panel_visible, Some(true));
        let ignore = cfg.file_finder_ignore.unwrap();
        assert_eq!(ignore, vec!["target", ".git"]);
    }

    #[test]
    fn invalid_toml_returns_default_without_panicking() {
        let tmp = tempfile::tempdir().unwrap();
        let config_dir = tmp.path().join(".config").join("turbomux");
        std::fs::create_dir_all(&config_dir).unwrap();
        std::fs::write(config_dir.join("config.toml"), b"this is not valid = = toml!!!").unwrap();

        unsafe { std::env::set_var("HOME", tmp.path()); }
        let cfg = TurbomuxConfig::load();
        // Must not panic, and must return defaults.
        assert!(cfg.editor.is_none());
        unsafe { std::env::remove_var("HOME"); }
    }
}
