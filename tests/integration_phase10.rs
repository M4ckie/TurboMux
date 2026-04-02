/// Phase 10 integration tests — BUG-001 fix: PTY lifecycle and focus recovery.
///
/// These tests exercise the `recover_focus` logic that was added to prevent the
/// app from freezing when the last editor tab is closed (e.g. `:q` in neovim).
///
/// Tests avoid spawning real PTYs by injecting fake tab entries directly into
/// `editor_manager.tabs` and `terminal_panel.terminals`.  Because `close_pane`
/// and `close_terminal` no-op gracefully on unknown pane IDs this is safe.
use std::path::PathBuf;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use turbomux::app::{App, Focus};
use turbomux::editor::{EditorManager, EditorTab};
use turbomux::event::AppEvent;
use turbomux::keybindings::{command::Command, InputMode};
use turbomux::terminal_panel::{TerminalPanel, TerminalTab};

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn make_app() -> App {
    let (tx, _rx) = crossbeam_channel::unbounded();
    App::new(tx)
}

/// Inject a fake editor tab directly, bypassing PTY spawning.
fn push_editor_tab(app: &mut App, pane_id: u32, filename: &str) {
    app.editor_manager.tabs.push(EditorTab {
        file_path: PathBuf::from(format!("/tmp/{}", filename)),
        pane_id,
        title: filename.to_string(),
    });
    let idx = app.editor_manager.tabs.len() - 1;
    app.editor_manager.active_tab = Some(idx);
}

/// Inject a fake terminal tab directly, bypassing PTY spawning.
fn push_terminal_tab(panel: &mut TerminalPanel, pane_id: u32, title: &str) {
    panel.terminals.push(TerminalTab {
        title: title.to_string(),
        pane_id,
        kind: turbomux::terminal_panel::TerminalTabKind::Shell,
        cwd: PathBuf::from("/tmp"),
    });
    panel.active_terminal = panel.terminals.len() - 1;
}

/// Send a PtyExit event for the given pane_id through handle_event.
fn send_pty_exit(app: &mut App, pane_id: u32) {
    app.handle_event(AppEvent::PtyExit { pane_id });
}

/// Execute CloseTab command directly, bypassing keybinding routing.
/// In the real app, this is triggered via Ctrl+Space w (prefix key).
fn execute_close_tab(app: &mut App) {
    app.execute_command(turbomux::keybindings::command::Command::CloseTab);
}

// ---------------------------------------------------------------------------
// 10.1  PtyExit for last editor tab — mode transitions to Normal (BUG-001 core)
// ---------------------------------------------------------------------------

#[test]
fn pty_exit_last_editor_tab_mode_becomes_normal() {
    // Closing the only open editor tab via PtyExit must leave the keybinding
    // manager in Normal mode, not stuck in PtyPassthrough.
    let mut app = make_app();
    push_editor_tab(&mut app, 1, "main.rs");
    app.focus = Focus::Editor;
    app.keybinding_manager.enter_mode(InputMode::PtyPassthrough);

    send_pty_exit(&mut app, 1);

    assert_eq!(
        app.keybinding_manager.mode,
        InputMode::Normal,
        "mode must be Normal after closing the last editor tab"
    );
}

#[test]
fn pty_exit_last_editor_tab_focus_stays_editor_when_no_alternatives() {
    // When no terminal panel and no sidebar are visible, focus stays on Editor
    // but mode is Normal (not PtyPassthrough).
    let mut app = make_app();
    // Ensure sidebar and terminal panel are not visible
    app.layout.sidebar_visible = false;
    app.layout.bottom_panel_visible = false;
    push_editor_tab(&mut app, 1, "main.rs");
    app.focus = Focus::Editor;
    app.keybinding_manager.enter_mode(InputMode::PtyPassthrough);

    send_pty_exit(&mut app, 1);

    assert_eq!(app.focus, Focus::Editor);
    assert_eq!(app.keybinding_manager.mode, InputMode::Normal);
}

#[test]
fn pty_exit_last_editor_tab_with_terminal_visible_redirects_to_terminal() {
    // When the terminal panel is visible and has a live pane, closing the last
    // editor tab must redirect focus to the terminal panel in PtyPassthrough mode.
    let mut app = make_app();
    app.layout.bottom_panel_visible = true;
    push_editor_tab(&mut app, 1, "main.rs");
    push_terminal_tab(&mut app.terminal_panel, 2, "Terminal 1");
    app.focus = Focus::Editor;
    app.keybinding_manager.enter_mode(InputMode::PtyPassthrough);

    send_pty_exit(&mut app, 1);

    assert_eq!(app.focus, Focus::Terminal, "focus must redirect to Terminal");
    assert_eq!(
        app.keybinding_manager.mode,
        InputMode::PtyPassthrough,
        "mode must be PtyPassthrough when redirecting to a live terminal"
    );
}

#[test]
fn pty_exit_last_editor_tab_with_sidebar_visible_redirects_to_sidebar() {
    // When sidebar is visible but no terminal pane exists, closing the last
    // editor tab must redirect focus to the sidebar in Normal mode.
    let mut app = make_app();
    app.layout.sidebar_visible = true;
    app.layout.bottom_panel_visible = false;
    push_editor_tab(&mut app, 1, "main.rs");
    app.focus = Focus::Editor;
    app.keybinding_manager.enter_mode(InputMode::PtyPassthrough);

    send_pty_exit(&mut app, 1);

    assert_eq!(app.focus, Focus::Sidebar, "focus must redirect to Sidebar");
    assert_eq!(app.keybinding_manager.mode, InputMode::Normal);
}

#[test]
fn pty_exit_non_last_editor_tab_stays_in_passthrough() {
    // When a PtyExit arrives for an editor pane but another tab is still open,
    // the mode must remain PtyPassthrough (editor is still active).
    let mut app = make_app();
    push_editor_tab(&mut app, 1, "a.rs");
    push_editor_tab(&mut app, 2, "b.rs");
    app.focus = Focus::Editor;
    app.keybinding_manager.enter_mode(InputMode::PtyPassthrough);

    // Close the first tab; second tab (pane 2) remains
    send_pty_exit(&mut app, 1);

    assert_eq!(app.keybinding_manager.mode, InputMode::PtyPassthrough);
    assert_eq!(app.focus, Focus::Editor);
}

// ---------------------------------------------------------------------------
// 10.2  PtyExit for last terminal pane — focus redirects to editor or sidebar
// ---------------------------------------------------------------------------

#[test]
fn pty_exit_last_terminal_with_editor_open_redirects_to_editor() {
    // Closing the last terminal pane while an editor tab is open must redirect
    // focus to the editor in PtyPassthrough mode.
    let mut app = make_app();
    push_editor_tab(&mut app, 1, "main.rs");
    push_terminal_tab(&mut app.terminal_panel, 2, "Terminal 1");
    app.layout.bottom_panel_visible = true;
    app.focus = Focus::Terminal;
    app.keybinding_manager.enter_mode(InputMode::PtyPassthrough);

    send_pty_exit(&mut app, 2);

    assert_eq!(app.focus, Focus::Editor, "focus must redirect to Editor");
    assert_eq!(app.keybinding_manager.mode, InputMode::PtyPassthrough);
}

#[test]
fn pty_exit_last_terminal_no_editor_sidebar_visible_redirects_to_sidebar() {
    // Closing the last terminal pane with no editor tabs and a visible sidebar
    // must redirect focus to the sidebar.
    let mut app = make_app();
    // No editor tabs
    push_terminal_tab(&mut app.terminal_panel, 2, "Terminal 1");
    app.layout.bottom_panel_visible = true;
    app.layout.sidebar_visible = true;
    app.focus = Focus::Terminal;
    app.keybinding_manager.enter_mode(InputMode::PtyPassthrough);

    send_pty_exit(&mut app, 2);

    assert_eq!(app.focus, Focus::Sidebar);
    assert_eq!(app.keybinding_manager.mode, InputMode::Normal);
}

#[test]
fn pty_exit_last_terminal_no_editor_no_sidebar_falls_back_to_editor_normal() {
    // Closing the last terminal pane with no editor tabs and no sidebar visible
    // must at minimum leave Normal mode (not freeze in PtyPassthrough).
    let mut app = make_app();
    // No editor tabs, no sidebar
    push_terminal_tab(&mut app.terminal_panel, 2, "Terminal 1");
    app.layout.bottom_panel_visible = true;
    app.layout.sidebar_visible = false;
    app.focus = Focus::Terminal;
    app.keybinding_manager.enter_mode(InputMode::PtyPassthrough);

    send_pty_exit(&mut app, 2);

    // Focus must be Editor (fallback), mode must not be PtyPassthrough
    assert_eq!(app.focus, Focus::Editor);
    assert_eq!(app.keybinding_manager.mode, InputMode::Normal);
}

// ---------------------------------------------------------------------------
// 10.3  CloseTab command — same recovery logic applies
// ---------------------------------------------------------------------------

#[test]
fn close_tab_command_last_editor_tab_mode_becomes_normal() {
    // Triggering CloseTab via the Ctrl+Shift+W shortcut on the last editor tab
    // must leave mode as Normal, not PtyPassthrough.
    let mut app = make_app();
    push_editor_tab(&mut app, 1, "main.rs");
    app.focus = Focus::Editor;
    app.keybinding_manager.enter_mode(InputMode::PtyPassthrough);

    execute_close_tab(&mut app);

    assert_eq!(
        app.keybinding_manager.mode,
        InputMode::Normal,
        "CloseTab on last editor tab must end in Normal mode"
    );
}

#[test]
fn close_tab_command_last_terminal_with_editor_open_redirects_to_editor() {
    // CloseTab from terminal focus when editor has panes must redirect to editor.
    let mut app = make_app();
    push_editor_tab(&mut app, 1, "main.rs");
    push_terminal_tab(&mut app.terminal_panel, 2, "Terminal 1");
    app.layout.bottom_panel_visible = true;
    app.focus = Focus::Terminal;
    app.keybinding_manager.enter_mode(InputMode::PtyPassthrough);

    execute_close_tab(&mut app);

    assert_eq!(app.focus, Focus::Editor);
    assert_eq!(app.keybinding_manager.mode, InputMode::PtyPassthrough);
}

// ---------------------------------------------------------------------------
// 10.4  PassToFocused defensive guard — no silent key drop on stale mode
// ---------------------------------------------------------------------------

#[test]
fn pass_to_focused_with_no_editor_pane_recovers_to_normal() {
    // If the keybinding manager is in PtyPassthrough and focus is Editor but
    // no editor pane is alive, pressing any key must trigger recover_focus
    // instead of silently consuming the key.
    let mut app = make_app();
    // No editor tabs at all
    app.focus = Focus::Editor;
    // Forcibly put the manager in PtyPassthrough (simulating stale state)
    app.keybinding_manager.enter_mode(InputMode::PtyPassthrough);

    // Press a regular key; in the broken state this would be silently dropped
    let key = AppEvent::Key(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE));
    app.handle_event(key);

    assert_eq!(
        app.keybinding_manager.mode,
        InputMode::Normal,
        "stale PtyPassthrough with no editor pane must recover to Normal"
    );
}

#[test]
fn pass_to_focused_with_no_terminal_pane_recovers_to_normal() {
    // Same guard but for the Terminal focus path.
    let mut app = make_app();
    // No terminal tabs at all
    app.layout.bottom_panel_visible = true;
    app.focus = Focus::Terminal;
    app.keybinding_manager.enter_mode(InputMode::PtyPassthrough);

    let key = AppEvent::Key(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE));
    app.handle_event(key);

    // Must not be PtyPassthrough anymore
    assert_ne!(
        app.keybinding_manager.mode,
        InputMode::PtyPassthrough,
        "stale PtyPassthrough with no terminal pane must not remain in PtyPassthrough"
    );
}

#[test]
fn pass_to_focused_with_no_terminal_pane_and_editor_open_redirects_to_editor() {
    // When the terminal has no pane but the editor does, the defensive guard
    // in PassToFocused must redirect focus to the editor.
    let mut app = make_app();
    push_editor_tab(&mut app, 1, "main.rs");
    app.layout.bottom_panel_visible = true;
    app.focus = Focus::Terminal;
    // No terminal tabs
    app.keybinding_manager.enter_mode(InputMode::PtyPassthrough);

    let key = AppEvent::Key(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE));
    app.handle_event(key);

    assert_eq!(app.focus, Focus::Editor);
    assert_eq!(app.keybinding_manager.mode, InputMode::PtyPassthrough);
}
