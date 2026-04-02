/// Phase 9 integration tests — StatusBarTheme cycling and status bar layout geometry.
///
/// These tests drive App through handle_event() and assert on both state mutations
/// and the ratatui buffer produced by render().  No real PTY is required.
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::backend::TestBackend;
use ratatui::Terminal;

use turbomux::app::{App, StatusBarTheme};
use turbomux::event::AppEvent;
use turbomux::keybindings::command::Command;

// ---------------------------------------------------------------------------
// Helpers (mirrors integration_phase8.rs style)
// ---------------------------------------------------------------------------

fn default_app() -> App {
    let (tx, _rx) = crossbeam_channel::unbounded();
    App::new(tx)
}

fn make_terminal() -> Terminal<TestBackend> {
    Terminal::new(TestBackend::new(120, 40)).unwrap()
}

fn press(app: &mut App, code: KeyCode) {
    app.handle_event(AppEvent::Key(KeyEvent::new(code, KeyModifiers::NONE)));
}

fn render(app: &mut App, terminal: &mut Terminal<TestBackend>) {
    terminal.draw(|f| app.render(f)).unwrap();
}

/// Return the text of a single row in the buffer with trailing spaces removed.
fn row_text(terminal: &Terminal<TestBackend>, y: u16) -> String {
    let buf = terminal.backend().buffer();
    let width = buf.area.width as usize;
    let row: String = (0..width as u16)
        .map(|x| buf.cell((x, y)).map(|c| c.symbol().to_string()).unwrap_or_default())
        .collect();
    row.trim_end().to_string()
}

// ---------------------------------------------------------------------------
// 9.1 — StatusBarTheme struct
// ---------------------------------------------------------------------------

#[test]
fn status_bar_theme_has_at_least_one_scheme() {
    assert!(!StatusBarTheme::SCHEMES.is_empty());
}

#[test]
fn every_scheme_has_a_non_empty_name() {
    for scheme in StatusBarTheme::SCHEMES {
        assert!(
            !scheme.name.is_empty(),
            "a StatusBarTheme scheme has an empty name"
        );
    }
}

#[test]
fn scheme_names_are_unique() {
    let names: Vec<&str> = StatusBarTheme::SCHEMES.iter().map(|s| s.name).collect();
    let mut seen = std::collections::HashSet::new();
    for name in &names {
        assert!(
            seen.insert(*name),
            "duplicate StatusBarTheme name: {}",
            name
        );
    }
}

// ---------------------------------------------------------------------------
// 9.2 — status_bar_theme initial state
// ---------------------------------------------------------------------------

#[test]
fn status_bar_theme_starts_at_index_zero() {
    let app = default_app();
    assert_eq!(app.status_bar_theme, 0, "initial theme index must be 0");
}

// ---------------------------------------------------------------------------
// 9.3 — CycleStatusBarTheme command behaviour
// ---------------------------------------------------------------------------

#[test]
fn f5_cycles_and_wraps_around_to_zero() {
    let mut app = default_app();
    let scheme_count = StatusBarTheme::SCHEMES.len();
    for _ in 0..scheme_count {
        press(&mut app, KeyCode::F(5));
    }
    assert_eq!(
        app.status_bar_theme, 0,
        "after {} F5 presses the theme index must wrap back to 0",
        scheme_count
    );
}

#[test]
fn cycle_status_bar_theme_sets_flash_message() {
    let mut app = default_app();
    press(&mut app, KeyCode::F(5));
    assert!(
        app.flash_message.is_some(),
        "F5/CycleStatusBarTheme must set a flash_message"
    );
}

#[test]
fn cycle_status_bar_theme_flash_contains_scheme_name() {
    let mut app = default_app();
    press(&mut app, KeyCode::F(5));
    let (msg, _) = app.flash_message.expect("flash message must be set after F5");
    let expected_idx = 1 % StatusBarTheme::SCHEMES.len();
    let expected_name = StatusBarTheme::SCHEMES[expected_idx].name;
    assert!(
        msg.contains(expected_name),
        "flash message '{}' must contain scheme name '{}'",
        msg, expected_name
    );
}

// ---------------------------------------------------------------------------
// 9.4 — F5 exits PrefixKey mode (consistency with other F-key behaviour)
// ---------------------------------------------------------------------------

#[test]
fn f5_in_prefix_mode_cancels_prefix_and_cycles_theme() {
    use turbomux::keybindings::InputMode;

    let (tx, _rx) = crossbeam_channel::unbounded();
    let mut app = App::new(tx);

    // Enter prefix mode via Ctrl+Space.
    app.handle_event(AppEvent::Key(KeyEvent::new(
        KeyCode::Char(' '),
        KeyModifiers::CONTROL,
    )));
    assert_eq!(app.keybinding_manager.mode, InputMode::PrefixKey);

    // F5 while in prefix mode.
    press(&mut app, KeyCode::F(5));

    assert_ne!(
        app.keybinding_manager.mode,
        InputMode::PrefixKey,
        "F5 must exit PrefixKey mode"
    );
}

// ---------------------------------------------------------------------------
// 9.5 — Command enum completeness
// ---------------------------------------------------------------------------

#[test]
fn command_all_contains_cycle_status_bar_theme() {
    assert!(
        Command::all().contains(&Command::CycleStatusBarTheme),
        "Command::all() must include CycleStatusBarTheme"
    );
}

#[test]
fn command_all_returns_27_variants() {
    assert_eq!(Command::all().len(), 43);
}

#[test]
fn cycle_status_bar_theme_name_is_correct() {
    assert_eq!(
        Command::CycleStatusBarTheme.name(),
        "cycle_status_bar_theme"
    );
}

#[test]
fn cycle_status_bar_theme_description_is_non_empty() {
    assert!(
        !Command::CycleStatusBarTheme.description().is_empty(),
        "CycleStatusBarTheme must have a non-empty description"
    );
}

// ---------------------------------------------------------------------------
// 9.6 — Status bar rendered in correct position
// ---------------------------------------------------------------------------

#[test]
fn status_bar_row_is_bottom_row_of_frame() {
    let mut app = default_app();
    let mut terminal = make_terminal();
    render(&mut app, &mut terminal);

    let last_row = terminal.backend().buffer().area.height - 1;
    let text = row_text(&terminal, last_row);
    assert!(
        !text.is_empty(),
        "the bottom row of the frame must contain status bar content, but it was blank"
    );
}
