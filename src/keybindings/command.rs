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
    Quit,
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
            Self::Quit => "quit",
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
            Self::Quit => "Quit turbomux",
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
            Self::Quit,
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn all_returns_26_variants() {
        //  Command::all() must enumerate every variant — currently 26.
        assert_eq!(Command::all().len(), 26);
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
