use super::*;
use crossterm::event::{KeyCode, KeyModifiers};

impl App {
    /// Handle a key event while in SelectMode.
    pub(super) fn handle_select_mode_key(&mut self, key: crossterm::event::KeyEvent) {
        let pane_id = match self.terminal_panel.active_pane_id() {
            Some(id) => id,
            None => {
                self.exit_select_mode();
                return;
            }
        };

        match (key.code, key.modifiers) {
            // Cancel
            (KeyCode::Esc, _) | (KeyCode::Char('q'), KeyModifiers::NONE) => {
                self.exit_select_mode();
            }

            // Yank and exit
            (KeyCode::Char('y'), KeyModifiers::NONE) => {
                let text = if let Some(pane) = self.pty_manager.get_pane(pane_id) {
                    pane.buffer.extract_selected_text()
                } else {
                    String::new()
                };
                self.clipboard.copy_with_osc52(&text);
                self.flash_message = Some(("Yanked to clipboard", std::time::Instant::now()));
                self.exit_select_mode();
            }

            // Movement — h/l (char), j/k (row), 0/$ (line bounds), g/G (top/bottom), u/d (page)
            (KeyCode::Char('h'), KeyModifiers::NONE) => {
                self.select_move(|_vrows, cols, row, col| {
                    (row, col.saturating_sub(1), cols)
                });
            }
            (KeyCode::Char('l'), KeyModifiers::NONE) => {
                let max_col = self.pty_manager.get_pane(pane_id)
                    .map(|p| p.buffer.cols as usize).unwrap_or(80)
                    .saturating_sub(1);
                self.select_move(move |_vrows, cols, row, col| {
                    (row, (col + 1).min(max_col), cols)
                });
            }
            (KeyCode::Char('j'), KeyModifiers::NONE) => {
                self.select_move(|vrows, cols, row, col| {
                    ((row + 1).min(vrows.saturating_sub(1)), col, cols)
                });
            }
            (KeyCode::Char('k'), KeyModifiers::NONE) => {
                self.select_move(|_vrows, cols, row, col| {
                    (row.saturating_sub(1), col, cols)
                });
            }
            (KeyCode::Char('0'), KeyModifiers::NONE) => {
                self.select_move(|_vrows, cols, row, _col| (row, 0, cols));
            }
            (KeyCode::Char('$'), KeyModifiers::NONE) => {
                self.select_move(|_vrows, cols, row, _col| {
                    (row, cols.saturating_sub(1), cols)
                });
            }
            (KeyCode::Char('g'), KeyModifiers::NONE) => {
                self.select_move(|_vrows, cols, _row, col| (0, col, cols));
            }
            (KeyCode::Char('G'), KeyModifiers::NONE) => {
                self.select_move(|vrows, cols, _row, col| {
                    (vrows.saturating_sub(1), col, cols)
                });
            }
            (KeyCode::Char('u'), KeyModifiers::NONE) => {
                let page = self.terminal_size.1 as usize / 2;
                self.select_move(move |_vrows, cols, row, col| {
                    (row.saturating_sub(page), col, cols)
                });
            }
            (KeyCode::Char('d'), KeyModifiers::NONE) => {
                let page = self.terminal_size.1 as usize / 2;
                self.select_move(move |vrows, cols, row, col| {
                    ((row + page).min(vrows.saturating_sub(1)), col, cols)
                });
            }
            (KeyCode::Char('w'), KeyModifiers::NONE) => {
                self.select_move_word(true);
            }
            (KeyCode::Char('b'), KeyModifiers::NONE) => {
                self.select_move_word(false);
            }
            _ => {}
        }
    }

    /// Apply a cursor movement function `f(vrow_count, cols, cur_row, cur_col) -> (new_row, new_col, cols)`
    /// to the selection cursor.
    fn select_move<F>(&mut self, f: F)
    where
        F: FnOnce(usize, usize, usize, usize) -> (usize, usize, usize),
    {
        let pane_id = match self.terminal_panel.active_pane_id() {
            Some(id) => id,
            None => return,
        };
        if let Some(pane) = self.pty_manager.get_pane_mut(pane_id) {
            if let Some((cur_row, cur_col)) = pane.buffer.select_cursor {
                let vrows = pane.buffer.virtual_row_count();
                let cols = pane.buffer.cols as usize;
                let (nr, nc, _) = f(vrows, cols, cur_row, cur_col);
                pane.buffer.move_selection_cursor(nr, nc);
            }
        }
    }

    /// Move selection cursor forward (forward=true) or backward (forward=false) by one word.
    fn select_move_word(&mut self, forward: bool) {
        let pane_id = match self.terminal_panel.active_pane_id() {
            Some(id) => id,
            None => return,
        };
        if let Some(pane) = self.pty_manager.get_pane_mut(pane_id) {
            let Some((mut row, mut col)) = pane.buffer.select_cursor else { return };
            let vrows = pane.buffer.virtual_row_count();
            let cols = pane.buffer.cols as usize;
            if forward {
                loop {
                    if col + 1 < cols {
                        col += 1;
                    } else if row + 1 < vrows {
                        row += 1;
                        col = 0;
                    } else {
                        break;
                    }
                    let ch = pane.buffer.char_at(row, col);
                    if ch != ' ' {
                        let prev_ch = if col > 0 {
                            pane.buffer.char_at(row, col - 1)
                        } else {
                            ' '
                        };
                        if prev_ch == ' ' {
                            break;
                        }
                    }
                }
            } else {
                loop {
                    if col > 0 {
                        col -= 1;
                    } else if row > 0 {
                        row -= 1;
                        col = cols.saturating_sub(1);
                    } else {
                        break;
                    }
                    let ch = pane.buffer.char_at(row, col);
                    if ch != ' ' {
                        let next_ch = if col + 1 < cols {
                            pane.buffer.char_at(row, col + 1)
                        } else {
                            ' '
                        };
                        if next_ch == ' ' || col == 0 {
                            break;
                        }
                    }
                }
            }
            pane.buffer.move_selection_cursor(row, col);
        }
    }

    /// Exit select mode: clear selection, exit to previous keybinding mode.
    pub(super) fn exit_select_mode(&mut self) {
        self.with_active_terminal_mut(|pane| pane.buffer.clear_selection());
        self.keybinding_manager.exit_to_previous();
    }
}
