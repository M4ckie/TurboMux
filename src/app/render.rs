use super::*;
use ratatui::Frame;
use ratatui::layout::{Alignment, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};
use crate::file_explorer::widget::FileExplorerWidget;
use crate::keybindings::InputMode;

impl App {
    pub fn render(&mut self, frame: &mut Frame) {
        let regions = self.layout.compute_regions(frame.area());

        // Tab bar
        frame.render_widget(&self.tab_bar, regions.tab_bar);

        // Tab bar right-aligned widgets: live git branch + short status
        if let Some(ref gs) = self.git_status {
            let tb = regions.tab_bar;
            let mut git_spans = vec![
                Span::styled(gs.branch.clone(), Style::default().fg(Color::Green).add_modifier(Modifier::BOLD)),
            ];
            if gs.added > 0 {
                git_spans.push(Span::styled(format!(" +{}", gs.added), Style::default().fg(Color::Green)));
            }
            if gs.modified > 0 {
                git_spans.push(Span::styled(format!(" ~{}", gs.modified), Style::default().fg(Color::Yellow)));
            }
            if gs.deleted > 0 {
                git_spans.push(Span::styled(format!(" -{}", gs.deleted), Style::default().fg(Color::Red)));
            }
            git_spans.push(Span::raw(" "));
            let git_line = Line::from(git_spans);
            let git_len = git_line.width() as u16;
            if git_len + 2 < tb.width {
                let x = tb.x + tb.width - git_len;
                frame.buffer_mut().set_line(x, tb.y, &git_line, git_len);
            }
        }

        // Sidebar
        if let Some(sidebar_rect) = regions.sidebar {
            let focused = self.focus == Focus::Sidebar;
            let border_color = if focused { Color::Blue } else { Color::DarkGray };
            let block = Block::default()
                .borders(Borders::ALL)
                .title(" Explorer ")
                .border_style(Style::default().fg(border_color));
            let inner = block.inner(sidebar_rect);
            frame.render_widget(block, sidebar_rect);
            frame.render_stateful_widget(FileExplorerWidget, inner, &mut self.file_explorer);
        }

        // Editor area
        {
            let border_color = if self.focus == Focus::Editor { Color::Blue } else { Color::DarkGray };
            let block = Block::default()
                .borders(Borders::ALL)
                .title(" Editor ")
                .border_style(Style::default().fg(border_color));
            let inner = block.inner(regions.editor_area);
            frame.render_widget(block, regions.editor_area);

            if self.editor_manager.tabs.is_empty() {
                let text = Paragraph::new("Open a file to begin")
                    .alignment(Alignment::Center);
                frame.render_widget(text, inner);
            } else {
                let rects = self.editor_manager.compute_editor_rects(inner);
                for (pane_id, rect) in rects {
                    if let Some(pane) = self.pty_manager.get_pane(pane_id) {
                        pane.render(rect, frame.buffer_mut());
                    }
                }
            }
        }

        // Bottom panel
        if let Some(bottom_rect) = regions.bottom_panel {
            let border_color = if self.focus == Focus::Terminal { Color::Blue } else { Color::DarkGray };
            // Build panel title: include scroll indicator if active pane is scrolled.
            let panel_title = {
                let scroll_info = self.terminal_panel.active_pane_id()
                    .and_then(|pid| self.pty_manager.get_pane(pid))
                    .and_then(|pane| pane.scroll_indicator());
                if let Some(ref indicator) = scroll_info {
                    format!(" Terminal {} ", indicator)
                } else {
                    " Terminal ".to_string()
                }
            };
            let block = Block::default()
                .borders(Borders::ALL)
                .title(panel_title)
                .border_style(Style::default().fg(border_color));
            let inner = block.inner(bottom_rect);
            frame.render_widget(block, bottom_rect);
            let waiting_panes: std::collections::HashSet<crate::event::PaneId> = self.claude_activity.iter()
                .filter(|(_, entry)| entry.activity == crate::claude::ClaudeActivity::Waiting)
                .map(|(id, _)| *id)
                .collect();
            let flash_on = self.tick_counter % 10 < 5;
            self.terminal_panel.render(inner, frame.buffer_mut(), &self.pty_manager, &waiting_panes, flash_on);
        }

        // Set cursor position for active PTY pane.
        // Suppress cursor in SelectMode — the selection highlight shows intent instead.
        let suppress_cursor = self.keybinding_manager.mode == InputMode::SelectMode;
        if !suppress_cursor { match self.focus {
            Focus::Editor => {
                if let Some(pane_id) = self.editor_manager.active_pane_id() {
                    if let Some(pane) = self.pty_manager.get_pane(pane_id) {
                        // Find the rect this pane is rendered in
                        let rects = self.editor_manager.compute_editor_rects(regions.editor_area);
                        for (id, _rect) in rects {
                            if id == pane_id {
                                // Use the inner area (inside the Editor block border)
                                let block = ratatui::widgets::Block::default().borders(Borders::ALL);
                                let inner = block.inner(regions.editor_area);
                                if let Some((x, y)) = pane.cursor_position(inner) {
                                    frame.set_cursor_position((x, y));
                                }
                                break;
                            }
                        }
                    }
                }
            }
            Focus::Terminal => {
                // Don't show live cursor when in scroll mode (view is detached from live output).
                if self.keybinding_manager.mode != InputMode::ScrollMode {
                if let Some(pane_id) = self.terminal_panel.active_pane_id() {
                    if let Some(pane) = self.pty_manager.get_pane(pane_id) {
                        if let Some(bottom_rect) = regions.bottom_panel {
                            // Account for the Terminal block border + tab bar row
                            let block = ratatui::widgets::Block::default().borders(Borders::ALL);
                            let inner = block.inner(bottom_rect);
                            // Terminal panel reserves 1 row for its own tab bar
                            let content = Rect::new(inner.x, inner.y + 1, inner.width, inner.height.saturating_sub(1));
                            if let Some((x, y)) = pane.cursor_position(content) {
                                frame.set_cursor_position((x, y));
                            }
                        }
                    }
                }
                } // end if not ScrollMode
            }
            _ => {}
        } } // end if !suppress_cursor

        // Status bar
        self.render_status_bar(frame, regions.status_bar);

        // Command palette renders on top of everything
        if self.command_palette.visible {
            self.command_palette.render(frame.area(), frame.buffer_mut());
        }

        // File finder overlay renders above command palette z-order
        if self.file_finder.visible {
            let root = std::env::current_dir().unwrap_or_default();
            self.file_finder.render(frame.area(), frame.buffer_mut(), &root);
        }

        // Flash message overlay — bottom-right corner, auto-dismissed after 2s
        // Suppress while command palette or file finder is open to avoid z-order conflicts
        if !self.command_palette.visible && !self.file_finder.visible {
        if let Some((msg, created)) = self.flash_message {
            if created.elapsed() <= std::time::Duration::from_secs(2) {
                let width = (msg.len() as u16 + 4).min(frame.area().width);
                let x = frame.area().width.saturating_sub(width).saturating_sub(1);
                let y = frame.area().height.saturating_sub(3);
                let rect = ratatui::layout::Rect::new(x, y, width, 3);
                let popup = Paragraph::new(msg)
                    .alignment(ratatui::layout::Alignment::Center)
                    .block(Block::default().borders(Borders::ALL)
                        .border_style(Style::default().fg(Color::Yellow)));
                frame.render_widget(ratatui::widgets::Clear, rect);
                frame.render_widget(popup, rect);
            }
        }
        }
    }

    /// Return the mode indicator label and its background/foreground colors.
    /// Returns (label, bg, fg).
    pub fn mode_indicator(&self) -> (&'static str, Color, Color) {
        match self.keybinding_manager.mode {
            InputMode::Normal => ("NORMAL", Color::DarkGray, Color::White),
            InputMode::PtyPassthrough => match self.focus {
                Focus::Editor => ("EDITOR", Color::Rgb(0, 120, 60), Color::White),
                Focus::Terminal => ("TERMINAL", Color::Rgb(0, 100, 140), Color::White),
                Focus::Sidebar => ("SIDEBAR", Color::DarkGray, Color::White),
            },
            InputMode::PrefixKey => ("PREFIX", Color::Rgb(180, 140, 0), Color::Black),
            InputMode::CommandPalette => ("COMMAND", Color::Rgb(160, 120, 0), Color::White),
            InputMode::Resize => ("RESIZE", Color::Magenta, Color::White),
            InputMode::ScrollMode => ("SCROLL", Color::Magenta, Color::White),
            InputMode::FileFinder => ("FIND", Color::Cyan, Color::Black),
            InputMode::SelectMode => ("SELECT", Color::Rgb(100, 0, 180), Color::White),
        }
    }

    pub(super) fn render_status_bar(&self, frame: &mut Frame, sb: Rect) {
        if sb.height == 0 || sb.width == 0 {
            return;
        }

        let theme = &StatusBarTheme::SCHEMES[self.status_bar_theme];

        // Fill background
        let bg_style = Style::default().bg(theme.bg).fg(theme.fg);
        for x in sb.x..sb.x + sb.width {
            frame.buffer_mut().set_string(x, sb.y, " ", bg_style);
        }

        // ── Left section: mode indicator pill + AI metrics or file info ──────

        // Mode indicator pill
        let (mode_label, mode_bg, mode_fg) = self.mode_indicator();
        let mode_text = format!(" {} ", mode_label);
        let mode_len = mode_text.len() as u16;
        let mode_style = Style::default().bg(mode_bg).fg(mode_fg).add_modifier(Modifier::BOLD);
        frame.buffer_mut().set_string(sb.x, sb.y, &mode_text, mode_style);
        let mut left_cursor = sb.x + mode_len;

        // Separator after mode pill
        if left_cursor + 1 < sb.x + sb.width {
            frame.buffer_mut().set_string(left_cursor, sb.y, " ", bg_style);
            left_cursor += 1;
        }

        // File/terminal info segment
        let info_text: String = match self.focus {
            Focus::Editor => {
                if let Some(idx) = self.editor_manager.active_tab {
                    if let Some(tab) = self.editor_manager.tabs.get(idx) {
                        // Relative path: strip cwd prefix if possible
                        let cwd = std::env::current_dir().unwrap_or_default();
                        let rel = tab.file_path.strip_prefix(&cwd)
                            .map(|p| p.to_string_lossy().to_string())
                            .unwrap_or_else(|_| tab.file_path.to_string_lossy().to_string());

                        // Cursor position from the active pane's buffer
                        let cursor_info = if let Some(pane) = self.pty_manager.get_pane(tab.pane_id) {
                            let row = pane.buffer.cursor_row as u32 + 1;
                            let col = pane.buffer.cursor_col as u32 + 1;
                            format!("  Ln {}, Col {}", row, col)
                        } else {
                            String::new()
                        };

                        format!("{}{}", rel, cursor_info)
                    } else {
                        String::new()
                    }
                } else {
                    String::new()
                }
            }
            Focus::Terminal => {
                if let Some(tab) = self.terminal_panel.terminals.get(self.terminal_panel.active_terminal) {
                    tab.title.clone()
                } else {
                    String::new()
                }
            }
            Focus::Sidebar => String::new(),
        };

        // Claude AI metrics (overrides file info when present)
        let left_spans: Vec<Span> = if let Some(ref metrics) = self.claude_metrics {
            // Context bar: 10 chars filled proportionally
            let pct = metrics.context_percent().clamp(0.0, 100.0);
            let filled = ((pct / 100.0) * 10.0).round() as usize;
            let bar: String = (0..10)
                .map(|i| if i < filled { '\u{2588}' } else { '\u{2591}' })
                .collect();
            let bar_text = format!(" {}", bar);
            let pct_text = format!(" {:.1}%", pct);
            let token_text = if metrics.context_length == 0 {
                format!(" ({}k)", metrics.input_tokens / 1000)
            } else {
                format!(" ({}k/{}k)", metrics.input_tokens / 1000, metrics.context_length / 1000)
            };
            let model_text = metrics.model.as_deref().unwrap_or("unknown").to_string();

            // Activity indicator
            let activity_spans: Vec<Span> = if let Some(active_pane) = self.terminal_panel.active_pane_id() {
                if let Some(entry) = self.claude_activity.get(&active_pane) {
                    let (glyph, label, color, bold) = match &entry.activity {
                        crate::claude::ClaudeActivity::Init => ("", "", Color::Reset, false),
                        crate::claude::ClaudeActivity::Thinking => ("\u{25cf}", "thinking", Color::Cyan, false),
                        crate::claude::ClaudeActivity::Tool(name) => match name.as_str() {
                            "Bash" => ("\u{26a1}", "bash", Color::Yellow, false),
                            "Edit" | "Write" => ("\u{270e}", "editing", Color::Green, false),
                            "Read" | "Grep" | "Glob" => ("\u{25c9}", "reading", Color::Blue, false),
                            "Agent" => ("\u{25c8}", "agent", Color::Magenta, false),
                            other => ("\u{25cf}", other, Color::Cyan, false),
                        },
                        crate::claude::ClaudeActivity::Waiting => ("\u{26a0}", "permission", Color::Yellow, true),
                        crate::claude::ClaudeActivity::Done => ("\u{2713}", "done", Color::Green, false),
                        crate::claude::ClaudeActivity::AgentDone => ("\u{2713}", "agent done", Color::Green, false),
                    };
                    if !glyph.is_empty() {
                        let mut style = Style::default().fg(color).bg(theme.bg);
                        if bold { style = style.add_modifier(Modifier::BOLD); }
                        vec![
                            Span::styled(" | ", Style::default().fg(theme.muted).bg(theme.bg)),
                            Span::styled(format!("{} {}", glyph, label), style),
                        ]
                    } else { vec![] }
                } else { vec![] }
            } else { vec![] };

            let mut spans = vec![
                Span::styled(bar_text, Style::default().fg(theme.accent).bg(theme.bg)),
                Span::styled(pct_text, Style::default().fg(theme.accent).bg(theme.bg).add_modifier(Modifier::BOLD)),
                Span::styled(token_text, Style::default().fg(theme.muted).bg(theme.bg)),
            ];
            spans.extend(activity_spans);
            spans.push(Span::styled(" | ", Style::default().fg(theme.muted).bg(theme.bg)));
            spans.push(Span::styled(model_text, Style::default().fg(theme.highlight).bg(theme.bg)));
            if let Some(ref crew) = metrics.crew_member {
                spans.push(Span::styled(" | ", Style::default().fg(theme.muted).bg(theme.bg)));
                spans.push(Span::styled(
                    crew.clone(),
                    Style::default().fg(theme.highlight).bg(theme.bg).add_modifier(Modifier::BOLD),
                ));
            }
            spans
        } else if !info_text.is_empty() {
            vec![Span::styled(info_text.clone(), Style::default().fg(theme.fg).bg(theme.bg))]
        } else {
            vec![Span::styled("turbomux", Style::default().fg(theme.accent).bg(theme.bg))]
        };

        let available_left = sb.width.saturating_sub(mode_len + 1);
        if available_left > 0 {
            let left_line = Line::from(left_spans);
            frame.buffer_mut().set_line(left_cursor, sb.y, &left_line, available_left);
        }

        // ── Right section: git, time, theme ────────────────────────────────

        // Collect right-side segments, then render if they fit.
        // Build right text from innermost (time+theme) outward to git.

        // Current time HH:MM
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let seconds_in_day = now % 86400;
        let hours = seconds_in_day / 3600;
        let minutes = (seconds_in_day % 3600) / 60;
        let time_str = format!("{:02}:{:02}", hours, minutes);
        let theme_name = theme.name;

        // Session timer for Claude
        let timer_segment = if let Some(ref metrics) = self.claude_metrics {
            if let Some(session_start) = metrics.session_start {
                let elapsed = session_start
                    .elapsed()
                    .unwrap_or(std::time::Duration::ZERO)
                    .as_secs();
                let formatted = if elapsed < 60 {
                    format!("{}s", elapsed)
                } else if elapsed < 3600 {
                    format!("{}m {}s", elapsed / 60, elapsed % 60)
                } else {
                    format!("{}h {}m", elapsed / 3600, (elapsed % 3600) / 60)
                };
                format!(" {} |", formatted)
            } else {
                String::new()
            }
        } else {
            String::new()
        };

        // Git info
        let git_segment = if let Some(ref gs) = self.git_status {
            let mut s = format!(" {}", gs.branch);
            if gs.added > 0 { s.push_str(&format!(" +{}", gs.added)); }
            if gs.modified > 0 { s.push_str(&format!(" ~{}", gs.modified)); }
            if gs.deleted > 0 { s.push_str(&format!(" -{}", gs.deleted)); }
            s.push_str(" |");
            s
        } else {
            String::new()
        };

        // Build right spans — rendered right-aligned
        // Drop sections from left of right-block if width is tight.
        // Always keep: time + theme.
        // Width thresholds (approximate):
        //   time+theme  ~20 chars minimum
        //   + git       ~35 chars
        //   + timer     depends on elapsed
        let time_theme_text = format!("{}{} {} ", timer_segment, time_str, theme_name);
        let time_theme_len = time_theme_text.len() as u16;

        let with_git_text = format!("{}{}", git_segment, time_theme_text);
        let with_git_len = with_git_text.len() as u16;

        // Minimum width: mode indicator already placed
        if sb.width < mode_len + 2 {
            return;
        }

        if with_git_len + mode_len + 4 <= sb.width {
            // Enough room for git + time + theme
            let rx = sb.x + sb.width.saturating_sub(with_git_len);
            // Render git info with color
            if let Some(ref gs) = self.git_status {
                let mut git_spans = vec![
                    Span::styled(
                        format!(" {} ", gs.branch),
                        Style::default().fg(Color::Green).add_modifier(Modifier::BOLD).bg(theme.bg),
                    ),
                ];
                if gs.added > 0 {
                    git_spans.push(Span::styled(
                        format!("+{}", gs.added),
                        Style::default().fg(Color::Green).bg(theme.bg),
                    ));
                }
                if gs.modified > 0 {
                    git_spans.push(Span::styled(
                        format!(" ~{}", gs.modified),
                        Style::default().fg(Color::Yellow).bg(theme.bg),
                    ));
                }
                if gs.deleted > 0 {
                    git_spans.push(Span::styled(
                        format!(" -{}", gs.deleted),
                        Style::default().fg(Color::Red).bg(theme.bg),
                    ));
                }
                git_spans.push(Span::styled(" | ", Style::default().fg(theme.muted).bg(theme.bg)));
                let git_line = Line::from(git_spans);
                let git_display_len = git_line.width() as u16;
                frame.buffer_mut().set_line(rx, sb.y, &git_line, git_display_len);
                let time_x = rx + git_display_len;
                let remaining = sb.x + sb.width - time_x;
                let time_line = Line::from(vec![
                    Span::styled(&timer_segment as &str, Style::default().fg(theme.muted).bg(theme.bg)),
                    Span::styled(format!("{} ", time_str), Style::default().fg(theme.fg).bg(theme.bg)),
                    Span::styled(format!("{} ", theme_name), Style::default().fg(theme.muted).bg(theme.bg)),
                ]);
                frame.buffer_mut().set_line(time_x, sb.y, &time_line, remaining);
            } else {
                let right_line = Line::from(vec![
                    Span::styled(&timer_segment as &str, Style::default().fg(theme.muted).bg(theme.bg)),
                    Span::styled(format!("{} ", time_str), Style::default().fg(theme.fg).bg(theme.bg)),
                    Span::styled(format!("{} ", theme_name), Style::default().fg(theme.muted).bg(theme.bg)),
                ]);
                frame.buffer_mut().set_line(rx, sb.y, &right_line, sb.x + sb.width - rx);
            }
        } else if time_theme_len + mode_len + 4 <= sb.width {
            // Only time + theme fits
            let rx = sb.x + sb.width.saturating_sub(time_theme_len);
            let right_line = Line::from(vec![
                Span::styled(&timer_segment as &str, Style::default().fg(theme.muted).bg(theme.bg)),
                Span::styled(format!("{} ", time_str), Style::default().fg(theme.fg).bg(theme.bg)),
                Span::styled(format!("{} ", theme_name), Style::default().fg(theme.muted).bg(theme.bg)),
            ]);
            frame.buffer_mut().set_line(rx, sb.y, &right_line, time_theme_len);
        }
        // At very narrow widths, just the mode pill is shown — already rendered above.
    }
}
