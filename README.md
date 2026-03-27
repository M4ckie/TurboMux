# TurboMux

A VS Code-like terminal multiplexer built in Rust. SSH into a machine, launch TurboMux, and get a file explorer, tabbed editor panes, and integrated terminals -- all in a single terminal window.

```
+--------------------------------------------------+
|  [Tab1] [Tab2] [Tab3]                    [=]     |  Tab bar
+----------+---------------------------------------+
|          |                                       |
|  Files   |   Editor Pane (neovim/helix via PTY)  |
|  > src/  |                                       |
|    main  |                                       |
|    lib   |                                       |
|  > docs/ |                                       |
|          |                                       |
+----------+---------------------------------------+
|  Terminal 1  |  Terminal 2                       |  Bottom panel
|  $ cargo run |  $ git status                     |
+--------------------------------------------------+
```

## Why TurboMux?

I like VS Code but I'm more comfortable in tmux or a terminal window. I wanted something that split the difference between VS Code and a terminal experience.

## How It Works

TurboMux is an **orchestrator** -- it doesn't reinvent the editor or the shell. It wraps your existing tools (neovim, helix, bash, zsh) via PTY subprocesses and provides the chrome: layout, tabs, splits, file explorer, and keybindings. Your editor runs inside TurboMux the same way it runs standalone, with full syntax highlighting, cursor movement, and plugin support.

```
Main Thread (ratatui render loop)
  |
  +-- EventHandler: crossterm input + PTY output merged into one stream
  +-- App state machine: focus, mode, layout, dispatch
  |
  +-- PtyManager: spawns processes, each with a dedicated reader thread
       +-- Reader threads push output via lock-free crossbeam channels
       +-- Main thread writes input to PTY master (non-blocking)
```

## Features

- **File explorer sidebar** with tree navigation (vim keys + WASD)
- **Tabbed editor panes** wrapping `$EDITOR` (neovim, helix, vim) via PTY
- **Integrated terminal panel** with multiple tabs and horizontal splits
- **Split editor views** (horizontal and vertical)
- **Command palette** with fuzzy-ish substring filtering (26 commands)
- **Prefix key system** (`Ctrl+Space` then a letter) for fast pane management
- **Zoom pane** to temporarily fullscreen any pane
- **Resize panes** with keyboard shortcuts
- **202 tests** (unit + integration)
- **ASCII-safe rendering** -- no Nerd Font dependency, works over SSH

## Installation

```bash
git clone https://github.com/M4ckie/TurboMux.git
cd TurboMux
cargo build --release
./target/release/turbomux
```

### Requirements

- Rust 1.70+ (2021 edition)
- A terminal emulator with 256-color support
- An editor accessible via `$EDITOR` or `$VISUAL` (defaults to vim)

## Usage

```bash
# Run from any directory
turbomux

# Or run from a specific project directory
cd ~/my-project && turbomux
```

TurboMux opens with the file explorer showing the current directory. From there:

1. **Navigate files** with `W`/`S` (or `j`/`k`), press `D` or `Enter` to open a file in your `$EDITOR`
2. **Open a terminal** with `Ctrl+Shift+N` or `Ctrl+Space n`
3. **Switch between panels** with `Tab` or `Ctrl+Space h/j/k/l`
4. **Toggle sidebar** with `Ctrl+Space b`
5. **Open command palette** with `Ctrl+Shift+P` to see all available commands
6. **Quit** with `q` (when not inside an editor/terminal) or `Ctrl+Space q`

Set your preferred editor:
```bash
export EDITOR=nvim    # or helix, vim, etc.
turbomux
```

## Keybindings

### Global Shortcuts (work in any mode)

| Key | Action |
|-----|--------|
| `Ctrl+Shift+E` | Focus file explorer |
| `Ctrl+Shift+P` | Open command palette |
| `Ctrl+Shift+N` | New terminal |
| `Ctrl+Shift+W` | Close current tab |
| `` Ctrl+Shift+` `` | Toggle terminal panel |

### Prefix Key (`Ctrl+Space`, then...)

| Key | Action |
|-----|--------|
| `h/j/k/l` | Move focus left/down/up/right |
| `H/J/K/L` | Resize pane left/down/up/right |
| `z` | Zoom (fullscreen) current pane |
| `x` | Close current pane |
| `n` | New terminal |
| `b` | Toggle sidebar |
| `t` | Toggle terminal panel |
| `p` | Command palette |
| `q` | Quit |

### File Explorer (sidebar focused)

| Key | Action |
|-----|--------|
| `W` / `k` / `Up` | Move up |
| `S` / `j` / `Down` | Move down |
| `D` / `l` / `Enter` | Expand dir / open file |
| `A` / `h` / `Left` | Collapse dir / go to parent |
| `Space` | Toggle expand/collapse (dirs only) |

### Other

| Key | Action |
|-----|--------|
| `Tab` | Cycle focus between panels |
| `q` | Quit (in Normal mode) |
| `F1`-`F12` | Stubbed for future features |

## Tech Stack

| Crate | Role |
|-------|------|
| [ratatui](https://github.com/ratatui/ratatui) 0.30 | TUI framework, layouts, widgets |
| [crossterm](https://github.com/crossterm-rs/crossterm) 0.28 | Terminal backend, raw mode, input |
| [portable-pty](https://github.com/wez/wezterm/tree/main/pty) 0.9 | PTY process spawning and control |
| [tokio](https://github.com/tokio-rs/tokio) 1 | Async runtime |
| [vte](https://github.com/alacritty/vte) 0.13 | VT100/ANSI escape sequence parser |
| [crossbeam-channel](https://github.com/crossbeam-rs/crossbeam) 0.5 | Lock-free MPSC channels |

## Project Structure

```
src/
  main.rs              # Entry point, terminal setup, event loop
  app.rs               # App state machine, event dispatch, rendering
  event.rs             # AppEvent enum
  event_handler.rs     # Merges crossterm + PTY events
  config.rs            # Editor detection ($EDITOR/$VISUAL)
  lib.rs               # Library shim for integration tests
  layout/
    mod.rs             # LayoutState, compute_regions(), resize
    tab_bar.rs         # Tab bar widget
    sidebar.rs         # Sidebar container
    editor_area.rs     # Editor area with split tree
    bottom_panel.rs    # Terminal panel container
  file_explorer/
    mod.rs             # File tree model, navigation
    widget.rs          # File tree rendering
  pty/
    mod.rs             # PtyManager: spawn, read, write, resize
    pane.rs            # PtyPane: buffer + writer + render
    buffer.rs          # TerminalBuffer: grid, scrollback, VTE parser
    keys.rs            # KeyEvent to byte sequence conversion
  editor/
    mod.rs             # EditorManager: tabs, split tree
  terminal_panel/
    mod.rs             # Terminal tabs, splits
  keybindings/
    mod.rs             # InputMode, KeybindingManager, prefix keys
    command.rs         # Command enum (26 actions)
    palette.rs         # Command palette UI
tests/
  integration_phase8.rs  # Integration tests for WASD nav + F-key stubs
```

## Inspirations and Acknowledgements

TurboMux stands on the shoulders of several tools and projects:

- **[VS Code](https://code.visualstudio.com/)** -- The layout model (sidebar, tabbed editors, bottom terminal panel) and command palette concept are directly inspired by VS Code's UI.

- **[Vim](https://www.vim.org/) / [Neovim](https://neovim.io/)** -- `hjkl` navigation in the file explorer, modal input (Normal vs Passthrough), and the prefix key system (`Ctrl+Space` as a leader key) draw from vim's philosophy. TurboMux wraps neovim/helix rather than reimplementing an editor.

- **[tmux](https://github.com/tmux/tmux)** -- The prefix key concept (`Ctrl+Space` then a letter, similar to tmux's `Ctrl+b`) and pane management (splits, zoom, resize) are inspired by tmux. TurboMux aims to be a more opinionated, IDE-like alternative.

- **[Zellij](https://github.com/zellij-org/zellij)** -- The idea of a modern, user-friendly terminal multiplexer with discoverable keybindings. Zellij's approach to making multiplexing accessible influenced the WASD navigation and F-key bindings.

- **[ccstatusline](https://github.com/sirmalloc/ccstatusline)** -- A 38+ widget statusline system for Claude Code. The planned TurboMux status bar (Phase 9) draws from ccstatusline's widget architecture for displaying git branch, context usage, active crew member, and session info. ASCII-safe rendering approach inspired by ccstatusline's SSH-friendly design.

- **[Helix](https://helix-editor.com/)** -- An alternative editor TurboMux can wrap. Helix's "selection-first" philosophy influenced the Space-to-toggle behavior in the file explorer.

- **[WezTerm](https://wezfurlong.org/wezterm/)** -- TurboMux uses WezTerm's `portable-pty` crate for cross-platform PTY management. WezTerm's approach to terminal emulation informed the VTE parsing strategy.

- **[Alacritty](https://alacritty.org/)** -- TurboMux uses Alacritty's `vte` crate for ANSI escape sequence parsing, the same parser that powers Alacritty's terminal rendering.

## Design Decisions

- **Orchestrator, not monolith.** TurboMux wraps existing tools via PTY rather than building an editor from scratch. This gets to MVP fast and lets users keep their existing editor configs.

- **ASCII-safe by default.** No Nerd Font icons, no fancy Unicode box drawing that breaks over SSH. Plain text labels and simple progress bars (`[████░░]`). Optional rich rendering can come later.

- **Home-row friendly.** WASD navigation alongside vim keys. Single-modifier shortcuts where possible. Common tasks should not require leaving the home position.

- **Prefix key over chords.** `Ctrl+Space` then a letter is easier to type and more discoverable than three-key chords like `Ctrl+Shift+K`.

## Known Issues

See [BUGS.md](BUGS.md) for the full list.

## License

MIT
