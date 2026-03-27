use ratatui::buffer::Buffer;
use ratatui::layout::{Alignment, Rect};
use ratatui::style::{Color, Style};
use ratatui::widgets::{Block, Borders, Paragraph, Widget};

pub struct Sidebar {
    pub focused: bool,
}

impl Widget for &Sidebar {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let border_color = if self.focused { Color::Blue } else { Color::DarkGray };
        let block = Block::default()
            .borders(Borders::ALL)
            .title(" Explorer ")
            .border_style(Style::default().fg(border_color));
        let inner = block.inner(area);
        block.render(area, buf);
        let text = Paragraph::new("No folder open").alignment(Alignment::Center);
        text.render(inner, buf);
    }
}
