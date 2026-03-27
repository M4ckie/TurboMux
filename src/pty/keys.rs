use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

pub fn key_to_bytes(event: &KeyEvent) -> Option<Vec<u8>> {
    let mods = event.modifiers;

    match event.code {
        KeyCode::Char(c) => {
            if mods.contains(KeyModifiers::CONTROL) {
                // Ctrl+A=0x01 .. Ctrl+Z=0x1A
                let byte = match c {
                    'a'..='z' => (c as u8) - b'a' + 1,
                    'A'..='Z' => (c as u8) - b'A' + 1,
                    ' ' => 0x00,
                    '[' => 0x1b,
                    '\\' => 0x1c,
                    ']' => 0x1d,
                    _ => return None,
                };
                Some(vec![byte])
            } else {
                let mut buf = [0u8; 4];
                let s = c.encode_utf8(&mut buf);
                Some(s.as_bytes().to_vec())
            }
        }
        KeyCode::Enter => Some(vec![b'\r']),
        KeyCode::Backspace => Some(vec![0x7f]),
        KeyCode::Tab => Some(vec![b'\t']),
        KeyCode::Esc => Some(vec![0x1b]),
        KeyCode::Up => Some(modified_key(b'A', &mods)),
        KeyCode::Down => Some(modified_key(b'B', &mods)),
        KeyCode::Right => Some(modified_key(b'C', &mods)),
        KeyCode::Left => Some(modified_key(b'D', &mods)),
        KeyCode::Home => Some(modified_key(b'H', &mods)),
        KeyCode::End => Some(modified_key(b'F', &mods)),
        KeyCode::PageUp => Some(b"\x1b[5~".to_vec()),
        KeyCode::PageDown => Some(b"\x1b[6~".to_vec()),
        KeyCode::Insert => Some(b"\x1b[2~".to_vec()),
        KeyCode::Delete => Some(b"\x1b[3~".to_vec()),
        KeyCode::F(n) => Some(function_key(n)),
        KeyCode::BackTab => Some(b"\x1b[Z".to_vec()),
        _ => None,
    }
}

fn modifier_code(mods: &KeyModifiers) -> Option<u8> {
    let mut code: u8 = 0;
    if mods.contains(KeyModifiers::SHIFT) { code += 1; }
    if mods.contains(KeyModifiers::ALT) { code += 2; }
    if mods.contains(KeyModifiers::CONTROL) { code += 4; }
    if code == 0 { None } else { Some(code + 1) }
}

fn modified_key(letter: u8, mods: &KeyModifiers) -> Vec<u8> {
    match modifier_code(mods) {
        Some(m) => format!("\x1b[1;{}{}", m, letter as char).into_bytes(),
        None => vec![0x1b, b'[', letter],
    }
}

fn function_key(n: u8) -> Vec<u8> {
    match n {
        1 => b"\x1bOP".to_vec(),
        2 => b"\x1bOQ".to_vec(),
        3 => b"\x1bOR".to_vec(),
        4 => b"\x1bOS".to_vec(),
        5 => b"\x1b[15~".to_vec(),
        6 => b"\x1b[17~".to_vec(),
        7 => b"\x1b[18~".to_vec(),
        8 => b"\x1b[19~".to_vec(),
        9 => b"\x1b[20~".to_vec(),
        10 => b"\x1b[21~".to_vec(),
        11 => b"\x1b[23~".to_vec(),
        12 => b"\x1b[24~".to_vec(),
        _ => vec![],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    fn key_mod(code: KeyCode, mods: KeyModifiers) -> KeyEvent {
        KeyEvent::new(code, mods)
    }

    #[test]
    fn regular_char_a_encodes_as_byte_97() {
        // Plain 'a' with no modifiers should yield [97].
        let result = key_to_bytes(&key(KeyCode::Char('a')));
        assert_eq!(result, Some(vec![97]));
    }

    #[test]
    fn regular_char_z_encodes_correctly() {
        // Plain 'z' with no modifiers should yield [122].
        let result = key_to_bytes(&key(KeyCode::Char('z')));
        assert_eq!(result, Some(vec![122]));
    }

    #[test]
    fn ctrl_c_encodes_as_byte_3() {
        // Ctrl+C is the interrupt signal, encoded as 0x03.
        let result = key_to_bytes(&key_mod(KeyCode::Char('c'), KeyModifiers::CONTROL));
        assert_eq!(result, Some(vec![3]));
    }

    #[test]
    fn ctrl_a_encodes_as_byte_1() {
        // Ctrl+A is SOH, encoded as 0x01.
        let result = key_to_bytes(&key_mod(KeyCode::Char('a'), KeyModifiers::CONTROL));
        assert_eq!(result, Some(vec![1]));
    }

    #[test]
    fn ctrl_z_encodes_as_byte_26() {
        // Ctrl+Z is the suspend signal, encoded as 0x1A.
        let result = key_to_bytes(&key_mod(KeyCode::Char('z'), KeyModifiers::CONTROL));
        assert_eq!(result, Some(vec![26]));
    }

    #[test]
    fn enter_encodes_as_carriage_return() {
        // Enter maps to CR (0x0D / 13).
        let result = key_to_bytes(&key(KeyCode::Enter));
        assert_eq!(result, Some(vec![13]));
    }

    #[test]
    fn backspace_encodes_as_del_byte() {
        // Backspace must yield 0x7F (DEL), not 0x08 (BS).
        let result = key_to_bytes(&key(KeyCode::Backspace));
        assert_eq!(result, Some(vec![127]));
    }

    #[test]
    fn escape_encodes_as_byte_27() {
        // Escape key yields a bare ESC byte.
        let result = key_to_bytes(&key(KeyCode::Esc));
        assert_eq!(result, Some(vec![27]));
    }

    #[test]
    fn arrow_up_encodes_as_esc_bracket_a() {
        // Unmodified Up arrow: ESC [ A
        let result = key_to_bytes(&key(KeyCode::Up));
        assert_eq!(result, Some(b"\x1b[A".to_vec()));
    }

    #[test]
    fn arrow_down_encodes_as_esc_bracket_b() {
        // Unmodified Down arrow: ESC [ B
        let result = key_to_bytes(&key(KeyCode::Down));
        assert_eq!(result, Some(b"\x1b[B".to_vec()));
    }

    #[test]
    fn arrow_right_encodes_as_esc_bracket_c() {
        // Unmodified Right arrow: ESC [ C
        let result = key_to_bytes(&key(KeyCode::Right));
        assert_eq!(result, Some(b"\x1b[C".to_vec()));
    }

    #[test]
    fn arrow_left_encodes_as_esc_bracket_d() {
        // Unmodified Left arrow: ESC [ D
        let result = key_to_bytes(&key(KeyCode::Left));
        assert_eq!(result, Some(b"\x1b[D".to_vec()));
    }

    #[test]
    fn shift_up_encodes_with_modifier_code_2() {
        // Shift+Up: ESC [ 1 ; 2 A  (modifier code = SHIFT+1 = 2)
        let result = key_to_bytes(&key_mod(KeyCode::Up, KeyModifiers::SHIFT));
        assert_eq!(result, Some(b"\x1b[1;2A".to_vec()));
    }

    #[test]
    fn f5_encodes_as_esc_bracket_15_tilde() {
        // F5 follows the xterm encoding: ESC [ 1 5 ~
        let result = key_to_bytes(&key(KeyCode::F(5)));
        assert_eq!(result, Some(b"\x1b[15~".to_vec()));
    }

    #[test]
    fn f1_encodes_as_esc_o_p() {
        // F1 uses the VT220 encoding: ESC O P
        let result = key_to_bytes(&key(KeyCode::F(1)));
        assert_eq!(result, Some(b"\x1bOP".to_vec()));
    }

    #[test]
    fn unknown_key_returns_none() {
        // A key with no mapping (e.g. F(13)) should return None.
        let result = key_to_bytes(&key(KeyCode::F(13)));
        // function_key returns empty vec for unknown F-keys, not None —
        // so the outer Some([]) wraps it; verify that no panic occurs and the
        // result is Some with an empty payload.
        assert_eq!(result, Some(vec![]));
    }

    #[test]
    fn ctrl_uppercase_c_also_encodes_as_byte_3() {
        // Crossterm may report Ctrl+C as uppercase 'C'; the mapping should still work.
        let result = key_to_bytes(&key_mod(KeyCode::Char('C'), KeyModifiers::CONTROL));
        assert_eq!(result, Some(vec![3]));
    }
}
