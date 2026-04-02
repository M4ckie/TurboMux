/// Phase 11 integration tests — Fuzzy File Finder wiring.
///
/// Verifies that App correctly opens/closes the file finder overlay and
/// processes typing input to filter results.
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use turbomux::app::App;
use turbomux::event::AppEvent;
use turbomux::keybindings::InputMode;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn plain_app() -> App {
    let (tx, _rx) = crossbeam_channel::unbounded();
    App::new(tx)
}

fn key(code: KeyCode) -> AppEvent {
    AppEvent::Key(KeyEvent::new(code, KeyModifiers::NONE))
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

/// OpenFileFinder command sets mode to FileFinder and makes visible = true.
#[test]
fn open_file_finder_sets_mode_and_visible() {
    let mut app = plain_app();
    // Directly invoke execute_command via the public handle_event path.
    // We trigger it by issuing the command through the prefix sequence:
    // Ctrl+Space enters PrefixKey, then 'f' fires OpenFileFinder.
    app.handle_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Char(' '),
        KeyModifiers::CONTROL,
    )));
    app.handle_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Char('f'),
        KeyModifiers::NONE,
    )));

    assert_eq!(
        app.keybinding_manager.mode,
        InputMode::FileFinder,
        "mode should be FileFinder after OpenFileFinder command"
    );
    assert!(
        app.file_finder.visible,
        "file_finder.visible should be true after opening"
    );
}

/// Esc in FileFinder mode closes the finder and restores the previous mode.
#[test]
fn esc_closes_file_finder() {
    let mut app = plain_app();

    // Open via prefix sequence.
    app.handle_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Char(' '),
        KeyModifiers::CONTROL,
    )));
    app.handle_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Char('f'),
        KeyModifiers::NONE,
    )));

    assert_eq!(app.keybinding_manager.mode, InputMode::FileFinder);

    // Press Esc to close.
    app.handle_event(key(KeyCode::Esc));

    assert!(
        !app.file_finder.visible,
        "file_finder.visible should be false after Esc"
    );
    assert_ne!(
        app.keybinding_manager.mode,
        InputMode::FileFinder,
        "mode should no longer be FileFinder after Esc"
    );
}

/// Typing characters while in FileFinder mode updates input and filters results.
#[test]
fn typing_updates_input_and_filters() {
    let mut app = plain_app();

    // Open finder.
    app.handle_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Char(' '),
        KeyModifiers::CONTROL,
    )));
    app.handle_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Char('f'),
        KeyModifiers::NONE,
    )));

    assert_eq!(app.keybinding_manager.mode, InputMode::FileFinder);

    let initial_count = app.file_finder.filtered.len();

    // Type a character that is unlikely to match everything.
    app.handle_event(key(KeyCode::Char('z')));
    assert_eq!(
        app.file_finder.input, "z",
        "input should contain the typed character"
    );
    // Filtered results should be a subset (or equal) of the initial count.
    assert!(
        app.file_finder.filtered.len() <= initial_count,
        "filtered list should not grow after typing"
    );

    // Backspace removes the character and restores results.
    app.handle_event(key(KeyCode::Backspace));
    assert!(
        app.file_finder.input.is_empty(),
        "input should be empty after Backspace"
    );
    assert_eq!(
        app.file_finder.filtered.len(),
        initial_count,
        "filtered list should be fully restored after clearing query"
    );
}
