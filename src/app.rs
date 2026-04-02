use crossterm::event::{KeyCode, KeyModifiers, KeyEvent};
use ratatui::Frame;
use ratatui::layout::{Alignment, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};
use crossbeam_channel::Sender;
use crate::config::EditorConfig;
use crate::config_file::TurbomuxConfig;
use crate::editor::EditorManager;
use crate::event::AppEvent;
use crate::keybindings::{KeybindingManager, KeyAction, InputMode};
use crate::keybindings::palette::CommandPalette;
use crate::file_finder::FileFinder;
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

#[derive(Debug, Clone, Copy)]
pub struct StatusBarTheme {
    pub bg: Color,
    pub fg: Color,
    pub accent: Color,
    pub highlight: Color,
    pub muted: Color,
    pub name: &'static str,
}

impl StatusBarTheme {
    pub const SCHEMES: &[StatusBarTheme] = &[
        StatusBarTheme {
            bg: Color::Black,
            fg: Color::White,
            accent: Color::LightCyan,
            highlight: Color::LightYellow,
            muted: Color::Gray,
            name: "Dark",
        },
        StatusBarTheme {
            bg: Color::Rgb(0, 20, 40),
            fg: Color::White,
            accent: Color::Cyan,
            highlight: Color::LightBlue,
            muted: Color::Rgb(80, 120, 160),
            name: "Ocean",
        },
        StatusBarTheme {
            bg: Color::Rgb(0, 30, 10),
            fg: Color::White,
            accent: Color::Green,
            highlight: Color::LightGreen,
            muted: Color::Rgb(60, 120, 60),
            name: "Forest",
        },
        StatusBarTheme {
            bg: Color::Rgb(50, 15, 5),
            fg: Color::White,
            accent: Color::Rgb(255, 140, 0),
            highlight: Color::LightRed,
            muted: Color::Rgb(140, 80, 40),
            name: "Sunset",
        },
        StatusBarTheme {
            bg: Color::Rgb(220, 220, 220),
            fg: Color::Black,
            accent: Color::Blue,
            highlight: Color::Rgb(0, 60, 160),
            muted: Color::Rgb(100, 100, 100),
            name: "Light",
        },
    ];
}

/// Which border is being dragged to resize panels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DragKind {
    /// Dragging the vertical border between sidebar and editor.
    SidebarBorder,
    /// Dragging the horizontal border between editor/sidebar and terminal panel.
    TerminalBorder,
}

/// Drag state stored when the user presses a mouse button near a resize border.
#[derive(Debug, Clone, Copy)]
pub struct DragState {
    pub kind: DragKind,
    pub start_col: u16,
    pub start_row: u16,
    /// The sidebar_width_percent / bottom_panel_height_percent at drag start.
    pub start_percent: u16,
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
    pub file_finder: FileFinder,
    pub flash_message: Option<(&'static str, std::time::Instant)>,
    pub status_bar_theme: usize,
    pub git_status: Option<crate::git::GitStatus>,
    pub git_last_refresh: std::time::Instant,
    pub claude_metrics: Option<crate::claude::ClaudeMetrics>,
    claude_poller_active: bool,
    pub claude_activity: std::collections::HashMap<crate::event::PaneId, crate::claude::ClaudeActivityEntry>,
    pub hook_socket_path: Option<String>,
    pub tick_counter: u64,
    /// Active search input string while typing '/' in scroll mode. None = not searching.
    pub scroll_search_input: Option<String>,
    /// Active drag-to-resize state. None when not dragging.
    pub drag_state: Option<DragState>,
    /// Clipboard for select-mode yank operations.
    pub clipboard: crate::clipboard::Clipboard,
}

impl App {
    pub fn new(event_tx: Sender<AppEvent>) -> Self {
        Self::new_with_config(event_tx, TurbomuxConfig::default())
    }

    pub fn new_with_config(event_tx: Sender<AppEvent>, config: TurbomuxConfig) -> Self {
        // Resolve editor: config file override takes precedence over env vars.
        let editor_cfg = EditorConfig::detect_with_override(config.editor.as_deref());

        // Build layout with config overrides applied.
        let mut layout = LayoutState::default();
        layout.apply_config(
            config.sidebar_width,
            config.sidebar_visible,
            config.terminal_panel_height,
            config.terminal_panel_visible,
        );

        // Resolve status bar theme index by name (case-insensitive).
        let status_bar_theme = if let Some(ref name) = config.theme {
            StatusBarTheme::SCHEMES
                .iter()
                .position(|s| s.name.eq_ignore_ascii_case(name))
                .unwrap_or(0)
        } else {
            0
        };

        Self {
            running: true,
            focus: Focus::Editor,
            layout,
            tab_bar: TabBar::default(),
            file_explorer: FileExplorer::new(std::env::current_dir().unwrap_or_default()),
            pty_manager: PtyManager::new(event_tx),
            terminal_panel: TerminalPanel::new(),
            editor_manager: EditorManager::new(editor_cfg),
            terminal_size: (80, 24),
            keybinding_manager: KeybindingManager::new(),
            command_palette: CommandPalette::new(),
            file_finder: FileFinder::new(),
            flash_message: None,
            status_bar_theme,
            git_status: crate::git::get_git_status(),
            git_last_refresh: std::time::Instant::now(),
            claude_metrics: None,
            claude_poller_active: false,
            claude_activity: std::collections::HashMap::new(),
            hook_socket_path: None,
            tick_counter: 0,
            scroll_search_input: None,
            drag_state: None,
            clipboard: crate::clipboard::Clipboard::new(),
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
        match self.pty_manager.spawn(&cmd, &args_refs, regions.editor_area.width, regions.editor_area.height, cwd.as_deref(), None) {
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
                        // Clear Claude metrics if this was a ClaudeCode pane
                        if self.terminal_panel.terminals[idx].kind == crate::terminal_panel::TerminalTabKind::ClaudeCode {
                            self.claude_metrics = None;
                            self.claude_poller_active = false;
                            self.claude_activity.remove(pane_id);
                        }
                        self.terminal_panel.close_terminal(idx, &mut self.pty_manager);
                    }
                    // Recover focus if the terminal panel now has no panes
                    if self.focus == Focus::Terminal && self.terminal_panel.active_pane_id().is_none() {
                        self.recover_focus();
                    }
                    // Don't also call close_pane -- close_terminal already does it
                } else {
                    // Editor or unknown pane
                    if self.editor_manager.owns_pane(*pane_id) {
                        if let Some(idx) = self.editor_manager.tabs.iter().position(|t| t.pane_id == *pane_id) {
                            self.editor_manager.close_tab(idx);
                            self.sync_tab_bar();
                        }
                        // Recover focus if the editor now has no panes (fixes BUG-001)
                        if self.focus == Focus::Editor && self.editor_manager.active_pane_id().is_none() {
                            self.recover_focus();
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
                self.tick_counter += 1;
                self.keybinding_manager.check_timeout(2000);
                if let Some((_, created)) = &self.flash_message {
                    if created.elapsed() > std::time::Duration::from_secs(2) {
                        self.flash_message = None;
                    }
                }
                if self.git_last_refresh.elapsed() > std::time::Duration::from_secs(5) {
                    self.git_status = crate::git::get_git_status();
                    self.git_last_refresh = std::time::Instant::now();
                }
                return;
            }
            AppEvent::ClaudeStatus { pane_id: _, metrics } => {
                self.claude_metrics = Some(metrics.clone());
                return;
            }
            AppEvent::ClaudeHook { pane_id, event_type, payload } => {
                // Ignore hooks for panes that no longer exist
                if !self.terminal_panel.owns_pane(*pane_id) {
                    return;
                }
                let now = std::time::Instant::now();
                match event_type.as_str() {
                    "SessionStart" => {
                        self.claude_activity.insert(*pane_id, crate::claude::ClaudeActivityEntry {
                            activity: crate::claude::ClaudeActivity::Init,
                            last_updated: now,
                        });
                    }
                    "UserPromptSubmit" => {
                        self.claude_activity.insert(*pane_id, crate::claude::ClaudeActivityEntry {
                            activity: crate::claude::ClaudeActivity::Thinking,
                            last_updated: now,
                        });
                    }
                    "PreToolUse" => {
                        let tool_name = payload.get("tool_name")
                            .and_then(|v| v.as_str())
                            .unwrap_or("unknown")
                            .to_string();
                        self.claude_activity.insert(*pane_id, crate::claude::ClaudeActivityEntry {
                            activity: crate::claude::ClaudeActivity::Tool(tool_name),
                            last_updated: now,
                        });
                    }
                    "PostToolUse" | "PostToolUseFailure" => {
                        self.claude_activity.insert(*pane_id, crate::claude::ClaudeActivityEntry {
                            activity: crate::claude::ClaudeActivity::Thinking,
                            last_updated: now,
                        });
                    }
                    "PermissionRequest" => {
                        self.claude_activity.insert(*pane_id, crate::claude::ClaudeActivityEntry {
                            activity: crate::claude::ClaudeActivity::Waiting,
                            last_updated: now,
                        });
                    }
                    "Stop" => {
                        self.claude_activity.insert(*pane_id, crate::claude::ClaudeActivityEntry {
                            activity: crate::claude::ClaudeActivity::Done,
                            last_updated: now,
                        });
                    }
                    "SubagentStop" => {
                        self.claude_activity.insert(*pane_id, crate::claude::ClaudeActivityEntry {
                            activity: crate::claude::ClaudeActivity::AgentDone,
                            last_updated: now,
                        });
                    }
                    "SessionEnd" => {
                        self.claude_activity.remove(pane_id);
                    }
                    _ => {
                        // Notification and unknown events: update timestamp only
                        if let Some(entry) = self.claude_activity.get_mut(pane_id) {
                            entry.last_updated = now;
                        }
                    }
                }
                return;
            }
            AppEvent::Mouse(mouse) => {
                let mouse = *mouse;
                self.handle_mouse(mouse);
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

            // If file finder is open, handle it specially
            if self.keybinding_manager.mode == InputMode::FileFinder {
                match key.code {
                    KeyCode::Esc => {
                        self.close_file_finder();
                    }
                    KeyCode::Enter => {
                        let path = self.file_finder.confirm();
                        if let Some(path) = path {
                            self.close_file_finder();
                            self.open_file(path);
                        }
                    }
                    KeyCode::Up => self.file_finder.move_up(),
                    KeyCode::Down => self.file_finder.move_down(),
                    KeyCode::Backspace => self.file_finder.pop_char(),
                    KeyCode::Char(c) => self.file_finder.push_char(c),
                    _ => {}
                }
                return;
            }

            // ScrollMode: handle all scroll/search keys before the generic keybinding manager.
            if self.keybinding_manager.mode == InputMode::ScrollMode {
                self.handle_scroll_mode_key(key);
                return;
            }

            // SelectMode intercept — handle before keybinding manager so that
            // h/j/k/l/y/Esc etc. move the selection rather than being consumed.
            if self.keybinding_manager.mode == InputMode::SelectMode {
                self.handle_select_mode_key(key);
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
                    // Defensive: if in PtyPassthrough but focused pane is gone, recover.
                    let pane_missing = match self.focus {
                        Focus::Editor => self.editor_manager.active_pane_id().is_none(),
                        Focus::Terminal => self.terminal_panel.active_pane_id().is_none(),
                        Focus::Sidebar => false,
                    };
                    if pane_missing {
                        self.recover_focus();
                        return;
                    }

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
                    if self.focus == Focus::Sidebar {
                        self.handle_sidebar_key(key);
                    }
                }
            }
        }
    }

    pub fn handle_mouse(&mut self, mouse: crossterm::event::MouseEvent) {
        use crossterm::event::{MouseButton, MouseEventKind};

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
                        if let Some(pane_id) = self.terminal_panel.active_pane_id() {
                            if let Some(pane) = self.pty_manager.get_pane_mut(pane_id) {
                                pane.buffer.scroll_view_up(3);
                            }
                        }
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
                        if let Some(pane_id) = self.terminal_panel.active_pane_id() {
                            if let Some(pane) = self.pty_manager.get_pane_mut(pane_id) {
                                pane.buffer.scroll_view_down(3);
                            }
                        }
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
                    self.focus = Focus::Editor;
                    if self.editor_manager.active_pane_id().is_some() {
                        self.keybinding_manager.enter_mode(InputMode::PtyPassthrough);
                    }
                    return;
                }
                x += label_len;
            }
            return;
        }

        // Sidebar click
        if let Some(sidebar_rect) = regions.sidebar {
            if rect_contains(sidebar_rect, col, row) {
                self.focus = Focus::Sidebar;
                self.keybinding_manager.enter_mode(InputMode::Normal);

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
            self.focus = Focus::Editor;
            if self.editor_manager.active_pane_id().is_some() {
                self.keybinding_manager.enter_mode(InputMode::PtyPassthrough);
            } else {
                self.keybinding_manager.enter_mode(InputMode::Normal);
            }
            return;
        }

        // Bottom panel click
        if let Some(bp_rect) = regions.bottom_panel {
            if rect_contains(bp_rect, col, row) {
                self.focus = Focus::Terminal;
                if self.terminal_panel.active_pane_id().is_some() {
                    self.keybinding_manager.enter_mode(InputMode::PtyPassthrough);
                } else {
                    self.keybinding_manager.enter_mode(InputMode::Normal);
                }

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

    fn open_palette(&mut self) {
        self.command_palette.open();
        self.keybinding_manager.enter_mode(InputMode::CommandPalette);
    }

    fn close_palette(&mut self) {
        self.command_palette.close();
        self.keybinding_manager.exit_to_previous();
    }

    fn open_file_finder(&mut self) {
        let root = std::env::current_dir().unwrap_or_default();
        self.file_finder.open(&root);
        self.keybinding_manager.enter_mode(InputMode::FileFinder);
    }

    fn close_file_finder(&mut self) {
        self.file_finder.close();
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

    fn handle_scroll_mode_key(&mut self, key: KeyEvent) {
        use crate::keybindings::command::Command;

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

    pub fn execute_command(&mut self, cmd: crate::keybindings::command::Command) {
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
                            self.focus = Focus::Terminal;
                            self.keybinding_manager.enter_mode(InputMode::PtyPassthrough);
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
                if let Some(pane_id) = self.terminal_panel.active_pane_id() {
                    if let Some(pane) = self.pty_manager.get_pane_mut(pane_id) {
                        pane.buffer.exit_scroll_mode();
                        pane.buffer.search_query = None;
                        pane.buffer.search_matches.clear();
                        pane.buffer.current_match = 0;
                    }
                }
                self.scroll_search_input = None;
                self.keybinding_manager.exit_to_previous();
            }
            ScrollUp => {
                if let Some(pane_id) = self.terminal_panel.active_pane_id() {
                    if let Some(pane) = self.pty_manager.get_pane_mut(pane_id) {
                        pane.buffer.scroll_view_up(1);
                    }
                }
            }
            ScrollDown => {
                if let Some(pane_id) = self.terminal_panel.active_pane_id() {
                    if let Some(pane) = self.pty_manager.get_pane_mut(pane_id) {
                        pane.buffer.scroll_view_down(1);
                    }
                }
            }
            ScrollPageUp => {
                let page = self.terminal_size.1 as usize;
                if let Some(pane_id) = self.terminal_panel.active_pane_id() {
                    if let Some(pane) = self.pty_manager.get_pane_mut(pane_id) {
                        pane.buffer.scroll_view_up(page);
                    }
                }
            }
            ScrollPageDown => {
                let page = self.terminal_size.1 as usize;
                if let Some(pane_id) = self.terminal_panel.active_pane_id() {
                    if let Some(pane) = self.pty_manager.get_pane_mut(pane_id) {
                        pane.buffer.scroll_view_down(page);
                    }
                }
            }
            SearchNext => {
                if let Some(pane_id) = self.terminal_panel.active_pane_id() {
                    if let Some(pane) = self.pty_manager.get_pane_mut(pane_id) {
                        pane.buffer.search_next();
                    }
                }
            }
            SearchPrev => {
                if let Some(pane_id) = self.terminal_panel.active_pane_id() {
                    if let Some(pane) = self.pty_manager.get_pane_mut(pane_id) {
                        pane.buffer.search_prev();
                    }
                }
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

    /// Handle a key event while in SelectMode.
    fn handle_select_mode_key(&mut self, key: KeyEvent) {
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
                    let ch = pane.buffer.scrollback.get(row)
                        .or_else(|| pane.buffer.grid.get(row.saturating_sub(pane.buffer.scrollback.len())))
                        .and_then(|r| r.get(col))
                        .map(|c| c.ch)
                        .unwrap_or(' ');
                    if ch != ' ' {
                        let prev_ch = if col > 0 {
                            pane.buffer.scrollback.get(row)
                                .or_else(|| pane.buffer.grid.get(row.saturating_sub(pane.buffer.scrollback.len())))
                                .and_then(|r| r.get(col - 1))
                                .map(|c| c.ch)
                                .unwrap_or(' ')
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
                    let ch = pane.buffer.scrollback.get(row)
                        .or_else(|| pane.buffer.grid.get(row.saturating_sub(pane.buffer.scrollback.len())))
                        .and_then(|r| r.get(col))
                        .map(|c| c.ch)
                        .unwrap_or(' ');
                    if ch != ' ' {
                        let next_ch = if col + 1 < cols {
                            pane.buffer.scrollback.get(row)
                                .or_else(|| pane.buffer.grid.get(row.saturating_sub(pane.buffer.scrollback.len())))
                                .and_then(|r| r.get(col + 1))
                                .map(|c| c.ch)
                                .unwrap_or(' ')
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
    fn exit_select_mode(&mut self) {
        if let Some(pane_id) = self.terminal_panel.active_pane_id() {
            if let Some(pane) = self.pty_manager.get_pane_mut(pane_id) {
                pane.buffer.clear_selection();
            }
        }
        self.keybinding_manager.exit_to_previous();
    }

    fn focus_targets(&self) -> Vec<Focus> {
        let mut targets = vec![];
        if self.layout.sidebar_visible {
            targets.push(Focus::Sidebar);
        }
        targets.push(Focus::Editor);
        if self.layout.bottom_panel_visible {
            targets.push(Focus::Terminal);
        }
        targets
    }

    fn apply_focus(&mut self, new_focus: Focus) {
        self.focus = new_focus;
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

    /// Recover from a state where the currently focused pane no longer exists.
    ///
    /// Priority order when the current focus has no live pane:
    ///   1. If focused on Editor and terminal panel is visible with panes -> Terminal + PtyPassthrough
    ///   2. If focused on Terminal and editor has panes -> Editor + PtyPassthrough
    ///   3. If sidebar is visible -> Sidebar + Normal
    ///   4. Fallback -> stay on current focus, Normal mode (no crash)
    fn recover_focus(&mut self) {
        match self.focus {
            Focus::Editor => {
                if self.layout.bottom_panel_visible && self.terminal_panel.active_pane_id().is_some() {
                    self.focus = Focus::Terminal;
                    self.keybinding_manager.enter_mode(InputMode::PtyPassthrough);
                } else if self.layout.sidebar_visible {
                    self.focus = Focus::Sidebar;
                    self.keybinding_manager.enter_mode(InputMode::Normal);
                } else {
                    self.keybinding_manager.enter_mode(InputMode::Normal);
                }
            }
            Focus::Terminal => {
                if self.editor_manager.active_pane_id().is_some() {
                    self.focus = Focus::Editor;
                    self.keybinding_manager.enter_mode(InputMode::PtyPassthrough);
                } else if self.layout.sidebar_visible {
                    self.focus = Focus::Sidebar;
                    self.keybinding_manager.enter_mode(InputMode::Normal);
                } else {
                    self.focus = Focus::Editor;
                    self.keybinding_manager.enter_mode(InputMode::Normal);
                }
            }
            Focus::Sidebar => {
                self.keybinding_manager.enter_mode(InputMode::Normal);
            }
        }
    }

    fn cycle_focus(&mut self) {
        let targets = self.focus_targets();
        let next = if let Some(idx) = targets.iter().position(|f| *f == self.focus) {
            targets[(idx + 1) % targets.len()]
        } else {
            targets[0]
        };
        self.apply_focus(next);
    }

    fn cycle_focus_reverse(&mut self) {
        let targets = self.focus_targets();
        let prev = if let Some(idx) = targets.iter().position(|f| *f == self.focus) {
            targets[(idx + targets.len() - 1) % targets.len()]
        } else {
            targets[targets.len() - 1]
        };
        self.apply_focus(prev);
    }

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

    fn render_status_bar(&self, frame: &mut Frame, sb: Rect) {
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

/// Returns true if (col, row) falls within the bounds of `rect`.
/// A zero-width or zero-height rect never contains any point.
pub fn rect_contains(rect: ratatui::layout::Rect, col: u16, row: u16) -> bool {
    col >= rect.x && col < rect.x + rect.width && row >= rect.y && row < rect.y + rect.height
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config_file::TurbomuxConfig;
    use crossterm::event::{MouseButton, MouseEvent, MouseEventKind, KeyModifiers};
    use ratatui::layout::Rect;

    fn tx() -> crossbeam_channel::Sender<AppEvent> {
        crossbeam_channel::unbounded().0
    }

    // -------------------------------------------------------------------------
    // editor override
    // -------------------------------------------------------------------------

    #[test]
    fn editor_config_override_takes_precedence_over_env_var() {
        // Even when $EDITOR is set to something else, the config value wins.
        unsafe {
            std::env::set_var("EDITOR", "nano");
            std::env::remove_var("VISUAL");
        }
        let cfg = TurbomuxConfig { editor: Some("helix".to_string()), ..Default::default() };
        let app = App::new_with_config(tx(), cfg);
        assert_eq!(app.editor_manager.config.command, "helix");
        unsafe { std::env::remove_var("EDITOR"); }
    }

    // -------------------------------------------------------------------------
    // sidebar_width config
    // -------------------------------------------------------------------------

    #[test]
    fn sidebar_width_config_sets_layout_default() {
        let cfg = TurbomuxConfig { sidebar_width: Some(30), ..Default::default() };
        let app = App::new_with_config(tx(), cfg);
        assert_eq!(app.layout.sidebar_width_percent, 30);
    }

    #[test]
    fn sidebar_visible_false_config_hides_sidebar() {
        let cfg = TurbomuxConfig { sidebar_visible: Some(false), ..Default::default() };
        let app = App::new_with_config(tx(), cfg);
        assert!(!app.layout.sidebar_visible);
    }

    #[test]
    fn terminal_panel_visible_false_config_hides_panel() {
        let cfg = TurbomuxConfig { terminal_panel_visible: Some(false), ..Default::default() };
        let app = App::new_with_config(tx(), cfg);
        assert!(!app.layout.bottom_panel_visible);
    }

    #[test]
    fn default_config_does_not_change_layout_defaults() {
        let app = App::new_with_config(tx(), TurbomuxConfig::default());
        assert_eq!(app.layout.sidebar_width_percent, 20);
        assert!(app.layout.sidebar_visible);
        assert!(app.layout.bottom_panel_visible);
        assert_eq!(app.layout.bottom_panel_height_percent, 50);
    }

    // -------------------------------------------------------------------------
    // rect_contains
    // -------------------------------------------------------------------------

    fn make_rect(x: u16, y: u16, w: u16, h: u16) -> Rect {
        Rect { x, y, width: w, height: h }
    }

    #[test]
    fn rect_contains_returns_true_for_point_inside() {
        let r = make_rect(10, 10, 20, 10);
        assert!(rect_contains(r, 15, 15));
    }

    #[test]
    fn rect_contains_returns_false_for_point_outside() {
        let r = make_rect(10, 10, 20, 10);
        assert!(!rect_contains(r, 5, 5));
        assert!(!rect_contains(r, 35, 15));
    }

    #[test]
    fn rect_contains_returns_false_for_zero_size_rect() {
        let r = make_rect(10, 10, 0, 0);
        assert!(!rect_contains(r, 10, 10));
    }

    #[test]
    fn rect_contains_boundary_top_left_is_inside() {
        let r = make_rect(5, 5, 10, 10);
        // top-left corner (x, y) is inside
        assert!(rect_contains(r, 5, 5));
    }

    #[test]
    fn rect_contains_boundary_bottom_right_is_outside() {
        let r = make_rect(5, 5, 10, 10);
        // (x + width, y + height) is one past the end — outside
        assert!(!rect_contains(r, 15, 15));
    }

    // -------------------------------------------------------------------------
    // mouse click focus tests
    // -------------------------------------------------------------------------

    fn make_app() -> App {
        let (tx, _rx) = crossbeam_channel::unbounded();
        let mut app = App::new(tx);
        app.terminal_size = (120, 40);
        // Ensure sidebar and bottom panel are visible
        app.layout.sidebar_visible = true;
        app.layout.bottom_panel_visible = true;
        app
    }

    fn mouse_left_down(col: u16, row: u16) -> MouseEvent {
        MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: col,
            row,
            modifiers: KeyModifiers::NONE,
        }
    }

    fn mouse_left_up(col: u16, row: u16) -> MouseEvent {
        MouseEvent {
            kind: MouseEventKind::Up(MouseButton::Left),
            column: col,
            row,
            modifiers: KeyModifiers::NONE,
        }
    }

    #[test]
    fn mouse_click_sidebar_sets_focus() {
        let mut app = make_app();
        // With default 20% sidebar on 120-wide terminal, sidebar is roughly x=0..24
        // Click somewhere clearly inside the sidebar (col=5, row=10)
        let regions = app.layout.compute_regions(Rect::new(0, 0, 120, 40));
        let sidebar = regions.sidebar.expect("sidebar must be visible");
        let col = sidebar.x + 2;
        let row = sidebar.y + 2;
        app.handle_event(AppEvent::Mouse(mouse_left_down(col, row)));
        assert_eq!(app.focus, Focus::Sidebar);
    }

    #[test]
    fn mouse_click_editor_sets_focus() {
        let mut app = make_app();
        let regions = app.layout.compute_regions(Rect::new(0, 0, 120, 40));
        // Click in the middle of the editor area
        let col = regions.editor_area.x + regions.editor_area.width / 2;
        let row = regions.editor_area.y + regions.editor_area.height / 2;
        app.handle_event(AppEvent::Mouse(mouse_left_down(col, row)));
        assert_eq!(app.focus, Focus::Editor);
    }

    #[test]
    fn mouse_click_terminal_sets_focus() {
        let mut app = make_app();
        let regions = app.layout.compute_regions(Rect::new(0, 0, 120, 40));
        let bp = regions.bottom_panel.expect("bottom panel must be visible");
        let col = bp.x + bp.width / 2;
        let row = bp.y + bp.height / 2;
        app.handle_event(AppEvent::Mouse(mouse_left_down(col, row)));
        assert_eq!(app.focus, Focus::Terminal);
    }

    #[test]
    fn drag_state_set_on_border_click() {
        let mut app = make_app();
        // The sidebar right border is at x = sidebar.x + sidebar.width (the border column
        // between sidebar and editor). Click it to start a drag.
        let regions = app.layout.compute_regions(Rect::new(0, 0, 120, 40));
        let sidebar = regions.sidebar.expect("sidebar must be visible");
        let border_col = sidebar.x + sidebar.width;
        let row = sidebar.y + sidebar.height / 2;
        app.handle_event(AppEvent::Mouse(mouse_left_down(border_col, row)));
        assert!(app.drag_state.is_some(), "drag_state should be set after border click");
        let ds = app.drag_state.unwrap();
        assert_eq!(ds.kind, DragKind::SidebarBorder);
    }

    #[test]
    fn drag_state_cleared_on_mouse_up() {
        let mut app = make_app();
        // First set drag state
        let regions = app.layout.compute_regions(Rect::new(0, 0, 120, 40));
        let sidebar = regions.sidebar.expect("sidebar must be visible");
        let border_col = sidebar.x + sidebar.width;
        let row = sidebar.y + sidebar.height / 2;
        app.handle_event(AppEvent::Mouse(mouse_left_down(border_col, row)));
        assert!(app.drag_state.is_some());
        // Release mouse
        app.handle_event(AppEvent::Mouse(mouse_left_up(border_col, row)));
        assert!(app.drag_state.is_none(), "drag_state should be cleared on mouse up");
    }
}
