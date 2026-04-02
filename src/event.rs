use crossterm::event::{KeyEvent, MouseEvent};

pub type PaneId = u32;

#[derive(Debug)]
#[allow(dead_code)]
pub enum AppEvent {
    Key(KeyEvent),
    Mouse(MouseEvent),
    Resize(u16, u16),
    Tick,
    PtyOutput { pane_id: PaneId, data: Vec<u8> },
    PtyExit { pane_id: PaneId },
    ClaudeStatus { pane_id: crate::pty::PaneId, metrics: crate::claude::ClaudeMetrics },
    ClaudeHook { pane_id: PaneId, event_type: String, payload: serde_json::Value },
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};

    #[test]
    fn app_event_key_variant_constructs() {
        // AppEvent::Key must be constructible and debug-printable.
        let key = KeyEvent::new(KeyCode::Char('q'), KeyModifiers::NONE);
        let event = AppEvent::Key(key);
        // If this compiles and runs the variant exists with the right shape.
        let s = format!("{:?}", event);
        assert!(s.contains("Key"));
    }

    #[test]
    fn app_event_mouse_variant_constructs() {
        // AppEvent::Mouse must be constructible and debug-printable.
        let mouse = MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: 10,
            row: 5,
            modifiers: KeyModifiers::NONE,
        };
        let event = AppEvent::Mouse(mouse);
        let s = format!("{:?}", event);
        assert!(s.contains("Mouse"));
    }

    #[test]
    fn app_event_resize_variant_constructs() {
        // AppEvent::Resize must carry two u16 dimensions.
        let event = AppEvent::Resize(80, 24);
        let s = format!("{:?}", event);
        assert!(s.contains("Resize"));
    }

    #[test]
    fn app_event_tick_variant_constructs() {
        // AppEvent::Tick must be constructible with no payload.
        let event = AppEvent::Tick;
        let s = format!("{:?}", event);
        assert!(s.contains("Tick"));
    }

    #[test]
    fn app_event_pty_output_variant_constructs() {
        // AppEvent::PtyOutput must carry a pane_id and a byte buffer.
        let event = AppEvent::PtyOutput { pane_id: 1, data: vec![0x1b, b'['] };
        let s = format!("{:?}", event);
        assert!(s.contains("PtyOutput"));
    }

    #[test]
    fn app_event_pty_exit_variant_constructs() {
        // AppEvent::PtyExit must carry the pane_id of the exited pane.
        let event = AppEvent::PtyExit { pane_id: 42 };
        let s = format!("{:?}", event);
        assert!(s.contains("PtyExit"));
    }
}
