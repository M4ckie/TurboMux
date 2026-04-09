use super::*;
use crossterm::event::{MouseButton, MouseEventKind};

impl App {
    pub fn handle_mouse(&mut self, mouse: crossterm::event::MouseEvent) {
        let area = ratatui::layout::Rect::new(0, 0, self.terminal_size.0, self.terminal_size.1);
        let regions = self.layout.compute_regions(area);

        let col = mouse.column;
        let row = mouse.row;

        match mouse.kind {
            // ── Mouse down: start drag or click ─────────────────────────────
            MouseEventKind::Down(MouseButton::Left) => {
                // Check for near-border drag start before checking region focus.
                // Sidebar border: the column where sidebar ends / editor starts.
                if let Some(sidebar_rect) = regions.sidebar {
                    let border_col = sidebar_rect.x + sidebar_rect.width;
                    if col.abs_diff(border_col) <= 1
                        && row >= regions.editor_area.y
                        && row < regions.editor_area.y + regions.editor_area.height
                    {
                        self.drag_state = Some(DragState {
                            kind: DragKind::SidebarBorder,
                            start_col: col,
                            start_row: row,
                            start_percent: self.layout.sidebar_width_percent,
                        });
                        return;
                    }
                }

                // Terminal border: the row where editor ends / bottom panel starts.
                if let Some(bp_rect) = regions.bottom_panel {
                    let border_row = bp_rect.y;
                    if row.abs_diff(border_row) <= 1
                        && col >= area.x
                        && col < area.x + area.width
                    {
                        self.drag_state = Some(DragState {
                            kind: DragKind::TerminalBorder,
                            start_col: col,
                            start_row: row,
                            start_percent: self.layout.bottom_panel_height_percent,
                        });
                        return;
                    }
                }

                // No drag started — handle as a focus click.
                self.handle_mouse_click(col, row, &regions);
            }

            // ── Drag: adjust resize ─────────────────────────────────────────
            MouseEventKind::Drag(MouseButton::Left) => {
                if let Some(ds) = self.drag_state {
                    match ds.kind {
                        DragKind::SidebarBorder => {
                            // Convert absolute column movement to a percent delta based
                            // on the total terminal width.
                            if self.terminal_size.0 == 0 { return; }
                            let total = self.terminal_size.0 as i32;
                            let delta_cols = col as i32 - ds.start_col as i32;
                            let delta_pct = (delta_cols * 100) / total;
                            let new_pct = (ds.start_percent as i32 + delta_pct)
                                .clamp(10, 50) as u16;
                            self.layout.sidebar_width_percent = new_pct;
                        }
                        DragKind::TerminalBorder => {
                            // Available rows between tab_bar and status_bar.
                            let available = (self.terminal_size.1 as i32) - 2;
                            if available <= 0 { return; }
                            let delta_rows = row as i32 - ds.start_row as i32;
                            // Dragging down increases bottom panel height.
                            let delta_pct = (-delta_rows * 100) / available;
                            let new_pct = (ds.start_percent as i32 + delta_pct)
                                .clamp(10, 80) as u16;
                            self.layout.bottom_panel_height_percent = new_pct;
                        }
                    }
                }
            }

            // ── Mouse up: end drag ───────────────────────────────────────────
            MouseEventKind::Up(MouseButton::Left) => {
                self.drag_state = None;
            }

            // ── Scroll wheel ────────────────────────────────────────────────
            MouseEventKind::ScrollUp => {
                if let Some(sidebar_rect) = regions.sidebar {
                    if rect_contains(sidebar_rect, col, row) {
                        self.file_explorer.scroll_up();
                        return;
                    }
                }
                // In terminal bottom panel — scroll the active terminal's buffer.
                if let Some(bp_rect) = regions.bottom_panel {
                    if rect_contains(bp_rect, col, row) {
                        self.with_active_terminal_mut(|pane| pane.buffer.scroll_view_up(3));
                    }
                }
            }

            MouseEventKind::ScrollDown => {
                if let Some(sidebar_rect) = regions.sidebar {
                    if rect_contains(sidebar_rect, col, row) {
                        self.file_explorer.scroll_down();
                        return;
                    }
                }
                if let Some(bp_rect) = regions.bottom_panel {
                    if rect_contains(bp_rect, col, row) {
                        self.with_active_terminal_mut(|pane| pane.buffer.scroll_view_down(3));
                    }
                }
            }

            _ => {}
        }
    }

    /// Handle a left-click that is not on a resize border.
    fn handle_mouse_click(
        &mut self,
        col: u16,
        row: u16,
        regions: &crate::layout::LayoutRegions,
    ) {
        // Editor tab bar click
        if rect_contains(regions.tab_bar, col, row) {
            // Compute which editor tab was clicked by accumulating title widths.
            // Tab format mirrors TabBar rendering: " title " with 1-space padding each side.
            let mut x = regions.tab_bar.x;
            for (i, tab) in self.editor_manager.tabs.iter().enumerate() {
                let label_len = tab.title.len() as u16 + 2; // " title "
                if col >= x && col < x + label_len {
                    self.editor_manager.switch_tab(i);
                    self.sync_tab_bar();
                    self.apply_focus(Focus::Editor);
                    return;
                }
                x += label_len;
            }
            return;
        }

        // Sidebar click
        if let Some(sidebar_rect) = regions.sidebar {
            if rect_contains(sidebar_rect, col, row) {
                self.apply_focus(Focus::Sidebar);

                // Compute inner rect (inside the block border — 1 cell inset on all sides).
                let inner_y = sidebar_rect.y + 1;
                let inner_height = sidebar_rect.height.saturating_sub(2);
                if row >= inner_y && row < inner_y + inner_height {
                    let clicked_line = (row - inner_y) as usize;
                    let entry_idx = self.file_explorer.scroll_offset + clicked_line;
                    if entry_idx < self.file_explorer.entries.len() {
                        self.file_explorer.selected = entry_idx;
                        let is_dir = self.file_explorer.entries[entry_idx].is_dir;
                        if is_dir {
                            self.file_explorer.toggle_expand();
                        } else if let Some(path) = self.file_explorer.select() {
                            self.open_file(path);
                        }
                    }
                }
                return;
            }
        }

        // Editor area click
        if rect_contains(regions.editor_area, col, row) {
            self.apply_focus(Focus::Editor);
            return;
        }

        // Bottom panel click
        if let Some(bp_rect) = regions.bottom_panel {
            if rect_contains(bp_rect, col, row) {
                self.apply_focus(Focus::Terminal);

                // Terminal tab bar: the first inner row of the bottom panel.
                // The tab bar sits at bp_rect.y (top of the panel, before content).
                if row == bp_rect.y {
                    let mut x = bp_rect.x;
                    for (i, tab) in self.terminal_panel.terminals.iter().enumerate() {
                        // Label format from TerminalPanel::render: " [title] " or " [* title] "
                        let label = match tab.kind {
                            crate::terminal_panel::TerminalTabKind::ClaudeCode => {
                                format!(" [* {}] ", tab.title)
                            }
                            crate::terminal_panel::TerminalTabKind::Shell => {
                                format!(" [{}] ", tab.title)
                            }
                        };
                        let label_len = label.len() as u16;
                        if col >= x && col < x + label_len {
                            self.terminal_panel.active_terminal = i;
                            return;
                        }
                        x += label_len;
                    }
                }
            }
        }
    }
}

/// Returns true if (col, row) falls within the bounds of `rect`.
/// A zero-width or zero-height rect never contains any point.
pub fn rect_contains(rect: ratatui::layout::Rect, col: u16, row: u16) -> bool {
    col >= rect.x && col < rect.x + rect.width && row >= rect.y && row < rect.y + rect.height
}
