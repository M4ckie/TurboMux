use crossterm::event::{KeyCode, KeyModifiers, KeyEvent};
use ratatui::Frame;
use ratatui::layout::{Alignment, Rect};
use ratatui::style::{Color, Style};
use ratatui::widgets::{Block, Borders, Paragraph};
use crossbeam_channel::Sender;
use crate::config::EditorConfig;
use crate::editor::EditorManager;
use crate::event::AppEvent;
use crate::keybindings::{KeybindingManager, KeyAction, InputMode};
use crate::keybindings::palette::CommandPalette;
use crate::layout::LayoutState;
use crate::layout::tab_bar::TabBar;
use crate::file_explorer::FileExplorer;
use crate::file_explorer::widget::FileExplorerWidget;
use crate::pty::PtyManager;
use crate::terminal_panel::TerminalPanel;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Sidebar,
    Editor,
    Terminal,
}

pub struct App {
    pub running: bool,
    pub focus: Focus,
    pub layout: LayoutState,
    pub tab_bar: TabBar,
    pub file_explorer: FileExplorer,
    pub pty_manager: PtyManager,
    pub terminal_panel: TerminalPanel,
    pub editor_manager: EditorManager,
    pub terminal_size: (u16, u16),
    pub keybinding_manager: KeybindingManager,
    pub command_palette: CommandPalette,
    pub flash_message: Option<(&'static str, std::time::Instant)>,
}

impl App {
    pub fn new(event_tx: Sender<AppEvent>) -> Self {
        Self {
            running: true,
            focus: Focus::Editor,
            layout: LayoutState::default(),
            tab_bar: TabBar::default(),
            file_explorer: FileExplorer::new(std::env::current_dir().unwrap_or_default()),
            pty_manager: PtyManager::new(event_tx),
            terminal_panel: TerminalPanel::new(),
            editor_manager: EditorManager::new(EditorConfig::detect()),
            terminal_size: (80, 24),
            keybinding_manager: KeybindingManager::new(),
            command_palette: CommandPalette::new(),
            flash_message: None,
        }
    }

    pub fn open_file(&mut self, path: std::path::PathBuf) {
        // Check if already open
        if let Some(idx) = self.editor_manager.find_tab_by_path(&path) {
            self.editor_manager.switch_tab(idx);
            self.focus = Focus::Editor;
            self.keybinding_manager.enter_mode(crate::keybindings::InputMode::PtyPassthrough);
            return;
        }
        // Get editor area dimensions from layout
        let regions = self.layout.compute_regions(ratatui::layout::Rect::new(0, 0, self.terminal_size.0, self.terminal_size.1));
        let (cmd, args) = self.editor_manager.config.build_command(&path);
        let args_refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
        let cwd = path.parent().map(|p| p.to_path_buf());
        match self.pty_manager.spawn(&cmd, &args_refs, regions.editor_area.width, regions.editor_area.height, cwd.as_deref()) {
            Ok(pane_id) => {
                self.editor_manager.add_tab(path, pane_id);
                // Update tab bar
                self.sync_tab_bar();
                self.focus = Focus::Editor;
                self.keybinding_manager.enter_mode(crate::keybindings::InputMode::PtyPassthrough);
            }
            Err(e) => {
                eprintln!("Failed to open editor: {}", e);
            }
        }
    }

    fn sync_tab_bar(&mut self) {
        self.tab_bar.tabs = self.editor_manager.tabs.iter()
            .map(|t| t.title.clone())
            .collect();
        if self.tab_bar.tabs.is_empty() {
            self.tab_bar.tabs = vec!["Welcome".to_string()];
            self.tab_bar.active = 0;
        } else {
            self.tab_bar.active = self.editor_manager.active_tab.unwrap_or(0);
        }
    }

    pub fn handle_event(&mut self, event: AppEvent) {
        match &event {
            AppEvent::PtyOutput { pane_id, data } => {
                self.pty_manager.process_output(*pane_id, data);
                return;
            }
            AppEvent::PtyExit { pane_id } => {
                if self.terminal_panel.owns_pane(*pane_id) {
                    if let Some(idx) = self.terminal_panel.terminals.iter().position(|t| t.pane_id == *pane_id) {
                        self.terminal_panel.close_terminal(idx, &mut self.pty_manager);
                    }
                    // Transition out of PtyPassthrough if no terminal pane remains
                    if self.focus == Focus::Terminal {
                        if self.terminal_panel.active_pane_id().is_none() {
                            self.keybinding_manager.enter_mode(InputMode::Normal);
                        }
                    }
                    // Don't also call close_pane -- close_terminal already does it
                } else {
                    // Editor or unknown pane
                    if self.editor_manager.owns_pane(*pane_id) {
                        if let Some(idx) = self.editor_manager.tabs.iter().position(|t| t.pane_id == *pane_id) {
                            self.editor_manager.close_tab(idx);
                            self.sync_tab_bar();
                        }
                        // Fix BUG-001: transition out of PtyPassthrough when no editor pane remains
                        if self.focus == Focus::Editor {
                            if let Some(pane_id) = self.editor_manager.active_pane_id() {
                                // Another tab is still open — stay in PtyPassthrough
                                let _ = pane_id;
                            } else {
                                // No editor tabs left — switch to Normal mode
                                self.keybinding_manager.enter_mode(InputMode::Normal);
                            }
                        }
                    }
                    self.pty_manager.close_pane(*pane_id);
                }
                return;
            }
            AppEvent::Resize(w, h) => {
                self.terminal_size = (*w, *h);
                let regions = self.layout.compute_regions(ratatui::layout::Rect::new(0, 0, *w, *h));
                // Resize terminal panel PTYs
                if let Some(bp) = regions.bottom_panel {
                    self.terminal_panel.resize_all(bp, &mut self.pty_manager);
                }
                // Resize editor PTYs
                for (pane_id, rect) in self.editor_manager.compute_editor_rects(regions.editor_area) {
                    let _ = self.pty_manager.resize_pane(pane_id, rect.width, rect.height);
                }
                return;
            }
            AppEvent::Tick => {
                self.keybinding_manager.check_timeout(2000);
                if let Some((_, created)) = &self.flash_message {
                    if created.elapsed() > std::time::Duration::from_secs(2) {
                        self.flash_message = None;
                    }
                }
                return;
            }
            _ => {}
        }

        if let AppEvent::Key(key) = event {
            // Check prefix timeout on every key
            self.keybinding_manager.check_timeout(2000);

            // If command palette is open, handle it specially
            if self.keybinding_manager.mode == InputMode::CommandPalette {
                match key.code {
                    KeyCode::Esc => {
                        self.close_palette();
                    }
                    KeyCode::Enter => {
                        let cmd = self.command_palette.confirm();
                        self.close_palette();
                        if let Some(cmd) = cmd {
                            self.execute_command(cmd);
                        }
                    }
                    KeyCode::Up => self.command_palette.move_selection_up(),
                    KeyCode::Down => self.command_palette.move_selection_down(),
                    KeyCode::Backspace => self.command_palette.pop_char(),
                    KeyCode::Char(c) => self.command_palette.push_char(c),
                    _ => {}
                }
                return;
            }

            // Process through keybinding manager
            let action = self.keybinding_manager.process_key(key);
            match action {
                KeyAction::Execute(cmd) => self.execute_command(cmd),
                KeyAction::FlashMessage(msg) => {
                    self.flash_message = Some((msg, std::time::Instant::now()));
                }
                KeyAction::PassToFocused => {
                    // Route to appropriate PTY based on focus
                    match self.focus {
                        Focus::Terminal => {
                            if let Some(pane_id) = self.terminal_panel.active_pane_id() {
                                if let Some(bytes) = crate::pty::keys::key_to_bytes(&key) {
                                    let _ = self.pty_manager.write_to_pane(pane_id, &bytes);
                                }
                            }
                        }
                        Focus::Editor => {
                            if let Some(pane_id) = self.editor_manager.active_pane_id() {
                                if let Some(bytes) = crate::pty::keys::key_to_bytes(&key) {
                                    let _ = self.pty_manager.write_to_pane(pane_id, &bytes);
                                }
                            }
                        }
                        Focus::Sidebar => {
                            // Handle sidebar navigation
                            self.handle_sidebar_key(key);
                        }
                    }
                }
                KeyAction::Consumed => {
                    // Tab cycles focus regardless of which panel is focused
                    if key.code == KeyCode::Tab && key.modifiers == KeyModifiers::NONE
                        && self.keybinding_manager.mode == InputMode::Normal
                    {
                        self.cycle_focus();
                    } else if self.focus == Focus::Sidebar {
                        self.handle_sidebar_key(key);
                    }
                }
            }
        }
    }

    fn open_palette(&mut self) {
        self.command_palette.open();
        self.keybinding_manager.enter_mode(InputMode::CommandPalette);
    }

    fn close_palette(&mut self) {
        self.command_palette.close();
        self.keybinding_manager.exit_to_previous();
    }

    fn handle_sidebar_key(&mut self, key: KeyEvent) {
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

    fn execute_command(&mut self, cmd: crate::keybindings::command::Command) {
        use crate::keybindings::command::Command::*;
        match cmd {
            Quit => self.running = false,
            ToggleSidebar => {
                self.layout.toggle_sidebar();
                if !self.layout.sidebar_visible && self.focus == Focus::Sidebar {
                    self.focus = Focus::Editor;
                    if self.editor_manager.active_pane_id().is_some() {
                        self.keybinding_manager.enter_mode(InputMode::PtyPassthrough);
                    } else {
                        self.keybinding_manager.enter_mode(InputMode::Normal);
                    }
                }
            }
            ToggleTerminalPanel => {
                self.layout.toggle_bottom_panel();
                if !self.layout.bottom_panel_visible && self.focus == Focus::Terminal {
                    self.focus = Focus::Editor;
                    if self.editor_manager.active_pane_id().is_some() {
                        self.keybinding_manager.enter_mode(InputMode::PtyPassthrough);
                    } else {
                        self.keybinding_manager.enter_mode(InputMode::Normal);
                    }
                }
            }
            FocusSidebar => {
                if self.layout.sidebar_visible {
                    self.focus = Focus::Sidebar;
                    self.keybinding_manager.enter_mode(InputMode::Normal);
                }
            }
            FocusEditor => {
                self.focus = Focus::Editor;
                if self.editor_manager.active_pane_id().is_some() {
                    self.keybinding_manager.enter_mode(InputMode::PtyPassthrough);
                } else {
                    self.keybinding_manager.enter_mode(InputMode::Normal);
                }
            }
            FocusTerminal => {
                if self.layout.bottom_panel_visible {
                    self.focus = Focus::Terminal;
                    if self.terminal_panel.active_pane_id().is_some() {
                        self.keybinding_manager.enter_mode(InputMode::PtyPassthrough);
                    } else {
                        self.keybinding_manager.enter_mode(InputMode::Normal);
                    }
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
                    self.focus = Focus::Terminal;
                    self.keybinding_manager.enter_mode(InputMode::PtyPassthrough);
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
                    }
                    Focus::Terminal => {
                        let idx = self.terminal_panel.active_terminal;
                        if idx < self.terminal_panel.terminals.len() {
                            self.terminal_panel.close_terminal(idx, &mut self.pty_manager);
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
            MoveFocusLeft | MoveFocusUp => {
                // Move focus to sidebar or previous panel
                if self.focus == Focus::Editor && self.layout.sidebar_visible {
                    self.focus = Focus::Sidebar;
                    self.keybinding_manager.enter_mode(InputMode::Normal);
                } else if self.focus == Focus::Terminal {
                    self.focus = Focus::Editor;
                    if self.editor_manager.active_pane_id().is_some() {
                        self.keybinding_manager.enter_mode(InputMode::PtyPassthrough);
                    }
                }
            }
            MoveFocusRight | MoveFocusDown => {
                if self.focus == Focus::Sidebar {
                    self.focus = Focus::Editor;
                    if self.editor_manager.active_pane_id().is_some() {
                        self.keybinding_manager.enter_mode(InputMode::PtyPassthrough);
                    }
                } else if self.focus == Focus::Editor && self.layout.bottom_panel_visible {
                    self.focus = Focus::Terminal;
                    if self.terminal_panel.active_pane_id().is_some() {
                        self.keybinding_manager.enter_mode(InputMode::PtyPassthrough);
                    }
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
            _ => {} // ZoomPane, SplitHorizontal, SplitVertical, ClosePaneFocused -- stubs for now
        }
    }

    fn cycle_focus(&mut self) {
        let mut targets = vec![];
        if self.layout.sidebar_visible {
            targets.push(Focus::Sidebar);
        }
        targets.push(Focus::Editor);
        if self.layout.bottom_panel_visible {
            targets.push(Focus::Terminal);
        }
        if let Some(idx) = targets.iter().position(|f| *f == self.focus) {
            self.focus = targets[(idx + 1) % targets.len()];
        } else {
            self.focus = targets[0];
        }
        match self.focus {
            Focus::Sidebar => self.keybinding_manager.enter_mode(InputMode::Normal),
            Focus::Editor => {
                if self.editor_manager.active_pane_id().is_some() {
                    self.keybinding_manager.enter_mode(InputMode::PtyPassthrough);
                } else {
                    self.keybinding_manager.enter_mode(InputMode::Normal);
                }
            }
            Focus::Terminal => {
                if self.terminal_panel.active_pane_id().is_some() {
                    self.keybinding_manager.enter_mode(InputMode::PtyPassthrough);
                } else {
                    self.keybinding_manager.enter_mode(InputMode::Normal);
                }
            }
        }
    }

    pub fn render(&mut self, frame: &mut Frame) {
        let regions = self.layout.compute_regions(frame.area());

        // Tab bar
        frame.render_widget(&self.tab_bar, regions.tab_bar);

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
            let block = Block::default()
                .borders(Borders::ALL)
                .title(" Terminal ")
                .border_style(Style::default().fg(border_color));
            let inner = block.inner(bottom_rect);
            frame.render_widget(block, bottom_rect);
            self.terminal_panel.render(inner, frame.buffer_mut(), &self.pty_manager);
        }

        // Set cursor position for active PTY pane
        match self.focus {
            Focus::Editor => {
                if let Some(pane_id) = self.editor_manager.active_pane_id() {
                    if let Some(pane) = self.pty_manager.get_pane(pane_id) {
                        // Find the rect this pane is rendered in
                        let rects = self.editor_manager.compute_editor_rects(regions.editor_area);
                        for (id, rect) in rects {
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
            }
            _ => {}
        }

        // Command palette renders on top of everything
        if self.command_palette.visible {
            self.command_palette.render(frame.area(), frame.buffer_mut());
        }

        // Flash message overlay — bottom-right corner, auto-dismissed after 2s
        // Suppress while command palette is open to avoid z-order conflicts
        if !self.command_palette.visible {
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
}
