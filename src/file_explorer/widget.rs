use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::StatefulWidget;

use super::FileExplorer;

pub struct FileExplorerWidget;

impl StatefulWidget for FileExplorerWidget {
    type State = FileExplorer;

    fn render(self, area: Rect, buf: &mut Buffer, state: &mut FileExplorer) {
        state.ensure_visible(area.height as usize);

        let visible_start = state.scroll_offset;
        let visible_end = (state.scroll_offset + area.height as usize).min(state.entries.len());

        for (i, entry) in state.entries[visible_start..visible_end].iter().enumerate() {
            let y = area.y + i as u16;
            if y >= area.y + area.height {
                break;
            }

            let indent = "  ".repeat(entry.depth);
            let icon = if entry.is_dir {
                if entry.expanded { "v " } else { "> " }
            } else {
                "  "
            };

            let name_style = if entry.is_dir {
                Style::default().add_modifier(Modifier::BOLD)
            } else {
                Style::default()
            };

            let line_index = visible_start + i;
            let is_selected = line_index == state.selected;

            let highlight = if is_selected {
                Style::default().fg(Color::Black).bg(Color::White)
            } else {
                Style::default()
            };

            // Build the line
            let spans = vec![
                Span::styled(&indent, highlight),
                Span::styled(icon, highlight),
                Span::styled(&entry.name, if is_selected { highlight } else { name_style }),
            ];

            let line = Line::from(spans);
            // Render the line, pad to full width for highlight
            buf.set_line(area.x, y, &line, area.width);

            // Fill remaining width with highlight style if selected
            if is_selected {
                let content_len = indent.len() + icon.len() + entry.name.len();
                for x in (area.x + content_len as u16)..(area.x + area.width) {
                    if x < area.x + area.width {
                        buf.set_string(x, y, " ", highlight);
                    }
                }
            }
        }
    }
}
