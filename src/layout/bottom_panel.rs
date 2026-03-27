use ratatui::buffer::Buffer;
use ratatui::layout::{Alignment, Rect};
use ratatui::style::{Color, Style};
use ratatui::widgets::{Block, Borders, Paragraph, Widget};

pub struct BottomPanel {
    pub focused: bool,
}

impl Widget for &BottomPanel {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let border_color = if self.focused { Color::Blue } else { Color::DarkGray };
        let block = Block::default()
            .borders(Borders::ALL)
            .title(" Terminal ")
            .border_style(Style::default().fg(border_color));
        let inner = block.inner(area);
        block.render(area, buf);
        let text = Paragraph::new("No terminal open").alignment(Alignment::Center);
        text.render(inner, buf);
    }
}
