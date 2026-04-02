/// Phase 13 integration tests — Mouse support.
///
/// These tests drive App through handle_event() with AppEvent::Mouse events and
/// assert on focus changes and drag state.
use std::fs;
use std::path::PathBuf;

use crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Rect;

use turbomux::app::{App, DragKind, Focus};
use turbomux::event::AppEvent;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn make_temp_root(suffix: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("turbomux_phase13_{}", suffix));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("dir_a")).unwrap();
    fs::create_dir_all(root.join("dir_b")).unwrap();
    fs::File::create(root.join("dir_a").join("nested.txt")).unwrap();
    fs::File::create(root.join("file_alpha.txt")).unwrap();
    fs::File::create(root.join("file_beta.txt")).unwrap();
    root
}

fn cleanup(root: &PathBuf) {
    let _ = fs::remove_dir_all(root);
}

fn make_app() -> App {
    let (tx, _rx) = crossbeam_channel::unbounded();
    let mut app = App::new(tx);
    app.terminal_size = (120, 40);
    app.layout.sidebar_visible = true;
    app.layout.bottom_panel_visible = true;
    app
}

fn mouse_event(kind: MouseEventKind, col: u16, row: u16) -> AppEvent {
    AppEvent::Mouse(MouseEvent {
        kind,
        column: col,
        row,
        modifiers: KeyModifiers::NONE,
    })
}

fn left_down(col: u16, row: u16) -> AppEvent {
    mouse_event(MouseEventKind::Down(MouseButton::Left), col, row)
}

fn left_up(col: u16, row: u16) -> AppEvent {
    mouse_event(MouseEventKind::Up(MouseButton::Left), col, row)
}

fn regions(app: &App) -> turbomux::layout::LayoutRegions {
    app.layout.compute_regions(Rect::new(0, 0, app.terminal_size.0, app.terminal_size.1))
}

// ---------------------------------------------------------------------------
// Click-to-focus tests
// ---------------------------------------------------------------------------

#[test]
fn click_sidebar_sets_focus_to_sidebar() {
    let mut app = make_app();
    let r = regions(&app);
    let sidebar = r.sidebar.expect("sidebar visible");
    app.handle_event(left_down(sidebar.x + 2, sidebar.y + 2));
    assert_eq!(app.focus, Focus::Sidebar);
}

#[test]
fn click_editor_sets_focus_to_editor() {
    let mut app = make_app();
    let r = regions(&app);
    let col = r.editor_area.x + r.editor_area.width / 2;
    let row = r.editor_area.y + r.editor_area.height / 2;
    app.handle_event(left_down(col, row));
    assert_eq!(app.focus, Focus::Editor);
}

#[test]
fn click_terminal_panel_sets_focus_to_terminal() {
    let mut app = make_app();
    let r = regions(&app);
    let bp = r.bottom_panel.expect("bottom panel visible");
    let col = bp.x + bp.width / 2;
    let row = bp.y + bp.height / 2;
    app.handle_event(left_down(col, row));
    assert_eq!(app.focus, Focus::Terminal);
}

#[test]
fn click_hidden_sidebar_falls_through_to_editor() {
    let mut app = make_app();
    app.layout.sidebar_visible = false;
    // When sidebar is hidden the editor fills the left side; clicking there
    // should set focus to Editor, not Sidebar.
    let r = regions(&app);
    let col = r.editor_area.x + 2;
    let row = r.editor_area.y + 2;
    app.handle_event(left_down(col, row));
    assert_ne!(app.focus, Focus::Sidebar);
}

// ---------------------------------------------------------------------------
// Drag state tests
// ---------------------------------------------------------------------------

#[test]
fn drag_sidebar_border_sets_drag_state() {
    let mut app = make_app();
    let r = regions(&app);
    let sidebar = r.sidebar.expect("sidebar visible");
    // The border column is the pixel just to the right of the sidebar rect
    let border_col = sidebar.x + sidebar.width;
    let row = sidebar.y + sidebar.height / 2;
    app.handle_event(left_down(border_col, row));
    assert!(app.drag_state.is_some());
    assert_eq!(app.drag_state.unwrap().kind, DragKind::SidebarBorder);
}

#[test]
fn drag_terminal_border_sets_drag_state() {
    let mut app = make_app();
    let r = regions(&app);
    let bp = r.bottom_panel.expect("bottom panel visible");
    // The border row is the top row of the bottom panel
    let row = bp.y;
    let col = bp.x + bp.width / 2;
    app.handle_event(left_down(col, row));
    assert!(app.drag_state.is_some());
    assert_eq!(app.drag_state.unwrap().kind, DragKind::TerminalBorder);
}

#[test]
fn mouse_up_clears_drag_state() {
    let mut app = make_app();
    let r = regions(&app);
    let sidebar = r.sidebar.expect("sidebar visible");
    let border_col = sidebar.x + sidebar.width;
    let row = sidebar.y + sidebar.height / 2;
    // Start drag
    app.handle_event(left_down(border_col, row));
    assert!(app.drag_state.is_some());
    // Release
    app.handle_event(left_up(border_col, row));
    assert!(app.drag_state.is_none());
}

// ---------------------------------------------------------------------------
// Sidebar file-click test
// ---------------------------------------------------------------------------

#[test]
fn click_sidebar_entry_selects_it() {
    let root = make_temp_root("click_select");
    let (tx, _rx) = crossbeam_channel::unbounded();
    let mut app = App::new(tx);
    app.terminal_size = (120, 40);
    app.layout.sidebar_visible = true;
    app.layout.bottom_panel_visible = true;
    app.file_explorer = turbomux::file_explorer::FileExplorer::new(root.clone());

    let r = regions(&app);
    let sidebar = r.sidebar.expect("sidebar visible");
    // First entry is on the first inner row (y + 1 for the border)
    let row = sidebar.y + 1;
    let col = sidebar.x + 2;
    app.handle_event(left_down(col, row));
    assert_eq!(app.focus, Focus::Sidebar);
    // selected should be 0 (first entry)
    assert_eq!(app.file_explorer.selected, 0);

    cleanup(&root);
}

// ---------------------------------------------------------------------------
// Scroll-wheel tests
// ---------------------------------------------------------------------------

#[test]
fn scroll_up_in_sidebar_decrements_scroll_offset() {
    let root = make_temp_root("mouse_scroll_up");
    let (tx, _rx) = crossbeam_channel::unbounded();
    let mut app = App::new(tx);
    app.terminal_size = (120, 40);
    app.layout.sidebar_visible = true;
    app.layout.bottom_panel_visible = false;
    app.file_explorer = turbomux::file_explorer::FileExplorer::new(root.clone());
    app.file_explorer.scroll_offset = 2;

    let r = regions(&app);
    let sidebar = r.sidebar.expect("sidebar visible");
    let col = sidebar.x + 2;
    let row = sidebar.y + 2;
    app.handle_event(mouse_event(MouseEventKind::ScrollUp, col, row));
    assert_eq!(app.file_explorer.scroll_offset, 1);

    cleanup(&root);
}

#[test]
fn scroll_down_in_sidebar_increments_scroll_offset() {
    let root = make_temp_root("mouse_scroll_down");
    let (tx, _rx) = crossbeam_channel::unbounded();
    let mut app = App::new(tx);
    app.terminal_size = (120, 40);
    app.layout.sidebar_visible = true;
    app.layout.bottom_panel_visible = false;
    app.file_explorer = turbomux::file_explorer::FileExplorer::new(root.clone());
    app.file_explorer.scroll_offset = 0;

    let r = regions(&app);
    let sidebar = r.sidebar.expect("sidebar visible");
    let col = sidebar.x + 2;
    let row = sidebar.y + 2;
    app.handle_event(mouse_event(MouseEventKind::ScrollDown, col, row));
    assert_eq!(app.file_explorer.scroll_offset, 1);

    cleanup(&root);
}
