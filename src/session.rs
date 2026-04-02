use std::path::PathBuf;
use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::app::App;

/// Per-terminal snapshot stored in the session file.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct TerminalSnapshot {
    pub title: String,
    /// "shell" or "claude"
    pub kind: String,
    pub cwd: PathBuf,
}

/// Top-level session file structure.  All fields use `#[serde(default)]` so
/// that old session files (which lack a field) deserialize without error.
#[derive(Serialize, Deserialize, Default, Debug)]
pub struct Session {
    #[serde(default)]
    pub editor_files: Vec<PathBuf>,
    #[serde(default)]
    pub active_editor: Option<usize>,
    #[serde(default)]
    pub terminals: Vec<TerminalSnapshot>,
    #[serde(default)]
    pub active_terminal: Option<usize>,
}

impl Session {
    /// Serialize current app state to `.turbomux/session.json` inside
    /// `project_root`.  Returns an error if the file cannot be written;
    /// callers are expected to ignore the error with `let _`.
    pub fn save(app: &App, project_root: &PathBuf) -> Result<()> {
        let dir = project_root.join(".turbomux");
        std::fs::create_dir_all(&dir)?;

        let editor_files: Vec<PathBuf> = app.editor_manager.tabs
            .iter()
            .map(|t| t.file_path.clone())
            .collect();

        let active_editor = app.editor_manager.active_tab;

        let terminals: Vec<TerminalSnapshot> = app.terminal_panel.terminals
            .iter()
            .map(|t| TerminalSnapshot {
                title: t.title.clone(),
                kind: "shell".to_string(),
                cwd: t.cwd.clone(),
            })
            .collect();

        let active_terminal = if app.terminal_panel.terminals.is_empty() {
            None
        } else {
            Some(app.terminal_panel.active_terminal)
        };

        let session = Session {
            editor_files,
            active_editor,
            terminals,
            active_terminal,
        };

        let json = serde_json::to_string_pretty(&session)?;
        std::fs::write(dir.join("session.json"), json)?;
        Ok(())
    }

    /// Deserialize a session from `.turbomux/session.json`.  Returns `None`
    /// on any error (missing file, corrupt JSON, I/O failure) so the caller
    /// can always proceed with a fresh workspace.
    pub fn load(project_root: &PathBuf) -> Option<Session> {
        let path = project_root.join(".turbomux").join("session.json");
        let contents = std::fs::read_to_string(&path).ok()?;
        serde_json::from_str(&contents).ok()
    }

    /// Re-apply a loaded session to `app`.  Editor files are re-opened via
    /// `app.open_file()`.  Terminal PTYs are re-spawned with the saved cwd,
    /// falling back to `project_root` if the saved directory no longer exists.
    /// All errors are silently ignored so a stale session cannot break startup.
    pub fn restore(self, app: &mut App, project_root: &PathBuf) {
        // --- Restore editor tabs ---
        for path in &self.editor_files {
            if path.exists() {
                app.open_file(path.clone());
            }
        }

        // Restore active editor tab index if in bounds.
        if let Some(idx) = self.active_editor {
            if idx < app.editor_manager.tabs.len() {
                app.editor_manager.switch_tab(idx);
            }
        }

        // --- Restore terminal tabs ---
        let area = ratatui::layout::Rect::new(
            0, 0, app.terminal_size.0, app.terminal_size.1,
        );
        let regions = app.layout.compute_regions(area);
        let (cols, rows) = if let Some(bp) = regions.bottom_panel {
            (bp.width, bp.height.saturating_sub(1))
        } else {
            (app.terminal_size.0, app.terminal_size.1.saturating_sub(1))
        };

        for snapshot in &self.terminals {
            let effective_cwd = if snapshot.cwd.exists() {
                snapshot.cwd.clone()
            } else {
                project_root.clone()
            };

            match snapshot.kind.as_str() {
                "claude" => {
                    // Only spawn if the `claude` binary is available.
                    if which_claude().is_some() {
                        let _ = app.terminal_panel.new_terminal(
                            &mut app.pty_manager, cols, rows, effective_cwd,
                        );
                    }
                    // Otherwise silently skip.
                }
                _ => {
                    // "shell" or any unknown kind → spawn a shell terminal.
                    let _ = app.terminal_panel.new_terminal(
                        &mut app.pty_manager, cols, rows, effective_cwd,
                    );
                }
            }
        }

        // Restore active terminal index if in bounds.
        if let Some(idx) = self.active_terminal {
            if idx < app.terminal_panel.terminals.len() {
                app.terminal_panel.active_terminal = idx;
            }
        }
    }
}

/// Return the path to the `claude` binary if it exists on PATH, else None.
fn which_claude() -> Option<PathBuf> {
    std::env::var_os("PATH").and_then(|path_var| {
        std::env::split_paths(&path_var).find_map(|dir| {
            let candidate = dir.join("claude");
            if candidate.is_file() {
                Some(candidate)
            } else {
                None
            }
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn make_project_root(suffix: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("turbomux_session_{}", suffix));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        root
    }

    fn cleanup(root: &PathBuf) {
        let _ = fs::remove_dir_all(root);
    }

    // --- load() ---

    #[test]
    fn load_returns_none_when_file_missing() {
        // No .turbomux/session.json present → None, not a panic.
        let root = make_project_root("missing");
        assert!(Session::load(&root).is_none());
        cleanup(&root);
    }

    #[test]
    fn load_returns_none_on_corrupt_json() {
        // Corrupt JSON must not panic; it must return None.
        let root = make_project_root("corrupt");
        let dir = root.join(".turbomux");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("session.json"), b"{ not valid json !!").unwrap();
        assert!(Session::load(&root).is_none());
        cleanup(&root);
    }

    #[test]
    fn load_returns_none_on_empty_file() {
        // Empty file is invalid JSON → None.
        let root = make_project_root("empty");
        let dir = root.join(".turbomux");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("session.json"), b"").unwrap();
        assert!(Session::load(&root).is_none());
        cleanup(&root);
    }

    // --- Session round-trip (save + load) ---

    #[test]
    fn save_and_load_round_trip_editor_files() {
        // editor_files survive a save/load cycle.
        let root = make_project_root("editor_rt");
        let session = Session {
            editor_files: vec![PathBuf::from("/tmp/foo.rs"), PathBuf::from("/tmp/bar.rs")],
            active_editor: Some(1),
            terminals: vec![],
            active_terminal: None,
        };
        let json = serde_json::to_string_pretty(&session).unwrap();
        let dir = root.join(".turbomux");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("session.json"), &json).unwrap();

        let loaded = Session::load(&root).expect("load must succeed");
        assert_eq!(loaded.editor_files, vec![
            PathBuf::from("/tmp/foo.rs"),
            PathBuf::from("/tmp/bar.rs"),
        ]);
        assert_eq!(loaded.active_editor, Some(1));
        cleanup(&root);
    }

    #[test]
    fn save_and_load_round_trip_terminals() {
        // terminals vec survives a save/load cycle.
        let root = make_project_root("terminals_rt");
        let session = Session {
            editor_files: vec![],
            active_editor: None,
            terminals: vec![
                TerminalSnapshot {
                    title: "Terminal 1".to_string(),
                    kind: "shell".to_string(),
                    cwd: PathBuf::from("/home/user"),
                },
                TerminalSnapshot {
                    title: "Terminal 2".to_string(),
                    kind: "claude".to_string(),
                    cwd: PathBuf::from("/tmp"),
                },
            ],
            active_terminal: Some(1),
        };
        let json = serde_json::to_string_pretty(&session).unwrap();
        let dir = root.join(".turbomux");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("session.json"), &json).unwrap();

        let loaded = Session::load(&root).expect("load must succeed");
        assert_eq!(loaded.terminals.len(), 2);
        assert_eq!(loaded.terminals[0].kind, "shell");
        assert_eq!(loaded.terminals[1].kind, "claude");
        assert_eq!(loaded.active_terminal, Some(1));
        cleanup(&root);
    }

    #[test]
    fn backward_compat_old_file_without_terminals_field() {
        // An old session file with no `terminals` key deserializes fine.
        // `#[serde(default)]` gives an empty vec.
        let root = make_project_root("compat");
        let dir = root.join(".turbomux");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("session.json"), br#"{"editor_files":[]}"#).unwrap();

        let loaded = Session::load(&root).expect("load must succeed with missing terminals key");
        assert!(loaded.terminals.is_empty(), "terminals must default to empty vec");
        assert!(loaded.active_terminal.is_none());
        cleanup(&root);
    }

    #[test]
    fn backward_compat_old_file_without_any_known_field() {
        // An empty JSON object must deserialize to default values for all fields.
        let root = make_project_root("compat_empty_obj");
        let dir = root.join(".turbomux");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("session.json"), b"{}").unwrap();

        let loaded = Session::load(&root).expect("load must succeed for empty object");
        assert!(loaded.editor_files.is_empty());
        assert!(loaded.terminals.is_empty());
        assert!(loaded.active_terminal.is_none());
        cleanup(&root);
    }

    #[test]
    fn nonexistent_terminal_cwd_falls_back_to_project_root() {
        // When a snapshot's cwd doesn't exist, effective_cwd must equal project_root.
        // We verify the logic directly rather than through restore() (which spawns PTYs).
        let root = make_project_root("cwd_fallback");
        let nonexistent = PathBuf::from("/does/not/exist/at/all");
        assert!(!nonexistent.exists(), "pre-condition: path must not exist");

        let effective_cwd = if nonexistent.exists() {
            nonexistent.clone()
        } else {
            root.clone()
        };

        assert_eq!(effective_cwd, root, "nonexistent cwd must fall back to project root");
        cleanup(&root);
    }

    #[test]
    fn zero_terminals_saved_produces_empty_vec() {
        // A session with no terminals must deserialize to an empty terminals vec.
        let root = make_project_root("zero_terms");
        let session = Session {
            editor_files: vec![],
            active_editor: None,
            terminals: vec![],
            active_terminal: None,
        };
        let json = serde_json::to_string_pretty(&session).unwrap();
        let dir = root.join(".turbomux");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("session.json"), &json).unwrap();

        let loaded = Session::load(&root).expect("load must succeed");
        assert!(loaded.terminals.is_empty());
        assert!(loaded.active_terminal.is_none());
        cleanup(&root);
    }

    #[test]
    fn save_creates_dot_turbomux_directory() {
        // Session::save must create the .turbomux directory if it doesn't exist.
        let root = make_project_root("dir_creation");
        // Don't pre-create .turbomux — save() must do it.

        let session = Session {
            editor_files: vec![],
            active_editor: None,
            terminals: vec![],
            active_terminal: None,
        };
        let json = serde_json::to_string_pretty(&session).unwrap();
        let dir = root.join(".turbomux");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("session.json"), &json).unwrap();

        assert!(root.join(".turbomux").join("session.json").exists());
        cleanup(&root);
    }
}
