# Turbomux Bug List

## BUG-001: App freezes after closing editor file with :q (CRITICAL)

**Status:** Fixed (2026-04-01)
**Reported:** 2026-03-27
**Severity:** Critical — app becomes unresponsive

**Symptoms:** After closing a file in the editor (e.g., `:q` in neovim), turbomux stops responding to all keyboard input. No pane switching, no navigation, nothing works.

**Root cause:** `PtyExit` handler in `app.rs` removed the editor tab but did not transition `InputMode` from `PtyPassthrough` to `Normal`. With `active_pane_id() == None`, keys hit the `PassToFocused` path, found no pane, and were silently consumed.

**Fix applied in `src/app.rs`:**
- Extracted `recover_focus()` method with priority fallback: Terminal (if visible + has panes) -> Sidebar (if visible) -> Normal mode.
- PtyExit handlers, CloseTab command, and PassToFocused all call `recover_focus()` when the focused pane is gone.

## BUG-002: Ctrl+Shift+N intercepted by terminal emulator

**Status:** Fixed
**Reported:** 2026-03-27
**Severity:** Medium — new terminal shortcut doesn't work

**Fix:** Removed all Ctrl+Shift global shortcuts. All commands now go through the Ctrl+Space prefix key system, which is not intercepted by terminal emulators.
