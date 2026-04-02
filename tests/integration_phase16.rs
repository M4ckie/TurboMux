/// Phase 16 — Clipboard Integration: integration tests.
use turbomux::clipboard::{Clipboard, ClipboardBackend};
use turbomux::keybindings::{KeybindingManager, KeyAction, InputMode};
use turbomux::keybindings::command::Command;
use turbomux::pty::buffer::TerminalBuffer;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

// ── Clipboard smoke test ──────────────────────────────────────────────────────

#[test]
fn clipboard_new_smoke_test() {
    // Clipboard::new() must construct without panicking.
    let cb = Clipboard::new();
    assert_eq!(cb.paste(), "");
}

#[test]
fn clipboard_copy_paste_roundtrip_internal() {
    // Clipboard::new() detects the backend; regardless of which is chosen,
    // the internal buffer is always updated by copy().
    let mut cb = Clipboard::new();
    cb.copy("phase 16 test");
    assert_eq!(cb.paste(), "phase 16 test");
}

// ── TerminalBuffer selection roundtrip ───────────────────────────────────────

fn make_buf(cols: u16, rows: u16) -> TerminalBuffer {
    TerminalBuffer::new(cols, rows)
}

#[test]
fn selection_start_move_extract_roundtrip() {
    let mut buf = make_buf(20, 5);
    buf.process_bytes(b"Hello, World!");
    // Select "Hello"
    buf.start_selection(0, 0);
    buf.move_selection_cursor(0, 4);
    let text = buf.extract_selected_text();
    assert_eq!(text, "Hello");
}

#[test]
fn selection_range_is_sorted() {
    let mut buf = make_buf(20, 5);
    // Anchor after cursor — range must be normalised.
    buf.start_selection(3, 10);
    buf.move_selection_cursor(1, 2);
    let ((sr, sc), (er, ec)) = buf.selection_range().unwrap();
    assert!(sr < er || (sr == er && sc <= ec));
    assert_eq!((sr, sc), (1, 2));
    assert_eq!((er, ec), (3, 10));
}

#[test]
fn clear_selection_resets_both_fields() {
    let mut buf = make_buf(20, 5);
    buf.start_selection(0, 0);
    buf.move_selection_cursor(2, 5);
    buf.clear_selection();
    assert_eq!(buf.select_anchor, None);
    assert_eq!(buf.select_cursor, None);
}

// ── Selection across scrollback boundary ─────────────────────────────────────

#[test]
fn selection_spanning_scrollback_boundary_extracts_non_empty() {
    let mut buf = make_buf(5, 2);
    // Write 3 lines into a 2-row buffer to push rows into scrollback.
    buf.process_bytes(b"AAAAA\r\n");
    buf.process_bytes(b"BBBBB\r\n");
    buf.process_bytes(b"CCCCC");

    assert!(buf.scrollback.len() >= 1, "Expected at least one scrollback row");

    let last_vrow = buf.virtual_row_count() - 1;
    buf.start_selection(0, 0);
    buf.move_selection_cursor(last_vrow, 4);

    let text = buf.extract_selected_text();
    assert!(!text.is_empty(), "Selected text must not be empty");
    // Should contain content from both scrollback and grid rows.
    assert!(text.contains('A') || text.contains('B') || text.contains('C'));
}

// ── Command count ─────────────────────────────────────────────────────────────

#[test]
fn command_all_returns_29_variants() {
    // After all phases merged: 43 total commands.
    assert_eq!(Command::all().len(), 43);
}

#[test]
fn enter_select_mode_in_all() {
    assert!(Command::all().contains(&Command::EnterSelectMode));
}

#[test]
fn yank_selection_in_all() {
    assert!(Command::all().contains(&Command::YankSelection));
}

#[test]
fn exit_select_mode_in_all() {
    assert!(Command::all().contains(&Command::ExitSelectMode));
}

// ── Keybinding: Ctrl+Space v → EnterSelectMode ───────────────────────────────

#[test]
fn ctrl_space_v_produces_enter_select_mode() {
    let mut km = KeybindingManager::new();

    // Enter PtyPassthrough so Ctrl+Space is handled.
    km.enter_mode(InputMode::PtyPassthrough);

    // Ctrl+Space → PrefixKey
    let ctrl_space = KeyEvent::new(KeyCode::Char(' '), KeyModifiers::CONTROL);
    let action = km.process_key(ctrl_space);
    assert_eq!(action, KeyAction::Consumed);
    assert_eq!(km.mode, InputMode::PrefixKey);

    // 'v' → EnterSelectMode
    let v = KeyEvent::new(KeyCode::Char('v'), KeyModifiers::NONE);
    let action = km.process_key(v);
    assert_eq!(action, KeyAction::Execute(Command::EnterSelectMode));
}

#[test]
fn ctrl_space_reachable_from_select_mode() {
    // The spec requires Ctrl+Space to still work from SelectMode.
    let mut km = KeybindingManager::new();
    km.enter_mode(InputMode::SelectMode);

    let ctrl_space = KeyEvent::new(KeyCode::Char(' '), KeyModifiers::CONTROL);
    let action = km.process_key(ctrl_space);
    assert_eq!(action, KeyAction::Consumed);
    assert_eq!(km.mode, InputMode::PrefixKey);
}

// ── mode_indicator returns "SELECT" for SelectMode ───────────────────────────

#[test]
fn select_mode_indicator_label() {
    use turbomux::app::App;
    use turbomux::event::AppEvent;
    use crossbeam_channel::unbounded;

    let (tx, _rx) = unbounded::<AppEvent>();
    let mut app = App::new(tx);

    app.keybinding_manager.enter_mode(InputMode::SelectMode);
    let (label, _bg, _fg) = app.mode_indicator();
    assert_eq!(label, "SELECT");
}

#[test]
fn select_mode_variant_exists() {
    // Confirm SelectMode can be constructed and compared.
    let mode = InputMode::SelectMode;
    assert_eq!(mode, InputMode::SelectMode);
    assert_ne!(mode, InputMode::Normal);
}
