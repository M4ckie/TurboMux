#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    FocusSidebar,
    FocusEditor,
    FocusTerminal,
    NextTab,
    PrevTab,
    CloseTab,
    SplitHorizontal,
    SplitVertical,
    ToggleSidebar,
    ToggleTerminalPanel,
    NewTerminal,
    NextTerminal,
    PrevTerminal,
    ToggleTerminalSplit,
    OpenCommandPalette,
    ZoomPane,
    ClosePaneFocused,
    MoveFocusLeft,
    MoveFocusDown,
    MoveFocusUp,
    MoveFocusRight,
    ResizeLeft,
    ResizeDown,
    ResizeUp,
    ResizeRight,
    CycleStatusBarTheme,
    CycleFocusForward,
    CycleFocusReverse,
    SpawnClaude,
    Quit,
    EnterScrollMode,
    ScrollUp,
    ScrollDown,
    ScrollPageUp,
    ScrollPageDown,
    SearchInPane,
    SearchNext,
    SearchPrev,
    ExitScrollMode,
    OpenFileFinder,
    EnterSelectMode,
    YankSelection,
    ExitSelectMode,
}

impl Command {
    pub fn name(&self) -> &'static str {
        match self {
            Self::FocusSidebar => "focus_sidebar",
            Self::FocusEditor => "focus_editor",
            Self::FocusTerminal => "focus_terminal",
            Self::NextTab => "next_tab",
            Self::PrevTab => "prev_tab",
            Self::CloseTab => "close_tab",
            Self::SplitHorizontal => "split_horizontal",
            Self::SplitVertical => "split_vertical",
            Self::ToggleSidebar => "toggle_sidebar",
            Self::ToggleTerminalPanel => "toggle_terminal_panel",
            Self::NewTerminal => "new_terminal",
            Self::NextTerminal => "next_terminal",
            Self::PrevTerminal => "prev_terminal",
            Self::ToggleTerminalSplit => "toggle_terminal_split",
            Self::OpenCommandPalette => "open_command_palette",
            Self::ZoomPane => "zoom_pane",
            Self::ClosePaneFocused => "close_focused_pane",
            Self::MoveFocusLeft => "move_focus_left",
            Self::MoveFocusDown => "move_focus_down",
            Self::MoveFocusUp => "move_focus_up",
            Self::MoveFocusRight => "move_focus_right",
            Self::ResizeLeft => "resize_left",
            Self::ResizeDown => "resize_down",
            Self::ResizeUp => "resize_up",
            Self::ResizeRight => "resize_right",
            Self::CycleStatusBarTheme => "cycle_status_bar_theme",
            Self::CycleFocusForward => "cycle_focus_forward",
            Self::CycleFocusReverse => "cycle_focus_reverse",
            Self::SpawnClaude => "spawn_claude",
            Self::Quit => "quit",
            Self::EnterScrollMode => "enter_scroll_mode",
            Self::ScrollUp => "scroll_up",
            Self::ScrollDown => "scroll_down",
            Self::ScrollPageUp => "scroll_page_up",
            Self::ScrollPageDown => "scroll_page_down",
            Self::SearchInPane => "search_in_pane",
            Self::SearchNext => "search_next",
            Self::SearchPrev => "search_prev",
            Self::ExitScrollMode => "exit_scroll_mode",
            Self::OpenFileFinder => "open_file_finder",
            Self::EnterSelectMode => "enter_select_mode",
            Self::YankSelection => "yank_selection",
            Self::ExitSelectMode => "exit_select_mode",
        }
    }

    pub fn description(&self) -> &'static str {
        match self {
            Self::FocusSidebar => "Focus the sidebar",
            Self::FocusEditor => "Focus the editor",
            Self::FocusTerminal => "Focus the terminal",
            Self::NextTab => "Switch to next tab",
            Self::PrevTab => "Switch to previous tab",
            Self::CloseTab => "Close current tab",
            Self::SplitHorizontal => "Split editor horizontally",
            Self::SplitVertical => "Split editor vertically",
            Self::ToggleSidebar => "Toggle sidebar visibility",
            Self::ToggleTerminalPanel => "Toggle terminal panel",
            Self::NewTerminal => "Open new terminal",
            Self::NextTerminal => "Switch to next terminal",
            Self::PrevTerminal => "Switch to previous terminal",
            Self::ToggleTerminalSplit => "Toggle terminal split view",
            Self::OpenCommandPalette => "Open command palette",
            Self::ZoomPane => "Zoom current pane",
            Self::ClosePaneFocused => "Close focused pane",
            Self::MoveFocusLeft => "Move focus left",
            Self::MoveFocusDown => "Move focus down",
            Self::MoveFocusUp => "Move focus up",
            Self::MoveFocusRight => "Move focus right",
            Self::ResizeLeft => "Resize pane left",
            Self::ResizeDown => "Resize pane down",
            Self::ResizeUp => "Resize pane up",
            Self::ResizeRight => "Resize pane right",
            Self::CycleStatusBarTheme => "Cycle status bar color scheme",
            Self::CycleFocusForward => "Cycle focus forward",
            Self::CycleFocusReverse => "Cycle focus backward",
            Self::SpawnClaude => "Spawn Claude Code AI assistant",
            Self::Quit => "Quit turbomux",
            Self::EnterScrollMode => "Enter scrollback mode",
            Self::ScrollUp => "Scroll view up one line",
            Self::ScrollDown => "Scroll view down one line",
            Self::ScrollPageUp => "Scroll view up one page",
            Self::ScrollPageDown => "Scroll view down one page",
            Self::SearchInPane => "Search in scrollback",
            Self::SearchNext => "Jump to next search match",
            Self::SearchPrev => "Jump to previous search match",
            Self::ExitScrollMode => "Exit scrollback mode",
            Self::OpenFileFinder => "Fuzzy-search and open a file",
            Self::EnterSelectMode => "Enter visual select mode",
            Self::YankSelection => "Yank selected text to clipboard",
            Self::ExitSelectMode => "Exit visual select mode",
        }
    }

    pub fn all() -> Vec<Command> {
        vec![
            Self::FocusSidebar, Self::FocusEditor, Self::FocusTerminal,
            Self::NextTab, Self::PrevTab, Self::CloseTab,
            Self::SplitHorizontal, Self::SplitVertical,
            Self::ToggleSidebar, Self::ToggleTerminalPanel,
            Self::NewTerminal, Self::NextTerminal, Self::PrevTerminal,
            Self::ToggleTerminalSplit, Self::OpenCommandPalette,
            Self::ZoomPane, Self::ClosePaneFocused,
            Self::MoveFocusLeft, Self::MoveFocusDown, Self::MoveFocusUp, Self::MoveFocusRight,
            Self::ResizeLeft, Self::ResizeDown, Self::ResizeUp, Self::ResizeRight,
            Self::CycleStatusBarTheme, Self::CycleFocusForward, Self::CycleFocusReverse,
            Self::SpawnClaude, Self::Quit,
            Self::EnterScrollMode, Self::ScrollUp, Self::ScrollDown,
            Self::ScrollPageUp, Self::ScrollPageDown,
            Self::SearchInPane, Self::SearchNext, Self::SearchPrev,
            Self::ExitScrollMode,
            Self::OpenFileFinder,
            Self::EnterSelectMode, Self::YankSelection, Self::ExitSelectMode,
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn all_returns_27_variants() {
        //  Command::all() must enumerate every variant — currently 43 (includes scroll/search commands + file finder + select mode).
        assert_eq!(Command::all().len(), 43);
    }

    #[test]
    fn every_variant_has_non_empty_name() {
        //  name() must return a non-empty string for every command variant.
        for cmd in Command::all() {
            assert!(
                !cmd.name().is_empty(),
                "{:?}.name() returned an empty string",
                cmd
            );
        }
    }

    #[test]
    fn every_variant_has_non_empty_description() {
        //  description() must return a non-empty string for every command variant.
        for cmd in Command::all() {
            assert!(
                !cmd.description().is_empty(),
                "{:?}.description() returned an empty string",
                cmd
            );
        }
    }

    #[test]
    fn all_names_are_unique() {
        //  No two command variants may share the same name string.
        let names: Vec<&str> = Command::all().iter().map(|c| c.name()).collect();
        let unique: HashSet<&str> = names.iter().copied().collect();
        assert_eq!(
            names.len(),
            unique.len(),
            "duplicate name found among command variants"
        );
    }

    #[test]
    fn all_descriptions_are_unique() {
        //  No two command variants may share the same description string.
        let descs: Vec<&str> = Command::all().iter().map(|c| c.description()).collect();
        let unique: HashSet<&str> = descs.iter().copied().collect();
        assert_eq!(
            descs.len(),
            unique.len(),
            "duplicate description found among command variants"
        );
    }
}
