# Turbomux Bug List

## BUG-001: App freezes after closing editor file with :q (CRITICAL)

**Status:** Open
**Reported:** 2026-03-27
**Severity:** Critical — app becomes unresponsive

**Symptoms:** After closing a file in the editor (e.g., `:q` in neovim), turbomux stops responding to all keyboard input. No pane switching, no navigation, nothing works. Ctrl+Shift global shortcuts still work but users don't know that.

**Root cause:** `PtyExit` handler in `app.rs:104-120` removes the editor tab but does not transition `InputMode` from `PtyPassthrough` to `Normal`. With `active_pane_id() == None`, keys hit the `PassToFocused` path, find no pane, and are silently consumed.

**Fix:** After closing an editor tab, check if `active_pane_id()` is `None` and switch mode to `Normal`. Also consider switching focus to sidebar or terminal if no editor tabs remain.

## BUG-002: Ctrl+Shift+N intercepted by terminal emulator

**Status:** Open (design issue)
**Reported:** 2026-03-27
**Severity:** Medium — new terminal shortcut doesn't work

**Symptoms:** Pressing Ctrl+Shift+N opens a new window in the terminal emulator (GNOME Terminal, Konsole, iTerm2, etc.) instead of creating a new terminal inside turbomux.

**Root cause:** Terminal emulators intercept Ctrl+Shift+N before it reaches the application. This is not a code bug — it's a keybinding design problem.

**Workaround:** Use Ctrl+Space n (prefix key) to create a new terminal.
**Planned fix:** F7 shortcut (currently stubbed), or a single-modifier Ctrl+key binding TBD.
