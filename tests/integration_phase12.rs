/// Phase 12 integration tests — Scrollback + Search in Terminals.
///
/// Tests cover:
///   - TerminalBuffer view_offset mechanics
///   - Scrollback clamping
///   - view_offset pinning when new output arrives
///   - Search substring matching and match cycling
///   - ExitScrollMode resets view_offset
///   - Keybinding: Ctrl+Space [ enters scroll mode
///   - Command enum: new scroll/search commands present in all()

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use turbomux::event::AppEvent;
use turbomux::keybindings::command::Command;
use turbomux::keybindings::{InputMode, KeybindingManager};
use turbomux::pty::buffer::TerminalBuffer;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn make_buf(cols: u16, rows: u16) -> TerminalBuffer {
    TerminalBuffer::new(cols, rows)
}

/// Fill the buffer with `n` lines of content (pushing into scrollback) and
/// return the buffer. Each line is the ASCII character for that line index.
fn buf_with_scrollback(cols: u16, rows: u16, extra_lines: usize) -> TerminalBuffer {
    let mut buf = make_buf(cols, rows);
    for i in 0..extra_lines {
        let line = format!("line{:04}\n", i);
        buf.process_bytes(line.as_bytes());
    }
    buf
}

// ---------------------------------------------------------------------------
// 12.1 — view_offset defaults to 0
// ---------------------------------------------------------------------------

#[test]
fn view_offset_starts_at_zero() {
    // A freshly created buffer must have view_offset == 0 (live output).
    let buf = make_buf(80, 24);
    assert_eq!(buf.view_offset, 0);
}

// ---------------------------------------------------------------------------
// 12.2 — scroll_view_up increments view_offset
// ---------------------------------------------------------------------------

#[test]
fn scroll_view_up_increments_offset() {
    // After scrolling up by 3 into a buffer that has scrollback, view_offset == 3.
    let mut buf = buf_with_scrollback(80, 5, 20);
    assert!(buf.scrollback.len() >= 3, "need at least 3 scrollback lines");
    buf.scroll_view_up(3);
    assert_eq!(buf.view_offset, 3);
}

#[test]
fn scroll_view_up_multiple_calls_accumulate() {
    let mut buf = buf_with_scrollback(80, 5, 20);
    buf.scroll_view_up(2);
    buf.scroll_view_up(5);
    assert_eq!(buf.view_offset, 7);
}

// ---------------------------------------------------------------------------
// 12.3 — view_offset clamps at scrollback length
// ---------------------------------------------------------------------------

#[test]
fn scroll_view_up_clamps_at_scrollback_len() {
    // Scrolling up more than scrollback lines clamps at scrollback.len().
    let mut buf = buf_with_scrollback(80, 5, 10);
    let max = buf.scrollback.len();
    assert!(max > 0, "need some scrollback for this test");
    buf.scroll_view_up(max + 9999);
    assert_eq!(buf.view_offset, max);
}

// ---------------------------------------------------------------------------
// 12.4 — scroll_view_down decrements offset toward zero
// ---------------------------------------------------------------------------

#[test]
fn scroll_view_down_decrements_offset() {
    let mut buf = buf_with_scrollback(80, 5, 20);
    buf.scroll_view_up(10);
    buf.scroll_view_down(4);
    assert_eq!(buf.view_offset, 6);
}

#[test]
fn scroll_view_down_clamps_at_zero() {
    let mut buf = buf_with_scrollback(80, 5, 20);
    buf.scroll_view_up(5);
    buf.scroll_view_down(100);
    assert_eq!(buf.view_offset, 0);
}

// ---------------------------------------------------------------------------
// 12.5 — exit_scroll_mode resets view_offset to 0
// ---------------------------------------------------------------------------

#[test]
fn exit_scroll_mode_resets_view_offset() {
    let mut buf = buf_with_scrollback(80, 5, 20);
    buf.scroll_view_up(8);
    assert_ne!(buf.view_offset, 0);
    buf.exit_scroll_mode();
    assert_eq!(buf.view_offset, 0);
}

// ---------------------------------------------------------------------------
// 12.6 — new output while scrolled increments view_offset to stay pinned
// ---------------------------------------------------------------------------

#[test]
fn new_output_increments_view_offset_when_scrolled() {
    // Fill buffer until we have some scrollback, scroll up, then add more data
    // and verify view_offset grew so the view stays fixed.
    let mut buf = buf_with_scrollback(80, 5, 15);
    assert!(buf.scrollback.len() > 0);
    buf.scroll_view_up(5);
    let offset_before = buf.view_offset;

    // Feed one more newline — should push a line into scrollback and bump offset.
    let before_sb = buf.scrollback.len();
    buf.process_bytes(b"extra\n");
    let after_sb = buf.scrollback.len();
    if after_sb > before_sb {
        // offset should have grown by the number of new scrollback lines
        assert_eq!(buf.view_offset, offset_before + (after_sb - before_sb));
    }
    // view_offset must never go negative or below the previous value when data
    // was added (it stays >= offset_before).
    assert!(buf.view_offset >= offset_before);
}

#[test]
fn no_view_offset_change_when_not_scrolled() {
    // If view_offset == 0, new output must NOT change it.
    let mut buf = buf_with_scrollback(80, 5, 10);
    assert_eq!(buf.view_offset, 0);
    buf.process_bytes(b"more output\n");
    assert_eq!(buf.view_offset, 0);
}

// ---------------------------------------------------------------------------
// 12.7 — search: run_search finds correct positions
// ---------------------------------------------------------------------------

#[test]
fn run_search_finds_matches_in_grid() {
    // Put known content into the grid then search for it.
    let mut buf = make_buf(80, 5);
    buf.process_bytes(b"hello world\r\n");
    buf.process_bytes(b"foo bar baz\r\n");
    buf.process_bytes(b"hello again\r\n");

    buf.run_search("hello");
    // Should find at least two matches.
    assert!(
        buf.search_matches.len() >= 2,
        "expected >= 2 matches for 'hello', got {}",
        buf.search_matches.len()
    );
    // All matches must have col 0 (line starts with 'hello').
    for &(_, col) in &buf.search_matches {
        assert_eq!(col, 0, "expected col 0 for 'hello' match");
    }
}

#[test]
fn run_search_empty_query_clears_matches() {
    let mut buf = make_buf(80, 5);
    buf.process_bytes(b"hello\r\n");
    buf.run_search("hello");
    assert!(!buf.search_matches.is_empty());
    buf.run_search("");
    assert!(buf.search_matches.is_empty());
}

#[test]
fn run_search_no_match_gives_empty_list() {
    let mut buf = make_buf(80, 5);
    buf.process_bytes(b"hello world\r\n");
    buf.run_search("zzznomatch");
    assert!(buf.search_matches.is_empty());
}

#[test]
fn run_search_resets_current_match_to_zero() {
    let mut buf = make_buf(80, 5);
    buf.process_bytes(b"x x x\r\n");
    buf.run_search("x");
    buf.current_match = 1;
    buf.run_search("x");
    assert_eq!(buf.current_match, 0);
}

// ---------------------------------------------------------------------------
// 12.8 — search_next / search_prev cycle through matches
// ---------------------------------------------------------------------------

#[test]
fn search_next_advances_current_match() {
    let mut buf = make_buf(80, 5);
    buf.process_bytes(b"a a a\r\n");
    buf.run_search("a");
    assert!(buf.search_matches.len() >= 2);
    buf.search_next();
    assert_eq!(buf.current_match, 1);
}

#[test]
fn search_next_wraps_around() {
    let mut buf = make_buf(80, 5);
    buf.process_bytes(b"a a\r\n");
    buf.run_search("a");
    let n = buf.search_matches.len();
    assert!(n >= 2);
    // Advance to last match.
    buf.current_match = n - 1;
    buf.search_next();
    assert_eq!(buf.current_match, 0);
}

#[test]
fn search_prev_goes_back() {
    let mut buf = make_buf(80, 5);
    buf.process_bytes(b"a a a\r\n");
    buf.run_search("a");
    assert!(buf.search_matches.len() >= 2);
    buf.current_match = 2;
    buf.search_prev();
    assert_eq!(buf.current_match, 1);
}

#[test]
fn search_prev_wraps_to_last() {
    let mut buf = make_buf(80, 5);
    buf.process_bytes(b"a a\r\n");
    buf.run_search("a");
    let n = buf.search_matches.len();
    assert!(n >= 2);
    buf.current_match = 0;
    buf.search_prev();
    assert_eq!(buf.current_match, n - 1);
}

#[test]
fn search_next_on_empty_matches_does_not_panic() {
    let mut buf = make_buf(80, 5);
    buf.search_next(); // must not panic
    buf.search_prev(); // must not panic
}

// ---------------------------------------------------------------------------
// 12.9 — Command enum: scroll/search commands in all()
// ---------------------------------------------------------------------------

#[test]
fn enter_scroll_mode_command_in_all() {
    assert!(Command::all().contains(&Command::EnterScrollMode));
}

#[test]
fn scroll_up_command_in_all() {
    assert!(Command::all().contains(&Command::ScrollUp));
}

#[test]
fn scroll_down_command_in_all() {
    assert!(Command::all().contains(&Command::ScrollDown));
}

#[test]
fn scroll_page_up_command_in_all() {
    assert!(Command::all().contains(&Command::ScrollPageUp));
}

#[test]
fn scroll_page_down_command_in_all() {
    assert!(Command::all().contains(&Command::ScrollPageDown));
}

#[test]
fn search_in_pane_command_in_all() {
    assert!(Command::all().contains(&Command::SearchInPane));
}

#[test]
fn search_next_command_in_all() {
    assert!(Command::all().contains(&Command::SearchNext));
}

#[test]
fn search_prev_command_in_all() {
    assert!(Command::all().contains(&Command::SearchPrev));
}

#[test]
fn exit_scroll_mode_command_in_all() {
    assert!(Command::all().contains(&Command::ExitScrollMode));
}

#[test]
fn scroll_commands_have_non_empty_names() {
    let scroll_cmds = [
        Command::EnterScrollMode,
        Command::ScrollUp,
        Command::ScrollDown,
        Command::ScrollPageUp,
        Command::ScrollPageDown,
        Command::SearchInPane,
        Command::SearchNext,
        Command::SearchPrev,
        Command::ExitScrollMode,
    ];
    for cmd in &scroll_cmds {
        assert!(!cmd.name().is_empty(), "{:?}.name() is empty", cmd);
        assert!(!cmd.description().is_empty(), "{:?}.description() is empty", cmd);
    }
}

// ---------------------------------------------------------------------------
// 12.10 — Keybinding: Ctrl+Space [ enters ScrollMode
// ---------------------------------------------------------------------------

#[test]
fn prefix_bracket_enters_scroll_mode_command() {
    // Ctrl+Space [ should produce Execute(EnterScrollMode).
    let mut km = KeybindingManager::new();
    km.enter_mode(InputMode::PtyPassthrough);
    // Enter prefix mode
    let ctrl_space = KeyEvent::new(KeyCode::Char(' '), KeyModifiers::CONTROL);
    km.process_key(ctrl_space);
    assert_eq!(km.mode, InputMode::PrefixKey);
    // Press [
    let bracket = KeyEvent::new(KeyCode::Char('['), KeyModifiers::NONE);
    let action = km.process_key(bracket);
    use turbomux::keybindings::KeyAction;
    assert_eq!(action, KeyAction::Execute(Command::EnterScrollMode));
    // Must have exited prefix mode back to PtyPassthrough
    assert_eq!(km.mode, InputMode::PtyPassthrough);
}

#[test]
fn scroll_mode_in_mode_enum() {
    // InputMode::ScrollMode must be a valid, constructible variant.
    let mode = InputMode::ScrollMode;
    assert_eq!(mode, InputMode::ScrollMode);
}

// ---------------------------------------------------------------------------
// 12.11 — visible_rows returns the correct slice
// ---------------------------------------------------------------------------

#[test]
fn visible_rows_at_live_edge_returns_grid_rows() {
    // With view_offset == 0, visible_rows should return grid content.
    let mut buf = make_buf(5, 3);
    // Write 3 distinct lines filling the 3-row grid.
    buf.process_bytes(b"aaaaa");
    buf.process_bytes(b"\r\n");
    buf.process_bytes(b"bbbbb");
    // visible_rows(3) should give us 3 rows.
    let rows = buf.visible_rows(3);
    assert_eq!(rows.len(), 3);
}

#[test]
fn visible_rows_scrolled_up_returns_scrollback_rows() {
    // With view_offset > 0 we should see scrollback rows at the top.
    let mut buf = buf_with_scrollback(80, 5, 20);
    let sb_len = buf.scrollback.len();
    assert!(sb_len > 0);
    // Scroll all the way up.
    buf.scroll_view_up(sb_len);
    // visible_rows(5) should start at the beginning of scrollback.
    let rows = buf.visible_rows(5);
    assert_eq!(rows.len(), 5);
    // First visible row should match scrollback[0].
    assert_eq!(rows[0].as_ptr(), buf.scrollback[0].as_ptr());
}

// ---------------------------------------------------------------------------
// 12.12 — total_lines counts scrollback + grid
// ---------------------------------------------------------------------------

#[test]
fn total_lines_equals_scrollback_plus_grid() {
    let mut buf = buf_with_scrollback(80, 5, 10);
    assert_eq!(buf.virtual_row_count(), buf.scrollback.len() + buf.grid.len());
}
