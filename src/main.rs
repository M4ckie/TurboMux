mod claude;
mod app;
mod clipboard;
mod config;
mod config_file;
mod editor;
mod event;
mod event_handler;
mod file_explorer;
mod file_finder;
mod git;
mod keybindings;
mod layout;
mod pty;
mod session;
mod terminal_panel;

use std::io;
use anyhow::Result;
use crossterm::{
    event::{DisableMouseCapture, EnableMouseCapture},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::prelude::*;

use crate::app::App;
use crate::event_handler::EventHandler;
use crate::session::Session;

#[tokio::main]
async fn main() -> Result<()> {
    // Fast path: --hook-send subcommand (no terminal setup needed)
    if std::env::args().nth(1).as_deref() == Some("--hook-send") {
        return Ok(claude::socket::hook_send()?);
    }

    let no_session = std::env::args().any(|a| a == "--no-session");

    // Install panic hook that restores terminal before printing panic
    let original_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), LeaveAlternateScreen, DisableMouseCapture);
        original_hook(panic);
    }));

    // Setup terminal
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    // Load user config (falls back to defaults if file is missing or malformed).
    let turbomux_config = config_file::TurbomuxConfig::load();

    // Create app and event handler
    let event_handler = EventHandler::new(50);
    let hook_listener = claude::socket::HookListener::start(event_handler.sender())
        .ok();
    let mut app = App::new_with_config(event_handler.sender(), turbomux_config);
    if let Some(ref hl) = hook_listener {
        app.hook_socket_path = Some(hl.socket_path().to_string());
    }

    // Restore session if one exists and --no-session was not passed
    let project_root = std::env::current_dir().unwrap_or_default();
    if !no_session {
        if let Some(session) = Session::load(&project_root) {
            session.restore(&mut app, &project_root);
        }
    }

    // Main loop: draw first, then handle events
    while app.running {
        terminal.draw(|frame| app.render(frame))?;
        let event = event_handler.next()?;
        app.handle_event(event);
    }

    // Save session state (best-effort, ignore errors)
    if !no_session {
        let _ = Session::save(&app, &project_root);
    }

    // Cleanup: remove hooks from settings.json and stop socket listener
    let _ = claude::hooks::remove_hooks();
    drop(hook_listener);

    // Restore terminal
    disable_raw_mode()?;
    execute!(
        terminal.backend_mut(),
        LeaveAlternateScreen,
        DisableMouseCapture
    )?;
    terminal.show_cursor()?;

    Ok(())
}
