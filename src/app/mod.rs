use crossterm::event::KeyCode;
use ratatui::layout::Rect;
use crossbeam_channel::Sender;
use ratatui::style::Color;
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
use crate::pty::PtyManager;
use crate::terminal_panel::TerminalPanel;

mod mouse;
mod scroll;
mod select;
mod sidebar;
mod render;
mod commands;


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
    #[allow(dead_code)]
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
        let regions = self.layout.compute_regions(Rect::new(0, 0, self.terminal_size.0, self.terminal_size.1));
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

    pub(super) fn sync_tab_bar(&mut self) {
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
                let regions = self.layout.compute_regions(Rect::new(0, 0, *w, *h));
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
                let set_activity = |activity: crate::claude::ClaudeActivity| {
                    crate::claude::ClaudeActivityEntry { activity, last_updated: now }
                };
                match event_type.as_str() {
                    "SessionStart" => {
                        self.claude_activity.insert(*pane_id, set_activity(crate::claude::ClaudeActivity::Init));
                    }
                    "UserPromptSubmit" => {
                        self.claude_activity.insert(*pane_id, set_activity(crate::claude::ClaudeActivity::Thinking));
                    }
                    "PreToolUse" => {
                        let tool_name = payload.get("tool_name")
                            .and_then(|v| v.as_str())
                            .unwrap_or("unknown")
                            .to_string();
                        self.claude_activity.insert(*pane_id, set_activity(crate::claude::ClaudeActivity::Tool(tool_name)));
                    }
                    "PostToolUse" | "PostToolUseFailure" => {
                        self.claude_activity.insert(*pane_id, set_activity(crate::claude::ClaudeActivity::Thinking));
                    }
                    "PermissionRequest" => {
                        self.claude_activity.insert(*pane_id, set_activity(crate::claude::ClaudeActivity::Waiting));
                    }
                    "Stop" => {
                        self.claude_activity.insert(*pane_id, set_activity(crate::claude::ClaudeActivity::Done));
                    }
                    "SubagentStop" => {
                        self.claude_activity.insert(*pane_id, set_activity(crate::claude::ClaudeActivity::AgentDone));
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

    pub(super) fn open_palette(&mut self) {
        self.command_palette.open();
        self.keybinding_manager.enter_mode(InputMode::CommandPalette);
    }

    pub(super) fn close_palette(&mut self) {
        self.command_palette.close();
        self.keybinding_manager.exit_to_previous();
    }

    pub(super) fn open_file_finder(&mut self) {
        let root = std::env::current_dir().unwrap_or_default();
        self.file_finder.open(&root);
        self.keybinding_manager.enter_mode(InputMode::FileFinder);
    }

    pub(super) fn close_file_finder(&mut self) {
        self.file_finder.close();
        self.keybinding_manager.exit_to_previous();
    }

    pub(super) fn focus_targets(&self) -> Vec<Focus> {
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

    pub(super) fn apply_focus(&mut self, new_focus: Focus) {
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
    pub(super) fn recover_focus(&mut self) {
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

    pub(super) fn cycle_focus(&mut self) {
        let targets = self.focus_targets();
        let next = if let Some(idx) = targets.iter().position(|f| *f == self.focus) {
            targets[(idx + 1) % targets.len()]
        } else {
            targets[0]
        };
        self.apply_focus(next);
    }

    pub(super) fn cycle_focus_reverse(&mut self) {
        let targets = self.focus_targets();
        let prev = if let Some(idx) = targets.iter().position(|f| *f == self.focus) {
            targets[(idx + targets.len() - 1) % targets.len()]
        } else {
            targets[targets.len() - 1]
        };
        self.apply_focus(prev);
    }

    /// Run a closure against the currently active terminal pane mutably.
    /// Returns `Some(R)` if there was an active pane, `None` otherwise.
    pub(super) fn with_active_terminal_mut<F, R>(&mut self, f: F) -> Option<R>
    where
        F: FnOnce(&mut crate::pty::pane::PtyPane) -> R,
    {
        let pane_id = self.terminal_panel.active_pane_id()?;
        let pane = self.pty_manager.get_pane_mut(pane_id)?;
        Some(f(pane))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::mouse::rect_contains;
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

    // -------------------------------------------------------------------------
    // apply_focus
    // -------------------------------------------------------------------------

    #[test]
    fn apply_focus_sidebar_sets_normal_mode() {
        // Focusing the sidebar always uses Normal mode regardless of pane state.
        let mut app = make_app();
        app.apply_focus(Focus::Sidebar);
        assert_eq!(app.focus, Focus::Sidebar);
        assert_eq!(app.keybinding_manager.mode, crate::keybindings::InputMode::Normal);
    }

    #[test]
    fn apply_focus_editor_without_pane_sets_normal_mode() {
        // When no editor pane is open, focusing Editor drops into Normal mode.
        let mut app = make_app();
        // No panes have been spawned, so active_pane_id() is None.
        app.apply_focus(Focus::Editor);
        assert_eq!(app.focus, Focus::Editor);
        assert_eq!(app.keybinding_manager.mode, crate::keybindings::InputMode::Normal);
    }

    #[test]
    fn apply_focus_terminal_without_pane_sets_normal_mode() {
        // When no terminal pane exists, focusing Terminal drops into Normal mode.
        let mut app = make_app();
        // terminal_panel starts empty.
        app.apply_focus(Focus::Terminal);
        assert_eq!(app.focus, Focus::Terminal);
        assert_eq!(app.keybinding_manager.mode, crate::keybindings::InputMode::Normal);
    }

    // -------------------------------------------------------------------------
    // with_active_terminal_mut
    // -------------------------------------------------------------------------

    #[test]
    fn with_active_terminal_mut_returns_none_when_no_terminal() {
        // With an empty terminal panel the helper must return None.
        let mut app = make_app();
        let result = app.with_active_terminal_mut(|_pane| 42);
        assert_eq!(result, None);
    }
}
