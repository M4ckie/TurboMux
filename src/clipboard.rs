use std::io::Write;
use std::process::Command;

/// Which backend is backing the clipboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipboardBackend {
    Xclip,
    Xsel,
    WlCopy,
    Pbcopy,
    /// No external tool found; text is held in process memory only.
    Internal,
}

pub struct Clipboard {
    pub backend: ClipboardBackend,
    internal: String,
}

impl Clipboard {
    pub fn new() -> Self {
        let backend = detect_backend();
        Self {
            backend,
            internal: String::new(),
        }
    }

    /// Copy text to clipboard using the detected backend.
    pub fn copy(&mut self, text: &str) {
        self.internal = text.to_string();
        match self.backend {
            ClipboardBackend::Xclip => {
                let _ = pipe_to_cmd("xclip", &["-selection", "clipboard"], text);
            }
            ClipboardBackend::Xsel => {
                let _ = pipe_to_cmd("xsel", &["--clipboard", "--input"], text);
            }
            ClipboardBackend::WlCopy => {
                let _ = pipe_to_cmd("wl-copy", &[], text);
            }
            ClipboardBackend::Pbcopy => {
                let _ = pipe_to_cmd("pbcopy", &[], text);
            }
            ClipboardBackend::Internal => {
                // held in self.internal already
            }
        }
    }

    /// Copy text and emit OSC 52 to stdout when backend is Internal.
    ///
    /// OSC 52 format: `ESC ] 52 ; c ; <base64> BEL`
    /// Capped at 100 KB of base64 payload; if larger, OSC 52 is skipped but the
    /// internal copy still succeeds.
    pub fn copy_with_osc52(&mut self, text: &str) {
        self.copy(text);
        if self.backend == ClipboardBackend::Internal {
            let encoded = base64_encode(text.as_bytes());
            const MAX_BYTES: usize = 100 * 1024; // 100 KB
            if encoded.len() <= MAX_BYTES {
                let osc = format!("\x1b]52;c;{}\x07", encoded);
                let stdout = std::io::stdout();
                let mut handle = stdout.lock();
                let _ = handle.write_all(osc.as_bytes());
                let _ = handle.flush();
            }
            // If oversized: skip OSC 52, internal copy already done above.
        }
    }

    /// Return the internally-stored clipboard text (always updated by copy()).
    #[allow(dead_code)]
    pub fn paste(&self) -> &str {
        &self.internal
    }
}

fn detect_backend() -> ClipboardBackend {
    if cmd_exists("xclip") {
        ClipboardBackend::Xclip
    } else if cmd_exists("xsel") {
        ClipboardBackend::Xsel
    } else if cmd_exists("wl-copy") {
        ClipboardBackend::WlCopy
    } else if cmd_exists("pbcopy") {
        ClipboardBackend::Pbcopy
    } else {
        ClipboardBackend::Internal
    }
}

fn cmd_exists(name: &str) -> bool {
    Command::new("which")
        .arg(name)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn pipe_to_cmd(program: &str, args: &[&str], input: &str) -> std::io::Result<()> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(std::process::Stdio::piped())
        .spawn()?;
    if let Some(stdin) = child.stdin.as_mut() {
        stdin.write_all(input.as_bytes())?;
    }
    child.wait()?;
    Ok(())
}

/// Inline base64 encoder — no external dependency.
fn base64_encode(data: &[u8]) -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    let mut i = 0;
    while i + 2 < data.len() {
        let b0 = data[i] as usize;
        let b1 = data[i + 1] as usize;
        let b2 = data[i + 2] as usize;
        out.push(ALPHABET[b0 >> 2] as char);
        out.push(ALPHABET[((b0 & 0x03) << 4) | (b1 >> 4)] as char);
        out.push(ALPHABET[((b1 & 0x0f) << 2) | (b2 >> 6)] as char);
        out.push(ALPHABET[b2 & 0x3f] as char);
        i += 3;
    }
    let rem = data.len() - i;
    if rem == 1 {
        let b0 = data[i] as usize;
        out.push(ALPHABET[b0 >> 2] as char);
        out.push(ALPHABET[(b0 & 0x03) << 4] as char);
        out.push('=');
        out.push('=');
    } else if rem == 2 {
        let b0 = data[i] as usize;
        let b1 = data[i + 1] as usize;
        out.push(ALPHABET[b0 >> 2] as char);
        out.push(ALPHABET[((b0 & 0x03) << 4) | (b1 >> 4)] as char);
        out.push(ALPHABET[(b1 & 0x0f) << 2] as char);
        out.push('=');
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── base64_encode ────────────────────────────────────────────────────────
    #[test]
    fn base64_empty() {
        assert_eq!(base64_encode(b""), "");
    }

    #[test]
    fn base64_single_byte() {
        // 'M' = 0x4D => 010011 01 => "TQ=="
        assert_eq!(base64_encode(b"M"), "TQ==");
    }

    #[test]
    fn base64_two_bytes() {
        // "Ma" = 0x4D 0x61 => "TWE="
        assert_eq!(base64_encode(b"Ma"), "TWE=");
    }

    #[test]
    fn base64_three_bytes_exact() {
        // "Man" is the canonical test vector => "TWFu"
        assert_eq!(base64_encode(b"Man"), "TWFu");
    }

    #[test]
    fn base64_hello() {
        assert_eq!(base64_encode(b"hello"), "aGVsbG8=");
    }

    #[test]
    fn base64_hello_world() {
        assert_eq!(base64_encode(b"Hello, World!"), "SGVsbG8sIFdvcmxkIQ==");
    }

    // ── Clipboard::new ────────────────────────────────────────────────────────
    #[test]
    fn clipboard_new_smoke() {
        // Just check it constructs without panic and internal buffer is empty.
        let cb = Clipboard::new();
        assert_eq!(cb.paste(), "");
    }

    // ── copy / paste roundtrip ────────────────────────────────────────────────
    #[test]
    fn copy_paste_roundtrip_internal() {
        let mut cb = Clipboard {
            backend: ClipboardBackend::Internal,
            internal: String::new(),
        };
        cb.copy("hello");
        assert_eq!(cb.paste(), "hello");
    }

    #[test]
    fn copy_overwrites_previous_internal() {
        let mut cb = Clipboard {
            backend: ClipboardBackend::Internal,
            internal: String::new(),
        };
        cb.copy("first");
        cb.copy("second");
        assert_eq!(cb.paste(), "second");
    }

    // ── copy_with_osc52 ───────────────────────────────────────────────────────
    #[test]
    fn copy_with_osc52_updates_internal() {
        let mut cb = Clipboard {
            backend: ClipboardBackend::Internal,
            internal: String::new(),
        };
        cb.copy_with_osc52("test text");
        assert_eq!(cb.paste(), "test text");
    }

    #[test]
    fn copy_with_osc52_oversized_still_copies_internal() {
        let mut cb = Clipboard {
            backend: ClipboardBackend::Internal,
            internal: String::new(),
        };
        // 100 KB base64 limit. A base64 string for N bytes is ceil(N/3)*4.
        // To exceed 100 KB base64, we need raw bytes > 75 KB.
        let big = "x".repeat(80_000);
        cb.copy_with_osc52(&big);
        // Internal copy must succeed even when OSC 52 is skipped.
        assert_eq!(cb.paste(), big);
    }

    #[test]
    fn copy_with_osc52_non_internal_backend_no_panic() {
        // With a non-internal backend the OSC 52 path is skipped entirely.
        // The binary may not be present; we just confirm it doesn't panic.
        let mut cb = Clipboard {
            backend: ClipboardBackend::Xclip,
            internal: String::new(),
        };
        // pipe_to_cmd will fail silently if xclip isn't installed — that's fine.
        cb.copy_with_osc52("text");
        assert_eq!(cb.paste(), "text");
    }
}
