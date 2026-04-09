use super::*;
use crossterm::event::{KeyCode, KeyModifiers};
use crate::keybindings::command::Command;

impl App {
    pub(super) fn handle_scroll_mode_key(&mut self, key: crossterm::event::KeyEvent) {
        // Ctrl+Space re-enters prefix mode even from scroll mode (handled upstream).
        // If search input is active, route chars into it.
        if self.scroll_search_input.is_some() {
            match key.code {
                KeyCode::Esc => {
                    self.scroll_search_input = None;
                }
                KeyCode::Enter => {
                    let query = self.scroll_search_input.take().unwrap_or_default();
                    if let Some(pane_id) = self.terminal_panel.active_pane_id() {
                        if let Some(pane) = self.pty_manager.get_pane_mut(pane_id) {
                            pane.buffer.search_query = if query.is_empty() { None } else { Some(query.clone()) };
                            pane.buffer.run_search(&query);
                        }
                    }
                }
                KeyCode::Backspace => {
                    if let Some(ref mut s) = self.scroll_search_input {
                        s.pop();
                    }
                }
                KeyCode::Char(c) => {
                    if let Some(ref mut s) = self.scroll_search_input {
                        s.push(c);
                    }
                }
                _ => {}
            }
            return;
        }

        match (key.code, key.modifiers) {
            (KeyCode::Char('k'), KeyModifiers::NONE) | (KeyCode::Up, KeyModifiers::NONE) => {
                self.execute_command(Command::ScrollUp);
            }
            (KeyCode::Char('j'), KeyModifiers::NONE) | (KeyCode::Down, KeyModifiers::NONE) => {
                self.execute_command(Command::ScrollDown);
            }
            (KeyCode::Char('u'), KeyModifiers::NONE) => {
                self.execute_command(Command::ScrollPageUp);
            }
            (KeyCode::Char('d'), KeyModifiers::NONE) => {
                self.execute_command(Command::ScrollPageDown);
            }
            (KeyCode::Char('/'), KeyModifiers::NONE) => {
                self.scroll_search_input = Some(String::new());
            }
            (KeyCode::Char('n'), KeyModifiers::NONE) => {
                self.execute_command(Command::SearchNext);
            }
            (KeyCode::Char('N'), KeyModifiers::SHIFT) => {
                self.execute_command(Command::SearchPrev);
            }
            (KeyCode::Char('q'), KeyModifiers::NONE) | (KeyCode::Esc, KeyModifiers::NONE) => {
                self.execute_command(Command::ExitScrollMode);
            }
            _ => {}
        }
    }
}
