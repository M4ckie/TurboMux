/// Phase 17 integration tests — Status bar polish: theme variants, mode indicators,
/// cycling behaviour, and rendering at narrow widths.
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::backend::TestBackend;
use ratatui::Terminal;

use turbomux::app::{App, Focus, StatusBarTheme};
use turbomux::event::AppEvent;
use turbomux::keybindings::InputMode;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn default_app() -> App {
    let (tx, _rx) = crossbeam_channel::unbounded();
    App::new(tx)
}

fn make_terminal(width: u16, height: u16) -> Terminal<TestBackend> {
    Terminal::new(TestBackend::new(width, height)).unwrap()
}

fn render(app: &mut App, terminal: &mut Terminal<TestBackend>) {
    terminal.draw(|f| app.render(f)).unwrap();
}

fn press(app: &mut App, code: KeyCode) {
    app.handle_event(AppEvent::Key(KeyEvent::new(code, KeyModifiers::NONE)));
}

/// Return the text content of a row, trailing spaces stripped.
fn row_text(terminal: &Terminal<TestBackend>, y: u16) -> String {
    let buf = terminal.backend().buffer();
    let width = buf.area.width as usize;
    let row: String = (0..width as u16)
        .map(|x| buf.cell((x, y)).map(|c| c.symbol().to_string()).unwrap_or_default())
        .collect();
    row.trim_end().to_string()
}

// ---------------------------------------------------------------------------
// 17.1 — StatusBarTheme::SCHEMES contains exactly 5 schemes
// ---------------------------------------------------------------------------

#[test]
fn schemes_len_is_five() {
    assert_eq!(
        StatusBarTheme::SCHEMES.len(),
        5,
        "Expected 5 StatusBarTheme schemes (Dark, Ocean, Forest, Sunset, Light)"
    );
}

// ---------------------------------------------------------------------------
// 17.2 — All 5 scheme names are unique
// ---------------------------------------------------------------------------

#[test]
fn all_five_scheme_names_are_unique() {
    let mut seen = std::collections::HashSet::new();
    for s in StatusBarTheme::SCHEMES {
        assert!(
            seen.insert(s.name),
            "Duplicate StatusBarTheme name: {}",
            s.name
        );
    }
}

// ---------------------------------------------------------------------------
// 17.3 — The expected scheme names exist
// ---------------------------------------------------------------------------

#[test]
fn dark_scheme_exists() {
    assert!(StatusBarTheme::SCHEMES.iter().any(|s| s.name == "Dark"));
}

#[test]
fn ocean_scheme_exists() {
    assert!(StatusBarTheme::SCHEMES.iter().any(|s| s.name == "Ocean"));
}

#[test]
fn forest_scheme_exists() {
    assert!(StatusBarTheme::SCHEMES.iter().any(|s| s.name == "Forest"));
}

#[test]
fn sunset_scheme_exists() {
    assert!(StatusBarTheme::SCHEMES.iter().any(|s| s.name == "Sunset"));
}

#[test]
fn light_scheme_exists() {
    assert!(StatusBarTheme::SCHEMES.iter().any(|s| s.name == "Light"));
}

// ---------------------------------------------------------------------------
// 17.4 — All schemes have non-default (non-zero) color values
//         We verify by checking that no two of bg/fg/accent all share the
//         same RGB value — a trivially zeroed scheme would be suspicious.
// ---------------------------------------------------------------------------

#[test]
fn all_schemes_have_non_trivial_colors() {
    use ratatui::style::Color;
    for s in StatusBarTheme::SCHEMES {
        // accent must differ from black/default (all-zeros)
        // We simply assert the scheme has at least one non-Black color in accent or bg.
        let all_black = s.bg == Color::Black && s.accent == Color::Black && s.fg == Color::Black;
        assert!(
            !all_black,
            "Scheme '{}' has all-black colors, likely not intentional",
            s.name
        );
    }
}

// ---------------------------------------------------------------------------
// 17.5 — mode_indicator() returns correct labels
// ---------------------------------------------------------------------------

#[test]
fn mode_indicator_normal_returns_normal_label() {
    let app = default_app();
    // Default mode is Normal
    let (label, _bg, _fg) = app.mode_indicator();
    assert_eq!(label, "NORMAL");
}

#[test]
fn mode_indicator_prefix_returns_prefix_label() {
    let mut app = default_app();
    app.keybinding_manager.enter_mode(InputMode::PrefixKey);
    let (label, _bg, _fg) = app.mode_indicator();
    assert_eq!(label, "PREFIX");
}

#[test]
fn mode_indicator_command_palette_returns_command_label() {
    let mut app = default_app();
    app.keybinding_manager.enter_mode(InputMode::CommandPalette);
    let (label, _bg, _fg) = app.mode_indicator();
    assert_eq!(label, "COMMAND");
}

#[test]
fn mode_indicator_passthrough_editor_focus_returns_editor_label() {
    let mut app = default_app();
    app.focus = Focus::Editor;
    app.keybinding_manager.enter_mode(InputMode::PtyPassthrough);
    let (label, _bg, _fg) = app.mode_indicator();
    assert_eq!(label, "EDITOR");
}

#[test]
fn mode_indicator_passthrough_terminal_focus_returns_terminal_label() {
    let mut app = default_app();
    app.focus = Focus::Terminal;
    app.keybinding_manager.enter_mode(InputMode::PtyPassthrough);
    let (label, _bg, _fg) = app.mode_indicator();
    assert_eq!(label, "TERMINAL");
}

// ---------------------------------------------------------------------------
// 17.6 — F5 cycling wraps from index 4 back to 0
// ---------------------------------------------------------------------------

#[test]
fn f5_cycling_wraps_at_five() {
    let mut app = default_app();
    for _ in 0..StatusBarTheme::SCHEMES.len() {
        press(&mut app, KeyCode::F(5));
    }
    assert_eq!(
        app.status_bar_theme,
        0,
        "After {} F5 presses the index must wrap back to 0",
        StatusBarTheme::SCHEMES.len()
    );
}

#[test]
fn f5_advances_theme_index_by_one() {
    let mut app = default_app();
    assert_eq!(app.status_bar_theme, 0);
    press(&mut app, KeyCode::F(5));
    assert_eq!(app.status_bar_theme, 1);
}

// ---------------------------------------------------------------------------
// 17.7 — Flash message contains scheme name for all 5 schemes
// ---------------------------------------------------------------------------

#[test]
fn cycle_to_ocean_flash_contains_ocean() {
    let mut app = default_app();
    // Advance to Ocean (index 1)
    press(&mut app, KeyCode::F(5));
    let (msg, _) = app.flash_message.expect("flash must be set");
    assert!(msg.contains("Ocean"), "Expected 'Ocean' in flash: {}", msg);
}

#[test]
fn cycle_to_forest_flash_contains_forest() {
    let mut app = default_app();
    press(&mut app, KeyCode::F(5)); // Ocean
    press(&mut app, KeyCode::F(5)); // Forest
    let (msg, _) = app.flash_message.expect("flash must be set");
    assert!(msg.contains("Forest"), "Expected 'Forest' in flash: {}", msg);
}

#[test]
fn cycle_to_sunset_flash_contains_sunset() {
    let mut app = default_app();
    for _ in 0..3 { press(&mut app, KeyCode::F(5)); }
    let (msg, _) = app.flash_message.expect("flash must be set");
    assert!(msg.contains("Sunset"), "Expected 'Sunset' in flash: {}", msg);
}

#[test]
fn cycle_to_light_flash_contains_light() {
    let mut app = default_app();
    for _ in 0..4 { press(&mut app, KeyCode::F(5)); }
    let (msg, _) = app.flash_message.expect("flash must be set");
    assert!(msg.contains("Light"), "Expected 'Light' in flash: {}", msg);
}

// ---------------------------------------------------------------------------
// 17.8 — Status bar renders at standard width (120) without panic
// ---------------------------------------------------------------------------

#[test]
fn status_bar_renders_at_120_cols_without_panic() {
    let mut app = default_app();
    let mut terminal = make_terminal(120, 40);
    render(&mut app, &mut terminal);
    // The bottom row must have content
    let last_row = terminal.backend().buffer().area.height - 1;
    let text = row_text(&terminal, last_row);
    assert!(
        !text.is_empty(),
        "status bar bottom row must not be blank at 120 cols"
    );
}

// ---------------------------------------------------------------------------
// 17.9 — Status bar renders at 80-column width without panic
// ---------------------------------------------------------------------------

#[test]
fn status_bar_renders_at_80_cols_without_panic() {
    let mut app = default_app();
    let mut terminal = make_terminal(80, 24);
    render(&mut app, &mut terminal);
    // Just assert no panic — at 80 cols some right-side sections may be dropped.
    let last_row = terminal.backend().buffer().area.height - 1;
    // The mode pill is always present so there should be some non-space content.
    let buf = terminal.backend().buffer();
    let has_content = (0..80_u16).any(|x| {
        buf.cell((x, last_row))
            .map(|c| c.symbol() != " ")
            .unwrap_or(false)
    });
    assert!(has_content, "status bar must show at least the mode pill at 80 cols");
}

// ---------------------------------------------------------------------------
// 17.10 — Status bar row is at the very bottom of the frame (regression guard)
// ---------------------------------------------------------------------------

#[test]
fn status_bar_is_on_last_row() {
    let mut app = default_app();
    let mut terminal = make_terminal(120, 40);
    render(&mut app, &mut terminal);
    let last_row = terminal.backend().buffer().area.height - 1;
    let text = row_text(&terminal, last_row);
    assert!(!text.is_empty(), "last row must contain status bar content");
}
