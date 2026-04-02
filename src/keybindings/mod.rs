pub mod command;
pub mod palette;

use std::time::Instant;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use command::Command;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum InputMode {
    Normal,
    PtyPassthrough,
    CommandPalette,
    Resize,
    PrefixKey,
    ScrollMode,
    FileFinder,
    SelectMode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyAction {
    Execute(Command),
    PassToFocused,
    Consumed,
    FlashMessage(&'static str),
}

pub struct KeybindingManager {
    pub mode: InputMode,
    previous_mode: InputMode,
    prefix_entered_at: Option<Instant>,
}

impl KeybindingManager {
    pub fn new() -> Self {
        Self {
            mode: InputMode::Normal,
            previous_mode: InputMode::Normal,
            prefix_entered_at: None,
        }
    }

    pub fn enter_mode(&mut self, mode: InputMode) {
        self.previous_mode = self.mode;
        self.mode = mode;
        if mode == InputMode::PrefixKey {
            self.prefix_entered_at = Some(Instant::now());
        }
    }

    pub fn exit_to_previous(&mut self) {
        self.mode = self.previous_mode;
        self.prefix_entered_at = None;
    }

    pub fn check_timeout(&mut self, timeout_ms: u64) -> bool {
        if self.mode == InputMode::PrefixKey {
            if let Some(entered) = self.prefix_entered_at {
                if entered.elapsed().as_millis() > timeout_ms as u128 {
                    self.exit_to_previous();
                    return true;
                }
            }
        }
        false
    }

    pub fn process_key(&mut self, key: KeyEvent) -> KeyAction {
        // 1. Tab / Shift+Tab (BackTab) always cycles focus, even in PtyPassthrough
        if key.code == KeyCode::Tab && key.modifiers == KeyModifiers::NONE {
            return KeyAction::Execute(Command::CycleFocusForward);
        }
        if key.code == KeyCode::BackTab {
            return KeyAction::Execute(Command::CycleFocusReverse);
        }

        // 2. Check F-key stub bindings
        if let Some(action) = self.check_fkey(&key) {
            if self.mode == InputMode::PrefixKey {
                self.exit_to_previous();
            }
            return action;
        }

        // 2. Check for Ctrl+Space prefix key entry
        if (self.mode == InputMode::Normal || self.mode == InputMode::PtyPassthrough
                || self.mode == InputMode::ScrollMode
                || self.mode == InputMode::SelectMode)
            && key.code == KeyCode::Char(' ')
            && key.modifiers == KeyModifiers::CONTROL
        {
            self.enter_mode(InputMode::PrefixKey);
            return KeyAction::Consumed;
        }

        // 3. Mode-specific handling
        match self.mode {
            InputMode::PrefixKey => {
                let result = self.handle_prefix_key(&key);
                self.exit_to_previous();
                result
            }
            InputMode::PtyPassthrough => KeyAction::PassToFocused,
            InputMode::CommandPalette => KeyAction::Consumed, // Handled separately by App
            InputMode::FileFinder => KeyAction::Consumed, // Handled separately by App
            InputMode::Normal => {
                // In normal mode, some basic keys work
                match (key.code, key.modifiers) {
                    (KeyCode::Char('q'), KeyModifiers::NONE) => KeyAction::Execute(Command::Quit),
                    _ => KeyAction::Consumed,
                }
            }
            InputMode::Resize => KeyAction::Consumed,
            // ScrollMode: App handles all keys directly; return Consumed here as a fallback.
            InputMode::ScrollMode => KeyAction::Consumed,
            InputMode::SelectMode => KeyAction::Consumed, // Handled by App::handle_select_mode_key
        }
    }

    fn check_fkey(&self, key: &KeyEvent) -> Option<KeyAction> {
        if key.modifiers != KeyModifiers::NONE {
            return None;
        }
        let msg = match key.code {
            KeyCode::F(1)  => "Help -- not yet implemented",
            KeyCode::F(2)  => "Rename file -- not yet implemented",
            KeyCode::F(3)  => "Find in file -- not yet implemented",
            KeyCode::F(4)  => "Toggle sidebar -- not yet implemented (use Ctrl+Space b)",
            KeyCode::F(5)  => return Some(KeyAction::Execute(Command::CycleStatusBarTheme)),
            KeyCode::F(6)  => "Cycle focus -- not yet implemented (use Tab)",
            KeyCode::F(7)  => "New terminal -- not yet implemented (use Ctrl+Space n)",
            KeyCode::F(8)  => "Close tab -- not yet implemented (use Ctrl+Space w)",
            KeyCode::F(9)  => "Toggle terminal panel -- not yet implemented",
            KeyCode::F(10) => "Command palette -- not yet implemented (use Ctrl+Space p)",
            KeyCode::F(12) => "Zoom pane -- not yet implemented (use Ctrl+Space z)",
            _ => return None,
        };
        Some(KeyAction::FlashMessage(msg))
    }

    fn handle_prefix_key(&self, key: &KeyEvent) -> KeyAction {
        match key.code {
            KeyCode::Char('h') => KeyAction::Execute(Command::MoveFocusLeft),
            KeyCode::Char('j') => KeyAction::Execute(Command::MoveFocusDown),
            KeyCode::Char('k') => KeyAction::Execute(Command::MoveFocusUp),
            KeyCode::Char('l') => KeyAction::Execute(Command::MoveFocusRight),
            KeyCode::Char('H') => KeyAction::Execute(Command::ResizeLeft),
            KeyCode::Char('J') => KeyAction::Execute(Command::ResizeDown),
            KeyCode::Char('K') => KeyAction::Execute(Command::ResizeUp),
            KeyCode::Char('L') => KeyAction::Execute(Command::ResizeRight),
            KeyCode::Char('z') => KeyAction::Execute(Command::ZoomPane),
            KeyCode::Char('x') => KeyAction::Execute(Command::ClosePaneFocused),
            KeyCode::Char('n') => KeyAction::Execute(Command::NewTerminal),
            KeyCode::Char('a') => KeyAction::Execute(Command::SpawnClaude),
            KeyCode::Char('b') => KeyAction::Execute(Command::ToggleSidebar),
            KeyCode::Char('t') => KeyAction::Execute(Command::ToggleTerminalPanel),
            KeyCode::Char('p') => KeyAction::Execute(Command::OpenCommandPalette),
            KeyCode::Char('f') => KeyAction::Execute(Command::OpenFileFinder),
            KeyCode::Char('e') => KeyAction::Execute(Command::FocusSidebar),
            KeyCode::Char('w') => KeyAction::Execute(Command::CloseTab),
            KeyCode::Char('q') => KeyAction::Execute(Command::Quit),
            KeyCode::Char('[') => KeyAction::Execute(Command::EnterScrollMode),
            KeyCode::Char('v') => KeyAction::Execute(Command::EnterSelectMode),
            KeyCode::Esc => KeyAction::Consumed, // Just cancel prefix mode
            _ => KeyAction::Consumed, // Unknown, cancel
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manager() -> KeybindingManager {
        KeybindingManager::new()
    }

    // ── construction ─────────────────────────────────────────────────────────

    #[test]
    fn new_starts_in_normal_mode() {
        //  A freshly created manager must begin in Normal mode.
        let km = manager();
        assert_eq!(km.mode, InputMode::Normal);
    }

    // ── mode transitions ─────────────────────────────────────────────────────

    #[test]
    fn enter_mode_changes_current_mode() {
        //  enter_mode() sets mode to the requested value.
        let mut km = manager();
        km.enter_mode(InputMode::PtyPassthrough);
        assert_eq!(km.mode, InputMode::PtyPassthrough);
    }

    #[test]
    fn enter_mode_stores_previous_mode() {
        //  enter_mode() records the mode that was active before the transition.
        let mut km = manager();
        km.enter_mode(InputMode::PtyPassthrough);
        // previous_mode is private; exercise it through exit_to_previous
        km.enter_mode(InputMode::CommandPalette);
        km.exit_to_previous();
        assert_eq!(km.mode, InputMode::PtyPassthrough);
    }

    #[test]
    fn exit_to_previous_restores_prior_mode() {
        //  exit_to_previous() returns to whatever mode was active before the last enter_mode().
        let mut km = manager();
        km.enter_mode(InputMode::PtyPassthrough);
        km.enter_mode(InputMode::PrefixKey);
        km.exit_to_previous();
        assert_eq!(km.mode, InputMode::PtyPassthrough);
    }

    // ── timeout ───────────────────────────────────────────────────────────────

    #[test]
    fn check_timeout_returns_false_when_not_in_prefix_mode() {
        //  check_timeout() must return false when the manager is not in PrefixKey mode.
        let mut km = manager();
        // Default mode is Normal — no timeout should fire.
        assert!(!km.check_timeout(500));
    }

    #[test]
    fn check_timeout_returns_false_when_prefix_entered_recently() {
        //  check_timeout() returns false when the prefix was just entered and hasn't expired.
        let mut km = manager();
        km.enter_mode(InputMode::PrefixKey);
        // 10 seconds: way beyond any real timeout but we haven't slept — it's immediate.
        // Use a very short value; the key was entered nanoseconds ago so it shouldn't expire.
        assert!(!km.check_timeout(10_000));
    }

    // ── prefix key commands ─────────────────────────────────────────────────

    #[test]
    fn prefix_e_executes_focus_sidebar() {
        let mut km = manager();
        km.enter_mode(InputMode::PtyPassthrough);
        km.enter_mode(InputMode::PrefixKey);
        let key = KeyEvent::new(KeyCode::Char('e'), KeyModifiers::NONE);
        assert_eq!(km.process_key(key), KeyAction::Execute(Command::FocusSidebar));
        assert_eq!(km.mode, InputMode::PtyPassthrough);
    }

    #[test]
    fn prefix_w_executes_close_tab() {
        let mut km = manager();
        km.enter_mode(InputMode::PtyPassthrough);
        km.enter_mode(InputMode::PrefixKey);
        let key = KeyEvent::new(KeyCode::Char('w'), KeyModifiers::NONE);
        assert_eq!(km.process_key(key), KeyAction::Execute(Command::CloseTab));
        assert_eq!(km.mode, InputMode::PtyPassthrough);
    }

    #[test]
    fn prefix_p_executes_open_command_palette() {
        let mut km = manager();
        km.enter_mode(InputMode::PtyPassthrough);
        km.enter_mode(InputMode::PrefixKey);
        let key = KeyEvent::new(KeyCode::Char('p'), KeyModifiers::NONE);
        assert_eq!(km.process_key(key), KeyAction::Execute(Command::OpenCommandPalette));
        assert_eq!(km.mode, InputMode::PtyPassthrough);
    }

    #[test]
    fn prefix_n_executes_new_terminal() {
        let mut km = manager();
        km.enter_mode(InputMode::PtyPassthrough);
        km.enter_mode(InputMode::PrefixKey);
        let key = KeyEvent::new(KeyCode::Char('n'), KeyModifiers::NONE);
        assert_eq!(km.process_key(key), KeyAction::Execute(Command::NewTerminal));
        assert_eq!(km.mode, InputMode::PtyPassthrough);
    }

    // ── PtyPassthrough mode ───────────────────────────────────────────────────

    #[test]
    fn passthrough_mode_regular_key_returns_pass_to_focused() {
        //  Ordinary keys in PtyPassthrough must be forwarded to the focused pane.
        let mut km = manager();
        km.enter_mode(InputMode::PtyPassthrough);
        let key = KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE);
        assert_eq!(km.process_key(key), KeyAction::PassToFocused);
    }

    // ── Ctrl+Space prefix entry ───────────────────────────────────────────────

    #[test]
    fn ctrl_space_enters_prefix_mode_from_normal() {
        //  Ctrl+Space in Normal mode must enter PrefixKey mode and return Consumed.
        let mut km = manager();
        let key = KeyEvent::new(KeyCode::Char(' '), KeyModifiers::CONTROL);
        assert_eq!(km.process_key(key), KeyAction::Consumed);
        assert_eq!(km.mode, InputMode::PrefixKey);
    }

    #[test]
    fn ctrl_space_enters_prefix_mode_from_passthrough() {
        //  Ctrl+Space in PtyPassthrough mode must enter PrefixKey mode and return Consumed.
        let mut km = manager();
        km.enter_mode(InputMode::PtyPassthrough);
        let key = KeyEvent::new(KeyCode::Char(' '), KeyModifiers::CONTROL);
        assert_eq!(km.process_key(key), KeyAction::Consumed);
        assert_eq!(km.mode, InputMode::PrefixKey);
    }

    // ── PrefixKey mode ────────────────────────────────────────────────────────

    #[test]
    fn prefix_h_executes_move_focus_left_and_exits_prefix_mode() {
        //  In PrefixKey mode, 'h' must return Execute(MoveFocusLeft) and restore the prior mode.
        let mut km = manager();
        km.enter_mode(InputMode::PtyPassthrough);
        km.enter_mode(InputMode::PrefixKey);
        let key = KeyEvent::new(KeyCode::Char('h'), KeyModifiers::NONE);
        assert_eq!(km.process_key(key), KeyAction::Execute(Command::MoveFocusLeft));
        // Must have exited PrefixKey back to PtyPassthrough
        assert_eq!(km.mode, InputMode::PtyPassthrough);
    }

    #[test]
    fn prefix_esc_returns_consumed_and_exits_prefix_mode() {
        //  In PrefixKey mode, Esc cancels prefix mode and returns Consumed.
        let mut km = manager();
        km.enter_mode(InputMode::PtyPassthrough);
        km.enter_mode(InputMode::PrefixKey);
        let key = KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE);
        assert_eq!(km.process_key(key), KeyAction::Consumed);
        assert_eq!(km.mode, InputMode::PtyPassthrough);
    }

    #[test]
    fn prefix_unknown_key_returns_consumed_and_exits_prefix_mode() {
        //  In PrefixKey mode, an unbound key must return Consumed and cancel prefix mode.
        let mut km = manager();
        km.enter_mode(InputMode::PtyPassthrough);
        km.enter_mode(InputMode::PrefixKey);
        let key = KeyEvent::new(KeyCode::Char('?'), KeyModifiers::NONE);
        assert_eq!(km.process_key(key), KeyAction::Consumed);
        assert_eq!(km.mode, InputMode::PtyPassthrough);
    }

    // ── Normal mode ───────────────────────────────────────────────────────────

    #[test]
    fn normal_mode_q_executes_quit() {
        //  In Normal mode, pressing 'q' must return Execute(Quit).
        let mut km = manager();
        let key = KeyEvent::new(KeyCode::Char('q'), KeyModifiers::NONE);
        assert_eq!(km.process_key(key), KeyAction::Execute(Command::Quit));
    }

    // ── F-key stub bindings ───────────────────────────────────────────────────

    #[test]
    fn f1_returns_flash_help() {
        let mut km = manager();
        let key = KeyEvent::new(KeyCode::F(1), KeyModifiers::NONE);
        assert_eq!(km.process_key(key), KeyAction::FlashMessage("Help -- not yet implemented"));
    }

    #[test]
    fn f2_returns_flash_rename_file() {
        let mut km = manager();
        let key = KeyEvent::new(KeyCode::F(2), KeyModifiers::NONE);
        assert_eq!(km.process_key(key), KeyAction::FlashMessage("Rename file -- not yet implemented"));
    }

    #[test]
    fn f3_returns_flash_find_in_file() {
        let mut km = manager();
        let key = KeyEvent::new(KeyCode::F(3), KeyModifiers::NONE);
        assert_eq!(km.process_key(key), KeyAction::FlashMessage("Find in file -- not yet implemented"));
    }

    #[test]
    fn f4_returns_flash_toggle_sidebar() {
        let mut km = manager();
        let key = KeyEvent::new(KeyCode::F(4), KeyModifiers::NONE);
        assert_eq!(km.process_key(key), KeyAction::FlashMessage("Toggle sidebar -- not yet implemented (use Ctrl+Space b)"));
    }

    #[test]
    fn f5_executes_cycle_status_bar_theme() {
        let mut km = manager();
        let key = KeyEvent::new(KeyCode::F(5), KeyModifiers::NONE);
        assert_eq!(km.process_key(key), KeyAction::Execute(Command::CycleStatusBarTheme));
    }

    #[test]
    fn f6_returns_flash_cycle_focus() {
        let mut km = manager();
        let key = KeyEvent::new(KeyCode::F(6), KeyModifiers::NONE);
        assert_eq!(km.process_key(key), KeyAction::FlashMessage("Cycle focus -- not yet implemented (use Tab)"));
    }

    #[test]
    fn f7_returns_flash_new_terminal() {
        let mut km = manager();
        let key = KeyEvent::new(KeyCode::F(7), KeyModifiers::NONE);
        assert_eq!(km.process_key(key), KeyAction::FlashMessage("New terminal -- not yet implemented (use Ctrl+Space n)"));
    }

    #[test]
    fn f8_returns_flash_close_tab() {
        let mut km = manager();
        let key = KeyEvent::new(KeyCode::F(8), KeyModifiers::NONE);
        assert_eq!(km.process_key(key), KeyAction::FlashMessage("Close tab -- not yet implemented (use Ctrl+Space w)"));
    }

    #[test]
    fn f9_returns_flash_toggle_terminal_panel() {
        let mut km = manager();
        let key = KeyEvent::new(KeyCode::F(9), KeyModifiers::NONE);
        assert_eq!(km.process_key(key), KeyAction::FlashMessage("Toggle terminal panel -- not yet implemented"));
    }

    #[test]
    fn f10_returns_flash_command_palette() {
        let mut km = manager();
        let key = KeyEvent::new(KeyCode::F(10), KeyModifiers::NONE);
        assert_eq!(km.process_key(key), KeyAction::FlashMessage("Command palette -- not yet implemented (use Ctrl+Space p)"));
    }

    #[test]
    fn f12_returns_flash_zoom_pane() {
        let mut km = manager();
        let key = KeyEvent::new(KeyCode::F(12), KeyModifiers::NONE);
        assert_eq!(km.process_key(key), KeyAction::FlashMessage("Zoom pane -- not yet implemented (use Ctrl+Space z)"));
    }

    #[test]
    fn f11_not_handled_returns_consumed() {
        //  F11 is intentionally absent (terminal emulators use it for fullscreen).
        let mut km = manager();
        let key = KeyEvent::new(KeyCode::F(11), KeyModifiers::NONE);
        assert_eq!(km.process_key(key), KeyAction::Consumed);
    }

    #[test]
    fn fkey_with_modifier_not_intercepted() {
        //  F-key handling only fires with no modifiers; Shift+F1 passes through normally.
        let mut km = manager();
        km.enter_mode(InputMode::PtyPassthrough);
        let key = KeyEvent::new(KeyCode::F(1), KeyModifiers::SHIFT);
        assert_eq!(km.process_key(key), KeyAction::PassToFocused);
    }

    #[test]
    fn fkey_in_prefix_mode_cancels_prefix_and_returns_flash() {
        //  An F-key pressed while in PrefixKey mode should cancel prefix mode and return FlashMessage.
        let mut km = manager();
        km.enter_mode(InputMode::PtyPassthrough);
        km.enter_mode(InputMode::PrefixKey);
        let key = KeyEvent::new(KeyCode::F(1), KeyModifiers::NONE);
        assert_eq!(km.process_key(key), KeyAction::FlashMessage("Help -- not yet implemented"));
        assert_eq!(km.mode, InputMode::PtyPassthrough);
    }
}
