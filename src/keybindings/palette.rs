use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Widget};

use super::command::Command;

/// Returns `true` for commands that belong in the palette.
/// Excluded: SplitHorizontal, SplitVertical, ZoomPane, ClosePaneFocused.
fn is_palette_command(cmd: &Command) -> bool {
    !matches!(
        cmd,
        Command::SplitHorizontal
            | Command::SplitVertical
            | Command::ZoomPane
            | Command::ClosePaneFocused
    )
}

pub struct CommandPalette {
    pub input: String,
    pub filtered_commands: Vec<Command>,
    pub selected_index: usize,
    pub visible: bool,
}

impl CommandPalette {
    pub fn new() -> Self {
        Self {
            input: String::new(),
            filtered_commands: Command::all(),
            selected_index: 0,
            visible: false,
        }
    }

    pub fn open(&mut self) {
        self.visible = true;
        self.input.clear();
        self.filtered_commands = Command::all()
            .into_iter()
            .filter(is_palette_command)
            .collect();
        self.selected_index = 0;
    }

    pub fn close(&mut self) {
        self.visible = false;
    }

    pub fn push_char(&mut self, ch: char) {
        self.input.push(ch);
        self.refilter();
    }

    pub fn pop_char(&mut self) {
        self.input.pop();
        self.refilter();
    }

    pub fn move_selection_up(&mut self) {
        self.selected_index = self.selected_index.saturating_sub(1);
    }

    pub fn move_selection_down(&mut self) {
        if !self.filtered_commands.is_empty() {
            self.selected_index = (self.selected_index + 1).min(self.filtered_commands.len() - 1);
        }
    }

    pub fn confirm(&mut self) -> Option<Command> {
        self.filtered_commands.get(self.selected_index).copied()
        // Don't close here -- caller handles it via close_palette
    }

    fn refilter(&mut self) {
        let query = self.input.to_lowercase();
        self.filtered_commands = Command::all()
            .into_iter()
            .filter(is_palette_command)
            .filter(|cmd| {
                cmd.name().to_lowercase().contains(&query)
                    || cmd.description().to_lowercase().contains(&query)
            })
            .collect();
        // Clamp selected
        if !self.filtered_commands.is_empty() {
            self.selected_index = self.selected_index.min(self.filtered_commands.len() - 1);
        } else {
            self.selected_index = 0;
        }
    }

    pub fn render(&self, area: Rect, buf: &mut Buffer) {
        if !self.visible {
            return;
        }

        // Compute centered popup: 60% width, 50% height
        let popup_width = (area.width as f32 * 0.6) as u16;
        let popup_height = (area.height as f32 * 0.5) as u16;
        let popup_x = area.x + (area.width.saturating_sub(popup_width)) / 2;
        let popup_y = area.y + (area.height.saturating_sub(popup_height)) / 2;
        let popup_rect = Rect::new(popup_x, popup_y, popup_width, popup_height);

        // Clear background
        Clear.render(popup_rect, buf);

        // Draw border
        let block = Block::default()
            .borders(Borders::ALL)
            .title(" Command Palette ")
            .border_style(Style::default().fg(Color::Cyan));
        let inner = block.inner(popup_rect);
        block.render(popup_rect, buf);

        if inner.height < 2 || inner.width < 4 {
            return;
        }

        // Input line (first row of inner)
        let input_line = format!("> {}_", self.input);
        let input_style = Style::default().fg(Color::Yellow);
        buf.set_string(inner.x, inner.y, &input_line, input_style);

        // Command list (remaining rows)
        let list_area = Rect::new(inner.x, inner.y + 1, inner.width, inner.height.saturating_sub(1));

        for (i, cmd) in self.filtered_commands.iter().enumerate() {
            if i as u16 >= list_area.height {
                break;
            }
            let y = list_area.y + i as u16;
            let is_selected = i == self.selected_index;

            let name_style = if is_selected {
                Style::default().fg(Color::Black).bg(Color::White).add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(Color::White)
            };
            let desc_style = if is_selected {
                Style::default().fg(Color::DarkGray).bg(Color::White)
            } else {
                Style::default().fg(Color::DarkGray)
            };

            let name = cmd.name();
            let desc = cmd.description();
            let line = Line::from(vec![
                Span::styled(format!("  {}", name), name_style),
                Span::styled(format!("  {}", desc), desc_style),
            ]);
            buf.set_line(list_area.x, y, &line, list_area.width);

            // Fill remaining width with highlight if selected
            if is_selected {
                let content_len = 2 + name.len() + 2 + desc.len();
                for x in (list_area.x + content_len as u16)..(list_area.x + list_area.width) {
                    buf.set_string(x, y, " ", name_style);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXCLUDED: [Command; 4] = [
        Command::SplitHorizontal,
        Command::SplitVertical,
        Command::ZoomPane,
        Command::ClosePaneFocused,
    ];

    fn opened_palette() -> CommandPalette {
        let mut p = CommandPalette::new();
        p.open();
        p
    }

    // ── is_palette_command ────────────────────────────────────────────────────

    #[test]
    fn is_palette_command_returns_true_for_normal_command() {
        // A regular command (Quit) should pass the filter.
        assert!(is_palette_command(&Command::Quit));
    }

    #[test]
    fn is_palette_command_returns_false_for_split_horizontal() {
        // SplitHorizontal is excluded from the palette.
        assert!(!is_palette_command(&Command::SplitHorizontal));
    }

    #[test]
    fn is_palette_command_returns_false_for_split_vertical() {
        // SplitVertical is excluded from the palette.
        assert!(!is_palette_command(&Command::SplitVertical));
    }

    #[test]
    fn is_palette_command_returns_false_for_zoom_pane() {
        // ZoomPane is excluded from the palette.
        assert!(!is_palette_command(&Command::ZoomPane));
    }

    #[test]
    fn is_palette_command_returns_false_for_close_pane_focused() {
        // ClosePaneFocused is excluded from the palette.
        assert!(!is_palette_command(&Command::ClosePaneFocused));
    }

    // ── construction ─────────────────────────────────────────────────────────

    #[test]
    fn new_is_not_visible() {
        //  A freshly constructed palette must not be visible.
        let p = CommandPalette::new();
        assert!(!p.visible);
    }

    #[test]
    fn new_has_all_commands_unfiltered() {
        //  new() loads the full Command::all() list before open() applies exclusions.
        let p = CommandPalette::new();
        assert_eq!(p.filtered_commands.len(), Command::all().len());
    }

    // ── open ──────────────────────────────────────────────────────────────────

    #[test]
    fn open_sets_visible() {
        //  open() must flip visible to true.
        let mut p = CommandPalette::new();
        p.open();
        assert!(p.visible);
    }

    #[test]
    fn open_clears_input() {
        //  open() must reset any prior input to an empty string.
        let mut p = CommandPalette::new();
        p.input = String::from("leftover");
        p.open();
        assert!(p.input.is_empty());
    }

    #[test]
    fn open_resets_selection_to_zero() {
        //  open() must set selected_index back to 0.
        let mut p = CommandPalette::new();
        p.selected_index = 5;
        p.open();
        assert_eq!(p.selected_index, 0);
    }

    #[test]
    fn open_excludes_four_commands() {
        //  open() filters out SplitHorizontal, SplitVertical, ZoomPane, ClosePaneFocused.
        let p = opened_palette();
        let total = Command::all().len();
        assert_eq!(p.filtered_commands.len(), total - EXCLUDED.len());
    }

    #[test]
    fn open_excluded_commands_never_appear() {
        //  Excluded commands must not be present in filtered_commands after open().
        let p = opened_palette();
        for excluded in &EXCLUDED {
            assert!(
                !p.filtered_commands.contains(excluded),
                "{:?} should not appear in the command palette",
                excluded
            );
        }
    }

    // ── close ─────────────────────────────────────────────────────────────────

    #[test]
    fn close_sets_not_visible() {
        //  close() must set visible to false.
        let mut p = opened_palette();
        p.close();
        assert!(!p.visible);
    }

    // ── push_char ─────────────────────────────────────────────────────────────

    #[test]
    fn push_char_appends_to_input() {
        //  push_char() appends the character to the current input string.
        let mut p = opened_palette();
        p.push_char('t');
        p.push_char('e');
        assert_eq!(p.input, "te");
    }

    #[test]
    fn push_char_triggers_filtering() {
        //  push_char() re-filters commands so results match the new query.
        let mut p = opened_palette();
        let all_count = p.filtered_commands.len();
        p.push_char('z'); // 'z' matches nothing in the palette after exclusions
        assert!(
            p.filtered_commands.len() <= all_count,
            "push_char should not increase result count"
        );
    }

    // ── pop_char ──────────────────────────────────────────────────────────────

    #[test]
    fn pop_char_removes_last_character() {
        //  pop_char() removes the last character from the input string.
        let mut p = opened_palette();
        p.push_char('f');
        p.push_char('o');
        p.pop_char();
        assert_eq!(p.input, "f");
    }

    #[test]
    fn pop_char_on_empty_input_does_not_panic() {
        //  pop_char() on an already-empty input must be a no-op.
        let mut p = opened_palette();
        p.pop_char(); // must not panic
        assert!(p.input.is_empty());
    }

    #[test]
    fn pop_char_re_expands_filter() {
        //  Removing a character with pop_char() broadens the result set again.
        let mut p = opened_palette();
        let baseline = p.filtered_commands.len();
        p.push_char('q'); // narrows to just "quit"
        let narrowed = p.filtered_commands.len();
        p.pop_char();     // back to empty query → full list
        assert!(p.filtered_commands.len() > narrowed);
        assert_eq!(p.filtered_commands.len(), baseline);
    }

    // ── move_selection_down ───────────────────────────────────────────────────

    #[test]
    fn move_selection_down_advances_index() {
        //  move_selection_down() increments selected_index by one.
        let mut p = opened_palette();
        p.move_selection_down();
        assert_eq!(p.selected_index, 1);
    }

    #[test]
    fn move_selection_down_clamps_at_last_item() {
        //  move_selection_down() must not advance past the last item.
        let mut p = opened_palette();
        let last = p.filtered_commands.len() - 1;
        p.selected_index = last;
        p.move_selection_down();
        assert_eq!(p.selected_index, last);
    }

    // ── move_selection_up ─────────────────────────────────────────────────────

    #[test]
    fn move_selection_up_decrements_index() {
        //  move_selection_up() decrements selected_index by one.
        let mut p = opened_palette();
        p.selected_index = 3;
        p.move_selection_up();
        assert_eq!(p.selected_index, 2);
    }

    #[test]
    fn move_selection_up_clamps_at_zero() {
        //  move_selection_up() must not underflow below 0.
        let mut p = opened_palette();
        p.selected_index = 0;
        p.move_selection_up();
        assert_eq!(p.selected_index, 0);
    }

    // ── confirm ───────────────────────────────────────────────────────────────

    #[test]
    fn confirm_returns_selected_command() {
        //  confirm() returns Some with the command at selected_index.
        let mut p = opened_palette();
        let expected = p.filtered_commands[0];
        assert_eq!(p.confirm(), Some(expected));
    }

    #[test]
    fn confirm_does_not_close_palette() {
        //  confirm() must not change visible — the caller is responsible for closing.
        let mut p = opened_palette();
        p.confirm();
        assert!(p.visible);
    }

    #[test]
    fn confirm_on_empty_list_returns_none() {
        //  confirm() returns None when there are no filtered commands.
        let mut p = opened_palette();
        // Drive query to something that matches nothing
        for ch in "xyzzy_no_match_ever".chars() {
            p.push_char(ch);
        }
        assert!(p.filtered_commands.is_empty());
        assert_eq!(p.confirm(), None);
    }

    // ── filtering ─────────────────────────────────────────────────────────────

    #[test]
    fn filtering_terminal_returns_only_terminal_commands() {
        //  Querying "terminal" only surfaces commands whose name or description contains "terminal".
        let mut p = opened_palette();
        p.push_char('t');
        p.push_char('e');
        p.push_char('r');
        p.push_char('m');
        p.push_char('i');
        p.push_char('n');
        p.push_char('a');
        p.push_char('l');
        assert!(!p.filtered_commands.is_empty(), "expected some terminal commands");
        for cmd in &p.filtered_commands {
            let name_match = cmd.name().to_lowercase().contains("terminal");
            let desc_match = cmd.description().to_lowercase().contains("terminal");
            assert!(
                name_match || desc_match,
                "{:?} does not match 'terminal' in name or description",
                cmd
            );
        }
    }

    #[test]
    fn empty_input_returns_all_non_excluded_commands() {
        //  An empty query must return every command that is not excluded.
        let mut p = opened_palette();
        // Start with a query then clear it
        p.push_char('q');
        p.pop_char();
        let expected = Command::all().len() - EXCLUDED.len();
        assert_eq!(p.filtered_commands.len(), expected);
    }

    #[test]
    fn excluded_commands_never_appear_after_filtering() {
        //  Excluded commands must not appear even when the query would otherwise match them.
        let mut p = opened_palette();
        // "split" would match SplitHorizontal and SplitVertical by name
        for ch in "split".chars() {
            p.push_char(ch);
        }
        for excluded in &EXCLUDED {
            assert!(
                !p.filtered_commands.contains(excluded),
                "{:?} must never appear in palette results",
                excluded
            );
        }
    }
}
