use super::*;
use crate::keybindings::InputMode;

impl App {
    pub fn execute_command(&mut self, cmd: crate::keybindings::command::Command) {
        use crate::keybindings::command::Command::*;
        match cmd {
            Quit => self.running = false,
            ToggleSidebar => {
                self.layout.toggle_sidebar();
                if !self.layout.sidebar_visible && self.focus == Focus::Sidebar {
                    self.apply_focus(Focus::Editor);
                }
            }
            ToggleTerminalPanel => {
                self.layout.toggle_bottom_panel();
                if !self.layout.bottom_panel_visible && self.focus == Focus::Terminal {
                    self.apply_focus(Focus::Editor);
                }
            }
            FocusSidebar => {
                if self.layout.sidebar_visible {
                    self.apply_focus(Focus::Sidebar);
                }
            }
            FocusEditor => {
                self.apply_focus(Focus::Editor);
            }
            FocusTerminal => {
                if self.layout.bottom_panel_visible {
                    self.apply_focus(Focus::Terminal);
                }
            }
            NewTerminal => {
                // Ensure bottom panel is visible first
                if !self.layout.bottom_panel_visible {
                    self.layout.toggle_bottom_panel();
                }
                let regions = self.layout.compute_regions(
                    ratatui::layout::Rect::new(0, 0, self.terminal_size.0, self.terminal_size.1)
                );
                if let Some(bp) = regions.bottom_panel {
                    let cwd = std::env::current_dir().unwrap_or_default();
                    let _ = self.terminal_panel.new_terminal(
                        &mut self.pty_manager, bp.width, bp.height.saturating_sub(1), cwd
                    );
                    self.apply_focus(Focus::Terminal);
                }
            }
            SpawnClaude => {
                if !self.layout.bottom_panel_visible {
                    self.layout.toggle_bottom_panel();
                }
                let regions = self.layout.compute_regions(
                    ratatui::layout::Rect::new(0, 0, self.terminal_size.0, self.terminal_size.1)
                );
                if let Some(bp) = regions.bottom_panel {
                    let cwd = std::env::current_dir().unwrap_or_default();
                    match self.terminal_panel.new_claude_terminal(
                        &mut self.pty_manager, bp.width, bp.height.saturating_sub(1), cwd,
                        self.hook_socket_path.as_deref(),
                    ) {
                        Ok(pane_id) => {
                            self.apply_focus(Focus::Terminal);
                            if !self.claude_poller_active {
                                let tx = self.pty_manager.event_tx().clone();
                                crate::claude::start_poller(pane_id, tx);
                                self.claude_poller_active = true;
                            }
                            // Register hooks in ~/.claude/settings.json
                            if self.hook_socket_path.is_some() {
                                let exe = std::env::current_exe()
                                    .map(|p| p.to_string_lossy().to_string())
                                    .unwrap_or_else(|_| "turbomux".to_string());
                                let hook_cmd = format!("{} --hook-send", exe);
                                let _ = crate::claude::hooks::install_hooks(&hook_cmd);
                            }
                        }
                        Err(_) => {
                            self.flash_message = Some(("Claude Code not found -- is 'claude' installed?", std::time::Instant::now()));
                        }
                    }
                }
            }
            CloseTab => {
                match self.focus {
                    Focus::Editor => {
                        if let Some(idx) = self.editor_manager.active_tab {
                            if let Some(pane_id) = self.editor_manager.close_tab(idx) {
                                self.pty_manager.close_pane(pane_id);
                                self.sync_tab_bar();
                            }
                        }
                        // If no editor pane remains after the close, recover focus
                        if self.editor_manager.active_pane_id().is_none() {
                            self.recover_focus();
                        }
                    }
                    Focus::Terminal => {
                        let idx = self.terminal_panel.active_terminal;
                        if idx < self.terminal_panel.terminals.len() {
                            self.terminal_panel.close_terminal(idx, &mut self.pty_manager);
                        }
                        // If no terminal pane remains after the close, recover focus
                        if self.terminal_panel.active_pane_id().is_none() {
                            self.recover_focus();
                        }
                    }
                    _ => {}
                }
            }
            NextTab => {
                if let Some(active) = self.editor_manager.active_tab {
                    let next = (active + 1) % self.editor_manager.tabs.len().max(1);
                    self.editor_manager.switch_tab(next);
                    self.sync_tab_bar();
                }
            }
            PrevTab => {
                if let Some(active) = self.editor_manager.active_tab {
                    let prev = if active == 0 { self.editor_manager.tabs.len().saturating_sub(1) } else { active - 1 };
                    self.editor_manager.switch_tab(prev);
                    self.sync_tab_bar();
                }
            }
            NextTerminal => self.terminal_panel.next_terminal(),
            PrevTerminal => self.terminal_panel.prev_terminal(),
            ToggleTerminalSplit => self.terminal_panel.toggle_split(),
            OpenCommandPalette => {
                self.open_palette();
            }
            OpenFileFinder => {
                self.open_file_finder();
            }
            MoveFocusLeft | MoveFocusUp => {
                // Move focus to sidebar or previous panel
                if self.focus == Focus::Editor && self.layout.sidebar_visible {
                    self.apply_focus(Focus::Sidebar);
                } else if self.focus == Focus::Terminal {
                    self.apply_focus(Focus::Editor);
                }
            }
            MoveFocusRight | MoveFocusDown => {
                if self.focus == Focus::Sidebar {
                    self.apply_focus(Focus::Editor);
                } else if self.focus == Focus::Editor && self.layout.bottom_panel_visible {
                    self.apply_focus(Focus::Terminal);
                }
            }
            ResizeLeft => {
                if self.layout.sidebar_width_percent > 5 {
                    self.layout.sidebar_width_percent -= 5;
                }
            }
            ResizeRight => {
                if self.layout.sidebar_width_percent < 50 {
                    self.layout.sidebar_width_percent += 5;
                }
            }
            ResizeUp => {
                if self.layout.bottom_panel_height_percent > 10 {
                    self.layout.bottom_panel_height_percent -= 5;
                }
            }
            ResizeDown => {
                if self.layout.bottom_panel_height_percent < 80 {
                    self.layout.bottom_panel_height_percent += 5;
                }
            }
            CycleFocusForward => self.cycle_focus(),
            CycleFocusReverse => self.cycle_focus_reverse(),
            CycleStatusBarTheme => {
                self.status_bar_theme = (self.status_bar_theme + 1) % StatusBarTheme::SCHEMES.len();
                let name = StatusBarTheme::SCHEMES[self.status_bar_theme].name;
                // Use a static str for the flash message
                let msg = match name {
                    "Dark" => "Status bar: Dark",
                    "Ocean" => "Status bar: Ocean",
                    "Forest" => "Status bar: Forest",
                    "Sunset" => "Status bar: Sunset",
                    "Light" => "Status bar: Light",
                    _ => "Status bar: theme changed",
                };
                self.flash_message = Some((msg, std::time::Instant::now()));
            }
            EnterScrollMode => {
                // Only enter scroll mode when focused on a terminal pane.
                if self.focus == Focus::Terminal {
                    self.keybinding_manager.enter_mode(InputMode::ScrollMode);
                    self.scroll_search_input = None;
                } else {
                    self.flash_message = Some(("Scroll mode requires terminal focus", std::time::Instant::now()));
                }
            }
            ExitScrollMode => {
                self.with_active_terminal_mut(|pane| {
                    pane.buffer.exit_scroll_mode();
                    pane.buffer.search_query = None;
                    pane.buffer.search_matches.clear();
                    pane.buffer.current_match = 0;
                });
                self.scroll_search_input = None;
                self.keybinding_manager.exit_to_previous();
            }
            ScrollUp => {
                self.with_active_terminal_mut(|pane| pane.buffer.scroll_view_up(1));
            }
            ScrollDown => {
                self.with_active_terminal_mut(|pane| pane.buffer.scroll_view_down(1));
            }
            ScrollPageUp => {
                let page = self.terminal_size.1 as usize;
                self.with_active_terminal_mut(|pane| pane.buffer.scroll_view_up(page));
            }
            ScrollPageDown => {
                let page = self.terminal_size.1 as usize;
                self.with_active_terminal_mut(|pane| pane.buffer.scroll_view_down(page));
            }
            SearchNext => {
                self.with_active_terminal_mut(|pane| pane.buffer.search_next());
            }
            SearchPrev => {
                self.with_active_terminal_mut(|pane| pane.buffer.search_prev());
            }
            // SearchInPane is handled directly in handle_scroll_mode_key; this arm
            // exists to satisfy exhaustiveness but is a no-op from execute_command.
            SearchInPane => {}
            EnterSelectMode => {
                if self.focus == Focus::Terminal {
                    if let Some(pane_id) = self.terminal_panel.active_pane_id() {
                        if let Some(pane) = self.pty_manager.get_pane_mut(pane_id) {
                            let sb_len = pane.buffer.scrollback.len();
                            let row = sb_len + pane.buffer.cursor_row as usize;
                            let col = pane.buffer.cursor_col as usize;
                            pane.buffer.start_selection(row, col);
                        }
                        self.keybinding_manager.enter_mode(InputMode::SelectMode);
                    } else {
                        self.flash_message = Some(("No terminal pane focused", std::time::Instant::now()));
                    }
                } else {
                    self.flash_message = Some(("Select mode requires Terminal focus", std::time::Instant::now()));
                }
            }
            YankSelection => {
                // No-op here — yank is handled inside handle_select_mode_key when 'y' is pressed.
            }
            ExitSelectMode => {
                self.exit_select_mode();
            }
            _ => {} // ZoomPane, SplitHorizontal, SplitVertical, ClosePaneFocused -- stubs for now
        }
    }
}
