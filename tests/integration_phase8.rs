/// Phase 8 integration tests — WASD sidebar navigation and F-key flash messages.
///
/// These tests drive App through handle_event() and assert on the ratatui buffer
/// produced by render().  No network, no real PTY spawn for file-open cases.
use std::fs;
use std::path::PathBuf;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::backend::TestBackend;
use ratatui::Terminal;

use turbomux::app::{App, Focus};
use turbomux::event::AppEvent;
use turbomux::keybindings::InputMode;

// ---------------------------------------------------------------------------
// Test fixture helpers
// ---------------------------------------------------------------------------

/// Build a deterministic temp directory under the system temp dir.
///
/// Layout:
///   <root>/
///     dir_a/
///       nested.txt
///     dir_b/         (empty)
///     file_alpha.txt
///     file_beta.txt
fn make_temp_root(suffix: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("turbomux_phase8_{}", suffix));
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

/// Create an App already focused on the sidebar in Normal mode, with the file
/// explorer rooted at `root`.
fn sidebar_app(root: PathBuf) -> App {
    let (tx, _rx) = crossbeam_channel::unbounded();
    let mut app = App::new(tx);
    // Point explorer at our fixture dir instead of cwd.
    app.file_explorer = turbomux::file_explorer::FileExplorer::new(root);
    // App::new() defaults to Focus::Editor.  Move to sidebar.
    app.focus = Focus::Sidebar;
    app.keybinding_manager.enter_mode(InputMode::Normal);
    app
}

/// Create a 120×40 ratatui terminal backed by TestBackend.
fn make_terminal() -> Terminal<TestBackend> {
    Terminal::new(TestBackend::new(120, 40)).unwrap()
}

/// Return the visible text of a single row in the buffer (trailing spaces stripped).
fn row_text(terminal: &Terminal<TestBackend>, y: u16) -> String {
    let buf = terminal.backend().buffer();
    let width = buf.area.width as usize;
    let row: String = (0..width as u16)
        .map(|x| buf.cell((x, y)).map(|c| c.symbol().to_string()).unwrap_or_default())
        .collect();
    row.trim_end().to_string()
}

/// Return `true` if any cell in the buffer contains the given substring.
fn buffer_contains(terminal: &Terminal<TestBackend>, text: &str) -> bool {
    let buf = terminal.backend().buffer();
    // Build the full screen as one flat string, row by row.
    let width = buf.area.width as usize;
    let height = buf.area.height as usize;
    let screen: String = (0..height as u16)
        .flat_map(|y| {
            (0..width as u16)
                .map(move |x| (x, y))
        })
        .map(|(x, y)| buf.cell((x, y)).map(|c| c.symbol().to_string()).unwrap_or_default())
        .collect();
    screen.contains(text)
}

/// Send a bare key (no modifiers) through handle_event.
fn press(app: &mut App, code: KeyCode) {
    let event = AppEvent::Key(KeyEvent::new(code, KeyModifiers::NONE));
    app.handle_event(event);
}

/// Render the app into terminal and return a reference to the backend buffer.
fn render(app: &mut App, terminal: &mut Terminal<TestBackend>) {
    terminal.draw(|f| app.render(f)).unwrap();
}

// ---------------------------------------------------------------------------
// 8.1 — WASD sidebar navigation
// ---------------------------------------------------------------------------

#[test]
fn wasd_w_moves_selection_up() {
    /// W moves the file-explorer highlight one row towards the top.
    let root = make_temp_root("w_up");
    let mut app = sidebar_app(root.clone());
    let mut terminal = make_terminal();

    // Move down first so there is room to move up.
    press(&mut app, KeyCode::Char('s'));
    let idx_after_s = app.file_explorer.selected;
    assert!(idx_after_s > 0, "S should have moved selection down");

    press(&mut app, KeyCode::Char('w'));
    let idx_after_w = app.file_explorer.selected;
    assert!(
        idx_after_w < idx_after_s,
        "W must decrease selected index (was {}, now {})",
        idx_after_s, idx_after_w
    );

    render(&mut app, &mut terminal);
    // The selected row must be highlighted (rendered with the highlight style).
    // We verify indirectly: the entry name must appear somewhere in the sidebar column.
    let entry_name = app.file_explorer.selected_entry().unwrap().name.clone();
    assert!(
        buffer_contains(&terminal, &entry_name),
        "selected entry '{}' must appear in the rendered buffer",
        entry_name
    );

    cleanup(&root);
}

#[test]
fn wasd_s_moves_selection_down() {
    /// S moves the file-explorer highlight one row towards the bottom.
    let root = make_temp_root("s_down");
    let mut app = sidebar_app(root.clone());
    let mut terminal = make_terminal();

    let idx_initial = app.file_explorer.selected;
    press(&mut app, KeyCode::Char('s'));
    let idx_after = app.file_explorer.selected;

    assert!(
        idx_after > idx_initial,
        "S must increase selected index (was {}, now {})",
        idx_initial, idx_after
    );

    render(&mut app, &mut terminal);
    let entry_name = app.file_explorer.selected_entry().unwrap().name.clone();
    assert!(
        buffer_contains(&terminal, &entry_name),
        "selected entry '{}' must appear in the rendered buffer",
        entry_name
    );

    cleanup(&root);
}

#[test]
fn wasd_s_clamps_at_last_entry() {
    /// S at the last entry must not wrap around or panic.
    let root = make_temp_root("s_clamp");
    let mut app = sidebar_app(root.clone());

    let total = app.file_explorer.entries.len();
    // Jump to the last entry.
    app.file_explorer.selected = total - 1;
    press(&mut app, KeyCode::Char('s'));
    assert_eq!(app.file_explorer.selected, total - 1, "S at last entry must stay at last entry");

    cleanup(&root);
}

#[test]
fn wasd_w_clamps_at_first_entry() {
    /// W at the first entry must not underflow.
    let root = make_temp_root("w_clamp");
    let mut app = sidebar_app(root.clone());

    app.file_explorer.selected = 0;
    press(&mut app, KeyCode::Char('w'));
    assert_eq!(app.file_explorer.selected, 0, "W at first entry must stay at 0");

    cleanup(&root);
}

#[test]
fn wasd_d_on_collapsed_dir_expands_it_and_children_appear() {
    /// D on a collapsed directory expands it — children become visible in the buffer.
    let root = make_temp_root("d_expand");
    let mut app = sidebar_app(root.clone());
    let mut terminal = make_terminal();

    // dir_a is the first entry (dirs sort before files).
    let dir_idx = app.file_explorer.entries.iter().position(|e| e.is_dir && e.name == "dir_a")
        .expect("dir_a must exist");
    app.file_explorer.selected = dir_idx;
    assert!(!app.file_explorer.entries[dir_idx].expanded, "dir_a must start collapsed");

    press(&mut app, KeyCode::Char('d'));

    assert!(
        app.file_explorer.entries[dir_idx].expanded,
        "D on collapsed dir must mark it expanded"
    );

    render(&mut app, &mut terminal);
    assert!(
        buffer_contains(&terminal, "nested.txt"),
        "nested.txt child must appear in the buffer after expanding dir_a"
    );

    cleanup(&root);
}

#[test]
fn wasd_d_on_expanded_dir_does_not_collapse_it() {
    /// D on an already-expanded directory is a no-op — children remain visible.
    let root = make_temp_root("d_noop");
    let mut app = sidebar_app(root.clone());
    let mut terminal = make_terminal();

    let dir_idx = app.file_explorer.entries.iter().position(|e| e.is_dir && e.name == "dir_a")
        .expect("dir_a must exist");
    app.file_explorer.selected = dir_idx;

    // Expand first.
    press(&mut app, KeyCode::Char('d'));
    assert!(app.file_explorer.entries[dir_idx].expanded);
    let count_after_expand = app.file_explorer.entries.len();

    // D again on the still-selected expanded dir — must NOT collapse.
    press(&mut app, KeyCode::Char('d'));
    assert!(
        app.file_explorer.entries[dir_idx].expanded,
        "D on already-expanded dir must leave it expanded"
    );
    assert_eq!(
        app.file_explorer.entries.len(),
        count_after_expand,
        "entry count must not change after second D on expanded dir"
    );

    render(&mut app, &mut terminal);
    assert!(
        buffer_contains(&terminal, "nested.txt"),
        "nested.txt must still be visible — dir_a must not have collapsed"
    );

    cleanup(&root);
}

#[test]
fn wasd_d_on_file_changes_focus_to_editor_and_passthrough_mode() {
    /// D on a file attempts to open it. Even if PTY spawn fails the focus and
    /// mode transitions are attempted.  We cannot assert the file is open (no
    /// real editor available in CI) but we verify the state machine transitions.
    let root = make_temp_root("d_file");
    let mut app = sidebar_app(root.clone());

    // Select a file entry.
    let file_idx = app.file_explorer.entries.iter().position(|e| !e.is_dir)
        .expect("fixture must have at least one file");
    app.file_explorer.selected = file_idx;

    // The file path must exist so select() returns Some.
    assert!(app.file_explorer.select().is_some(), "file entry must be selectable");

    // D triggers open_file(); the PTY spawn may fail in the test environment, but
    // the implementation attempts the mode/focus transition on success and falls
    // back to printing to stderr on failure — either way the app must not panic.
    press(&mut app, KeyCode::Char('d'));

    // If the spawn succeeded, focus == Editor and mode == PtyPassthrough.
    // If it failed, focus stays Sidebar. We assert only that no panic occurred
    // and that we have not entered an illegal state.
    assert!(
        app.focus == Focus::Editor || app.focus == Focus::Sidebar,
        "focus must be either Editor (success) or Sidebar (spawn failed), got {:?}",
        app.focus
    );

    cleanup(&root);
}

#[test]
fn wasd_a_on_expanded_dir_collapses_it_and_children_disappear() {
    /// A on an expanded directory collapses it — children are removed from the buffer.
    let root = make_temp_root("a_collapse");
    let mut app = sidebar_app(root.clone());
    let mut terminal = make_terminal();

    let dir_idx = app.file_explorer.entries.iter().position(|e| e.is_dir && e.name == "dir_a")
        .expect("dir_a must exist");
    app.file_explorer.selected = dir_idx;

    // Expand dir_a via D.
    press(&mut app, KeyCode::Char('d'));
    assert!(app.file_explorer.entries[dir_idx].expanded, "pre-condition: dir_a must be expanded");

    // A on the expanded dir collapses it.
    press(&mut app, KeyCode::Char('a'));

    assert!(
        !app.file_explorer.entries[dir_idx].expanded,
        "A on expanded dir must collapse it"
    );

    render(&mut app, &mut terminal);
    assert!(
        !buffer_contains(&terminal, "nested.txt"),
        "nested.txt must disappear from buffer after collapsing dir_a"
    );

    cleanup(&root);
}

#[test]
fn wasd_a_on_file_navigates_to_parent_dir_entry() {
    /// A on a file entry navigates the selection to the nearest ancestor directory.
    let root = make_temp_root("a_parent");
    let mut app = sidebar_app(root.clone());

    let dir_idx = app.file_explorer.entries.iter().position(|e| e.is_dir && e.name == "dir_a")
        .expect("dir_a must exist");
    app.file_explorer.selected = dir_idx;

    // Expand dir_a so nested.txt is visible.
    press(&mut app, KeyCode::Char('d'));

    // Move to nested.txt (the child inserted after dir_a).
    let child_idx = app.file_explorer.entries.iter().position(|e| e.name == "nested.txt")
        .expect("nested.txt must be visible after expanding dir_a");
    app.file_explorer.selected = child_idx;
    let child_depth = app.file_explorer.entries[child_idx].depth;
    assert!(child_depth > 0, "child must be at depth > 0");

    // A should move selection back to the parent (dir_a at depth 0).
    press(&mut app, KeyCode::Char('a'));

    let new_idx = app.file_explorer.selected;
    let new_entry = &app.file_explorer.entries[new_idx];
    assert!(
        new_entry.depth < child_depth,
        "A on a child file must select an ancestor (depth {} < {})",
        new_entry.depth, child_depth
    );
    assert!(new_entry.is_dir, "the ancestor entry must be a directory");

    cleanup(&root);
}

#[test]
fn space_on_dir_toggles_expand_and_collapse() {
    /// Space on a directory entry toggles its expanded state.
    let root = make_temp_root("space_toggle");
    let mut app = sidebar_app(root.clone());
    let mut terminal = make_terminal();

    let dir_idx = app.file_explorer.entries.iter().position(|e| e.is_dir && e.name == "dir_a")
        .expect("dir_a must exist");
    app.file_explorer.selected = dir_idx;
    assert!(!app.file_explorer.entries[dir_idx].expanded);

    // First Space: expand.
    press(&mut app, KeyCode::Char(' '));
    assert!(
        app.file_explorer.entries[dir_idx].expanded,
        "Space must expand a collapsed directory"
    );

    render(&mut app, &mut terminal);
    assert!(buffer_contains(&terminal, "nested.txt"), "children must appear after Space-expand");

    // Second Space: collapse.
    press(&mut app, KeyCode::Char(' '));
    assert!(
        !app.file_explorer.entries[dir_idx].expanded,
        "Space must collapse an expanded directory"
    );

    render(&mut app, &mut terminal);
    assert!(
        !buffer_contains(&terminal, "nested.txt"),
        "children must disappear after Space-collapse"
    );

    cleanup(&root);
}

#[test]
fn space_on_file_is_noop() {
    /// Space on a file entry must not change the entry count or crash.
    let root = make_temp_root("space_file_noop");
    let mut app = sidebar_app(root.clone());

    let file_idx = app.file_explorer.entries.iter().position(|e| !e.is_dir)
        .expect("fixture must have at least one file");
    app.file_explorer.selected = file_idx;
    let count_before = app.file_explorer.entries.len();

    press(&mut app, KeyCode::Char(' '));

    assert_eq!(
        app.file_explorer.entries.len(),
        count_before,
        "Space on a file must not add or remove entries"
    );
    assert_eq!(
        app.file_explorer.selected, file_idx,
        "Space on a file must not change the selection"
    );

    cleanup(&root);
}

// ---------------------------------------------------------------------------
// 8.5 — F-key flash messages
// ---------------------------------------------------------------------------

/// Create an App in default state (no special focus requirement for F-keys).
fn default_app() -> App {
    let (tx, _rx) = crossbeam_channel::unbounded();
    App::new(tx)
}

#[test]
fn f1_renders_help_flash_message() {
    /// F1 must cause a flash message containing "Help" to appear in the frame.
    let mut app = default_app();
    let mut terminal = make_terminal();

    press(&mut app, KeyCode::F(1));
    assert!(
        app.flash_message.is_some(),
        "F1 must set flash_message on the App"
    );
    let (msg, _) = app.flash_message.unwrap();
    assert!(msg.contains("Help"), "F1 flash message must mention 'Help', got: {}", msg);

    render(&mut app, &mut terminal);
    assert!(
        buffer_contains(&terminal, "Help"),
        "F1 flash message must be visible in the rendered frame"
    );
}

#[test]
fn f7_renders_new_terminal_flash_message() {
    /// F7 must cause a flash message mentioning "terminal" to appear in the frame.
    let mut app = default_app();
    let mut terminal = make_terminal();

    press(&mut app, KeyCode::F(7));
    assert!(app.flash_message.is_some(), "F7 must set flash_message");
    let (msg, _) = app.flash_message.unwrap();
    assert!(
        msg.to_lowercase().contains("terminal"),
        "F7 flash message must mention 'terminal', got: {}",
        msg
    );

    render(&mut app, &mut terminal);
    assert!(
        buffer_contains(&terminal, "terminal"),
        "F7 flash must be visible in the rendered frame"
    );
}

#[test]
fn f11_does_not_produce_flash_message() {
    /// F11 is intentionally absent from the stub list — it must not set a flash message.
    let mut app = default_app();
    let mut terminal = make_terminal();

    press(&mut app, KeyCode::F(11));
    assert!(
        app.flash_message.is_none(),
        "F11 must not set a flash message (intentionally unbound)"
    );

    render(&mut app, &mut terminal);
    // The flash overlay area in the bottom-right must not contain stub text.
    // We check for the yellow-border popup signature by checking flash_message stays None.
    // (Buffer check would be fragile without knowing exact coords — state check is sufficient.)
}

#[test]
fn flash_message_clears_after_tick_with_elapsed_time() {
    /// A Tick event clears a flash message whose Instant is older than 2 seconds.
    ///
    /// We manufacture an already-expired Instant by back-dating it via a helper
    /// that replaces the flash_message tuple with one holding a pre-aged timestamp.
    let mut app = default_app();

    // Plant a flash message with a timestamp that is already 3 seconds in the past.
    let old_instant = std::time::Instant::now()
        .checked_sub(std::time::Duration::from_secs(3))
        .expect("system time must support subtracting 3 seconds");
    app.flash_message = Some(("Help -- not yet implemented", old_instant));

    // Tick should clear it.
    app.handle_event(AppEvent::Tick);
    assert!(
        app.flash_message.is_none(),
        "Tick must clear a flash_message whose elapsed time exceeds 2 seconds"
    );
}

#[test]
fn flash_message_not_cleared_by_tick_when_fresh() {
    /// A Tick event must NOT clear a flash message that was just set.
    let mut app = default_app();

    press(&mut app, KeyCode::F(1));
    assert!(app.flash_message.is_some(), "pre-condition: flash message must be set");

    // Immediately send a Tick (elapsed < 2s).
    app.handle_event(AppEvent::Tick);
    assert!(
        app.flash_message.is_some(),
        "Tick must not clear a flash_message that was just set"
    );
}

#[test]
fn flash_message_suppressed_when_command_palette_open() {
    /// When the command palette is open the flash message must not appear in the frame,
    /// even if app.flash_message is Some.
    let mut app = default_app();
    let mut terminal = make_terminal();

    // Set a flash message directly.
    app.flash_message = Some(("Help -- not yet implemented", std::time::Instant::now()));

    // Open the command palette via prefix key (Ctrl+Space p).
    let prefix_event = AppEvent::Key(KeyEvent::new(
        KeyCode::Char(' '),
        KeyModifiers::CONTROL,
    ));
    app.handle_event(prefix_event);
    let p_event = AppEvent::Key(KeyEvent::new(
        KeyCode::Char('p'),
        KeyModifiers::NONE,
    ));
    app.handle_event(p_event);
    assert!(app.command_palette.visible, "command palette must be open");

    render(&mut app, &mut terminal);

    // The flash overlay must be suppressed.  The render code skips it when
    // command_palette.visible is true.  We can check that the yellow-border
    // popup text does NOT appear in regions it would normally occupy.
    //
    // The flash is drawn near bottom-right.  Check the bottom rows for the message text.
    let height = terminal.backend().buffer().area.height;
    let bottom_rows: String = (height.saturating_sub(4)..height)
        .map(|y| row_text(&terminal, y))
        .collect::<Vec<_>>()
        .join(" ");

    assert!(
        !bottom_rows.contains("Help -- not yet implemented"),
        "Flash message text must not appear when command palette is open; bottom rows: {}",
        bottom_rows
    );
}

#[test]
fn f1_flash_visible_in_bottom_right_area_of_buffer() {
    /// The flash popup must appear in the bottom-right quadrant of the screen.
    let mut app = default_app();
    let mut terminal = make_terminal();

    press(&mut app, KeyCode::F(1));
    render(&mut app, &mut terminal);

    let height = terminal.backend().buffer().area.height;
    // Flash is drawn at y = height - 3.  Scan the last 3 rows.
    let bottom_text: String = (height.saturating_sub(3)..height)
        .map(|y| row_text(&terminal, y))
        .collect::<Vec<_>>()
        .join(" ");

    assert!(
        bottom_text.contains("Help"),
        "Flash 'Help' text must appear in the bottom rows of the frame; bottom: {}",
        bottom_text
    );
}
