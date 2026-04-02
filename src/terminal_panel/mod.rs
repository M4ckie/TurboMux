use std::path::PathBuf;
use anyhow::Result;
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style};
use ratatui::widgets::Widget;

use crate::pty::{PaneId, PtyManager};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerminalTabKind {
    Shell,
    ClaudeCode,
}

pub struct TerminalTab {
    pub title: String,
    pub pane_id: PaneId,
    pub kind: TerminalTabKind,
    pub cwd: PathBuf,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum SplitMode {
    Single,
    HorizontalSplit,
}

pub struct TerminalPanel {
    pub terminals: Vec<TerminalTab>,
    pub active_terminal: usize,
    pub split_mode: SplitMode,
    next_id: usize,
}

impl TerminalPanel {
    pub fn new() -> Self {
        Self {
            terminals: vec![],
            active_terminal: 0,
            split_mode: SplitMode::Single,
            next_id: 1,
        }
    }

    pub fn new_terminal(
        &mut self,
        pty_manager: &mut PtyManager,
        cols: u16,
        rows: u16,
        cwd: PathBuf,
    ) -> Result<PaneId> {
        let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/bash".to_string());
        let pane_id = pty_manager.spawn(&shell, &[], cols, rows, Some(&cwd), None)?;
        let title = format!("Terminal {}", self.next_id);
        self.next_id += 1;
        self.terminals.push(TerminalTab { title, pane_id, kind: TerminalTabKind::Shell, cwd });
        self.active_terminal = self.terminals.len() - 1;
        Ok(pane_id)
    }

    pub fn new_claude_terminal(
        &mut self,
        pty_manager: &mut PtyManager,
        cols: u16,
        rows: u16,
        cwd: PathBuf,
        hook_socket_path: Option<&str>,
    ) -> Result<PaneId> {
        // Build env vars for Claude Code hook integration
        let exe_path = std::env::current_exe()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|_| "turbomux".to_string());
        let env_vars: Vec<(String, String)> = if let Some(socket) = hook_socket_path {
            // PtyManager assigns IDs sequentially; peek the next ID
            let next_id = pty_manager.peek_next_id();
            vec![
                ("TURBOMUX_SOCKET".to_string(), socket.to_string()),
                ("TURBOMUX_PANE_ID".to_string(), next_id.to_string()),
                ("TURBOMUX_HOOK_CMD".to_string(), format!("{} --hook-send", exe_path)),
            ]
        } else {
            vec![]
        };
        let env_refs: Vec<(&str, &str)> = env_vars.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        let env_opt = if env_refs.is_empty() { None } else { Some(env_refs.as_slice()) };
        let pane_id = pty_manager.spawn("claude", &[], cols, rows, Some(&cwd), env_opt)?;
        self.terminals.push(TerminalTab {
            title: "Claude Code".to_string(),
            pane_id,
            kind: TerminalTabKind::ClaudeCode,
            cwd,
        });
        self.active_terminal = self.terminals.len() - 1;
        Ok(pane_id)
    }

    pub fn close_terminal(&mut self, index: usize, pty_manager: &mut PtyManager) {
        if index < self.terminals.len() {
            let tab = self.terminals.remove(index);
            pty_manager.close_pane(tab.pane_id);
            if !self.terminals.is_empty() {
                if self.active_terminal >= self.terminals.len() {
                    self.active_terminal = self.terminals.len() - 1;
                }
            } else {
                self.active_terminal = 0;
            }
        }
    }

    pub fn active_pane_id(&self) -> Option<PaneId> {
        self.terminals.get(self.active_terminal).map(|t| t.pane_id)
    }

    pub fn next_terminal(&mut self) {
        if !self.terminals.is_empty() {
            self.active_terminal = (self.active_terminal + 1) % self.terminals.len();
        }
    }

    pub fn prev_terminal(&mut self) {
        if !self.terminals.is_empty() {
            self.active_terminal = if self.active_terminal == 0 {
                self.terminals.len() - 1
            } else {
                self.active_terminal - 1
            };
        }
    }

    pub fn toggle_split(&mut self) {
        self.split_mode = match self.split_mode {
            SplitMode::Single => SplitMode::HorizontalSplit,
            SplitMode::HorizontalSplit => SplitMode::Single,
        };
    }

    pub fn owns_pane(&self, pane_id: PaneId) -> bool {
        self.terminals.iter().any(|t| t.pane_id == pane_id)
    }

    pub fn render(
        &self,
        area: Rect,
        buf: &mut Buffer,
        pty_manager: &PtyManager,
        waiting_panes: &std::collections::HashSet<crate::pty::PaneId>,
        flash_on: bool,
    ) {
        if self.terminals.is_empty() {
            let text = ratatui::widgets::Paragraph::new("No terminals. Press Ctrl+Space n to create one.")
                .alignment(ratatui::layout::Alignment::Center);
            text.render(area, buf);
            return;
        }

        // Reserve 1 row for tab bar
        let chunks = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).split(area);
        let tab_area = chunks[0];
        let content_area = chunks[1];

        // Render tab bar
        let mut x = tab_area.x;
        for (i, tab) in self.terminals.iter().enumerate() {
            let label = match tab.kind {
                TerminalTabKind::ClaudeCode => format!(" [* {}] ", tab.title),
                TerminalTabKind::Shell => format!(" [{}] ", tab.title),
            };
            let is_waiting_flash = waiting_panes.contains(&tab.pane_id) && flash_on;
            let style = if is_waiting_flash {
                Style::default().fg(Color::Yellow).add_modifier(ratatui::style::Modifier::BOLD)
            } else {
                match (i == self.active_terminal, tab.kind) {
                (true, TerminalTabKind::ClaudeCode) => {
                    Style::default().fg(Color::LightCyan).bg(Color::White)
                }
                (true, TerminalTabKind::Shell) => {
                    Style::default().fg(Color::Black).bg(Color::White)
                }
                (false, TerminalTabKind::ClaudeCode) => {
                    Style::default().fg(Color::LightCyan)
                }
                (false, TerminalTabKind::Shell) => {
                    Style::default().fg(Color::DarkGray)
                }
            }
            };
            let width = label.len() as u16;
            if x + width > tab_area.x + tab_area.width {
                break;
            }
            buf.set_string(x, tab_area.y, &label, style);
            x += width;
        }

        // Render terminal content
        match self.split_mode {
            SplitMode::Single => {
                if let Some(pane_id) = self.active_pane_id() {
                    if let Some(pane) = pty_manager.get_pane(pane_id) {
                        pane.render(content_area, buf);
                    }
                }
            }
            SplitMode::HorizontalSplit => {
                let halves = Layout::horizontal([
                    Constraint::Percentage(50),
                    Constraint::Percentage(50),
                ]).split(content_area);

                if let Some(pane_id) = self.active_pane_id() {
                    if let Some(pane) = pty_manager.get_pane(pane_id) {
                        pane.render(halves[0], buf);
                    }
                }
                // Second pane: next terminal or same
                let second_idx = if self.terminals.len() > 1 {
                    (self.active_terminal + 1) % self.terminals.len()
                } else {
                    self.active_terminal
                };
                if let Some(tab) = self.terminals.get(second_idx) {
                    if let Some(pane) = pty_manager.get_pane(tab.pane_id) {
                        pane.render(halves[1], buf);
                    }
                }
            }
        }
    }

    pub fn resize_all(&self, area: Rect, pty_manager: &mut PtyManager) {
        // Reserve 1 row for tab bar
        let content_height = area.height.saturating_sub(1);
        let (cols, rows) = match self.split_mode {
            SplitMode::Single => (area.width, content_height),
            SplitMode::HorizontalSplit => (area.width / 2, content_height),
        };
        for tab in &self.terminals {
            let _ = pty_manager.resize_pane(tab.pane_id, cols, rows);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Inject fake TerminalTab entries directly, bypassing PtyManager.
    fn push_tab(panel: &mut TerminalPanel, title: &str, pane_id: PaneId) {
        panel.terminals.push(TerminalTab {
            title: title.to_string(),
            pane_id,
            kind: TerminalTabKind::Shell,
            cwd: PathBuf::from("/tmp"),
        });
    }

    // --- new() ---

    #[test]
    fn new_creates_empty_panel() {
        // A freshly constructed panel has no terminals.
        let panel = TerminalPanel::new();
        assert!(panel.terminals.is_empty());
    }

    #[test]
    fn new_active_terminal_starts_at_zero() {
        // active_terminal index defaults to 0 even when empty.
        let panel = TerminalPanel::new();
        assert_eq!(panel.active_terminal, 0);
    }

    #[test]
    fn new_split_mode_is_single() {
        // Default split mode must be Single.
        let panel = TerminalPanel::new();
        assert_eq!(panel.split_mode, SplitMode::Single);
    }

    // --- active_pane_id ---

    #[test]
    fn active_pane_id_on_empty_returns_none() {
        // No terminals means no active pane.
        let panel = TerminalPanel::new();
        assert_eq!(panel.active_pane_id(), None);
    }

    #[test]
    fn active_pane_id_returns_pane_of_active_terminal() {
        // The pane_id of the currently active terminal tab is returned.
        let mut panel = TerminalPanel::new();
        push_tab(&mut panel, "Term 1", 42);
        panel.active_terminal = 0;
        assert_eq!(panel.active_pane_id(), Some(42));
    }

    // --- next_terminal / prev_terminal ---

    #[test]
    fn next_terminal_advances_index() {
        // next_terminal increments active_terminal by one.
        let mut panel = TerminalPanel::new();
        push_tab(&mut panel, "A", 1);
        push_tab(&mut panel, "B", 2);
        push_tab(&mut panel, "C", 3);
        panel.active_terminal = 0;
        panel.next_terminal();
        assert_eq!(panel.active_terminal, 1);
    }

    #[test]
    fn next_terminal_wraps_around_to_zero() {
        // next_terminal at the last index wraps back to 0.
        let mut panel = TerminalPanel::new();
        push_tab(&mut panel, "A", 1);
        push_tab(&mut panel, "B", 2);
        panel.active_terminal = 1;
        panel.next_terminal();
        assert_eq!(panel.active_terminal, 0);
    }

    #[test]
    fn next_terminal_on_empty_panel_does_not_panic() {
        // Calling next_terminal with no terminals must be a no-op.
        let mut panel = TerminalPanel::new();
        panel.next_terminal(); // must not panic
        assert_eq!(panel.active_terminal, 0);
    }

    #[test]
    fn prev_terminal_decrements_index() {
        // prev_terminal decrements active_terminal by one.
        let mut panel = TerminalPanel::new();
        push_tab(&mut panel, "A", 1);
        push_tab(&mut panel, "B", 2);
        push_tab(&mut panel, "C", 3);
        panel.active_terminal = 2;
        panel.prev_terminal();
        assert_eq!(panel.active_terminal, 1);
    }

    #[test]
    fn prev_terminal_wraps_around_to_last() {
        // prev_terminal at index 0 wraps to the last terminal.
        let mut panel = TerminalPanel::new();
        push_tab(&mut panel, "A", 1);
        push_tab(&mut panel, "B", 2);
        push_tab(&mut panel, "C", 3);
        panel.active_terminal = 0;
        panel.prev_terminal();
        assert_eq!(panel.active_terminal, 2);
    }

    #[test]
    fn prev_terminal_on_empty_panel_does_not_panic() {
        // Calling prev_terminal with no terminals must be a no-op.
        let mut panel = TerminalPanel::new();
        panel.prev_terminal(); // must not panic
    }

    #[test]
    fn next_then_prev_returns_to_original_index() {
        // next followed immediately by prev should leave the index unchanged.
        let mut panel = TerminalPanel::new();
        push_tab(&mut panel, "A", 1);
        push_tab(&mut panel, "B", 2);
        panel.active_terminal = 0;
        panel.next_terminal();
        panel.prev_terminal();
        assert_eq!(panel.active_terminal, 0);
    }

    // --- toggle_split ---

    #[test]
    fn toggle_split_single_becomes_horizontal() {
        // Toggling from Single mode switches to HorizontalSplit.
        let mut panel = TerminalPanel::new();
        assert_eq!(panel.split_mode, SplitMode::Single);
        panel.toggle_split();
        assert_eq!(panel.split_mode, SplitMode::HorizontalSplit);
    }

    #[test]
    fn toggle_split_horizontal_becomes_single() {
        // Toggling from HorizontalSplit mode switches back to Single.
        let mut panel = TerminalPanel::new();
        panel.toggle_split();
        panel.toggle_split();
        assert_eq!(panel.split_mode, SplitMode::Single);
    }

    // --- owns_pane ---

    #[test]
    fn owns_pane_returns_true_for_known_pane() {
        // A pane_id that belongs to one of the terminals should return true.
        let mut panel = TerminalPanel::new();
        push_tab(&mut panel, "T", 77);
        assert!(panel.owns_pane(77));
    }

    #[test]
    fn owns_pane_returns_false_for_unknown_pane_id() {
        // A pane_id not in the panel must return false.
        let mut panel = TerminalPanel::new();
        push_tab(&mut panel, "T", 77);
        assert!(!panel.owns_pane(999));
    }

    #[test]
    fn owns_pane_returns_false_when_panel_is_empty() {
        // An empty panel owns no panes.
        let panel = TerminalPanel::new();
        assert!(!panel.owns_pane(1));
    }
}
