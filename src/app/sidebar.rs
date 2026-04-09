use super::*;
use crossterm::event::{KeyCode, KeyModifiers};

impl App {
    pub(super) fn handle_sidebar_key(&mut self, key: crossterm::event::KeyEvent) {
        match (key.code, key.modifiers) {
            (KeyCode::Up, KeyModifiers::NONE)
            | (KeyCode::Char('k'), KeyModifiers::NONE)
            | (KeyCode::Char('w'), KeyModifiers::NONE) => {
                self.file_explorer.move_up();
            }
            (KeyCode::Down, KeyModifiers::NONE)
            | (KeyCode::Char('j'), KeyModifiers::NONE)
            | (KeyCode::Char('s'), KeyModifiers::NONE) => {
                self.file_explorer.move_down();
            }
            (KeyCode::Enter, KeyModifiers::NONE)
            | (KeyCode::Right, KeyModifiers::NONE)
            | (KeyCode::Char('l'), KeyModifiers::NONE) => {
                if let Some(entry) = self.file_explorer.selected_entry() {
                    if entry.is_dir {
                        self.file_explorer.toggle_expand();
                    } else {
                        if let Some(path) = self.file_explorer.select() {
                            self.open_file(path);
                        }
                    }
                }
            }
            (KeyCode::Left, KeyModifiers::NONE)
            | (KeyCode::Char('h'), KeyModifiers::NONE)
            | (KeyCode::Char('a'), KeyModifiers::NONE) => {
                // If the selected entry is an expanded dir, collapse it.
                // Otherwise, move to the nearest entry above with depth - 1.
                let should_collapse = self.file_explorer
                    .selected_entry()
                    .map(|e| e.is_dir && e.expanded)
                    .unwrap_or(false);

                if should_collapse {
                    self.file_explorer.toggle_expand();
                } else {
                    let current_depth = self.file_explorer
                        .selected_entry()
                        .map(|e| e.depth)
                        .unwrap_or(0);
                    if current_depth > 0 {
                        let target_depth = current_depth - 1;
                        let current_idx = self.file_explorer.selected;
                        // Walk backwards to find nearest entry with depth == target_depth
                        let parent_idx = self.file_explorer.entries[..current_idx]
                            .iter()
                            .rposition(|e| e.depth == target_depth);
                        if let Some(idx) = parent_idx {
                            self.file_explorer.selected = idx;
                        }
                    }
                }
            }
            (KeyCode::Char('d'), KeyModifiers::NONE) => {
                if let Some(entry) = self.file_explorer.selected_entry() {
                    if entry.is_dir {
                        if !entry.expanded {
                            self.file_explorer.toggle_expand();
                        }
                        // expanded dir: no-op
                    } else {
                        if let Some(path) = self.file_explorer.select() {
                            self.open_file(path);
                        }
                    }
                }
            }
            (KeyCode::Char(' '), KeyModifiers::NONE) => {
                if let Some(entry) = self.file_explorer.selected_entry() {
                    if entry.is_dir {
                        self.file_explorer.toggle_expand();
                    }
                }
            }
            _ => {}
        }
    }
}
