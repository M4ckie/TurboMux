// Library shim that re-exports all internal modules so that `tests/` integration
// tests can reference them as `turbomux::app`, `turbomux::event`, etc.
// The binary entry-point (main.rs) continues to use `mod` declarations directly.
pub mod app;
pub mod config;
pub mod editor;
pub mod event;
pub mod event_handler;
pub mod file_explorer;
pub mod keybindings;
pub mod layout;
pub mod pty;
pub mod terminal_panel;
