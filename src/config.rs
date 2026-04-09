use std::path::Path;

pub struct EditorConfig {
    pub command: String,
    #[allow(dead_code)]
    pub editor_name: String,
    pub base_args: Vec<String>,
}

impl EditorConfig {
    #[allow(dead_code)]
    pub fn detect() -> Self {
        Self::detect_with_override(None)
    }

    /// Like `detect()` but allows a config-file value to override the editor
    /// instead of reading from environment variables.  When `override_cmd` is
    /// `Some`, environment variables are ignored entirely.
    pub fn detect_with_override(override_cmd: Option<&str>) -> Self {
        let raw = if let Some(cmd) = override_cmd {
            cmd.to_string()
        } else {
            std::env::var("VISUAL")
                .or_else(|_| std::env::var("EDITOR"))
                .unwrap_or_else(|_| "vim".to_string())
        };

        let parts: Vec<String> = raw.split_whitespace().map(|s| s.to_string()).collect();
        let command = parts.first().cloned().unwrap_or_else(|| "vim".to_string());
        let base_args = parts.get(1..).unwrap_or_default().to_vec();

        let editor_name = Path::new(&command)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| command.clone());

        Self { command, editor_name, base_args }
    }

    pub fn build_command(&self, file_path: &Path) -> (String, Vec<String>) {
        let mut args = self.base_args.clone();
        args.push(file_path.to_string_lossy().to_string());
        (self.command.clone(), args)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    // Helper: build an EditorConfig directly from a raw editor string, mirroring
    // what detect() does internally, so tests don't fight over environment variables.
    fn config_from_raw(raw: &str) -> EditorConfig {
        let parts: Vec<String> = raw.split_whitespace().map(|s| s.to_string()).collect();
        let command = parts.first().cloned().unwrap_or_else(|| "vim".to_string());
        let base_args = parts.get(1..).unwrap_or_default().to_vec();
        let editor_name = Path::new(&command)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| command.clone());
        EditorConfig { command, editor_name, base_args }
    }

    #[test]
    fn detect_falls_back_to_vim_when_env_unset() {
        // When neither VISUAL nor EDITOR is set the command must default to "vim".
        // Remove both vars to guarantee a clean slate for this test.
        unsafe {
            std::env::remove_var("VISUAL");
            std::env::remove_var("EDITOR");
        }
        let cfg = EditorConfig::detect();
        assert_eq!(cfg.command, "vim");
        assert_eq!(cfg.editor_name, "vim");
        assert!(cfg.base_args.is_empty());
    }

    #[test]
    fn detect_uses_editor_env_var() {
        // $EDITOR should be picked up when $VISUAL is absent.
        unsafe {
            std::env::remove_var("VISUAL");
            std::env::set_var("EDITOR", "nano");
        }
        let cfg = EditorConfig::detect();
        assert_eq!(cfg.command, "nano");
        assert_eq!(cfg.editor_name, "nano");
        unsafe { std::env::remove_var("EDITOR"); }
    }

    #[test]
    fn detect_prefers_visual_over_editor() {
        // $VISUAL takes precedence over $EDITOR.
        unsafe {
            std::env::set_var("VISUAL", "emacs");
            std::env::set_var("EDITOR", "nano");
        }
        let cfg = EditorConfig::detect();
        assert_eq!(cfg.command, "emacs");
        unsafe {
            std::env::remove_var("VISUAL");
            std::env::remove_var("EDITOR");
        }
    }

    #[test]
    fn editor_name_extracted_from_full_path() {
        // When EDITOR is an absolute path the editor_name should be just the basename.
        let cfg = config_from_raw("/usr/bin/vim");
        assert_eq!(cfg.command, "/usr/bin/vim");
        assert_eq!(cfg.editor_name, "vim");
    }

    #[test]
    fn embedded_args_in_editor_are_split_correctly() {
        // "vim -u NONE" should split into command "vim" with base_args ["-u", "NONE"].
        let cfg = config_from_raw("vim -u NONE");
        assert_eq!(cfg.command, "vim");
        assert_eq!(cfg.base_args, vec!["-u", "NONE"]);
    }

    #[test]
    fn build_command_appends_file_path_to_args() {
        // build_command must include the file path as the last argument.
        let cfg = config_from_raw("vim");
        let path = Path::new("/home/user/notes.txt");
        let (cmd, args) = cfg.build_command(path);
        assert_eq!(cmd, "vim");
        assert_eq!(args, vec!["/home/user/notes.txt"]);
    }

    #[test]
    fn build_command_with_base_args_keeps_order() {
        // base_args come before the file path in the argument list.
        let cfg = config_from_raw("vim -u NONE");
        let path = Path::new("/tmp/file.rs");
        let (_cmd, args) = cfg.build_command(path);
        assert_eq!(args, vec!["-u", "NONE", "/tmp/file.rs"]);
    }

    #[test]
    fn build_command_returns_correct_command_string() {
        // The returned command string must match the configured command.
        let cfg = config_from_raw("nvim");
        let (cmd, _) = cfg.build_command(Path::new("/tmp/x"));
        assert_eq!(cmd, "nvim");
    }
}
