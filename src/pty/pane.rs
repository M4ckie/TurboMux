use std::io::{self, Write};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color as RColor, Modifier, Style};

use super::buffer::{Cell, Color, TerminalBuffer};

pub struct PtyPane {
    pub id: u32,
    pub buffer: TerminalBuffer,
    pub writer: Box<dyn Write + Send>,
}

impl PtyPane {
    pub fn new(id: u32, writer: Box<dyn Write + Send>, cols: u16, rows: u16) -> Self {
        Self {
            id,
            buffer: TerminalBuffer::new(cols, rows),
            writer,
        }
    }

    pub fn process_output(&mut self, data: &[u8]) {
        self.buffer.process_bytes(data);
    }

    pub fn write_input(&mut self, data: &[u8]) -> io::Result<()> {
        self.writer.write_all(data)?;
        self.writer.flush()
    }

    pub fn resize(&mut self, cols: u16, rows: u16) {
        self.buffer.resize(cols, rows);
    }

    /// Returns the absolute (x, y) cursor position within the given area,
    /// or None if the cursor is outside the visible region.
    pub fn cursor_position(&self, area: Rect) -> Option<(u16, u16)> {
        let row = self.buffer.cursor_row;
        let col = self.buffer.cursor_col;
        if row < area.height && col < area.width {
            Some((area.x + col, area.y + row))
        } else {
            None
        }
    }

    pub fn render(&self, area: Rect, buf: &mut Buffer) {
        let grid = &self.buffer.grid;
        for row in 0..area.height {
            let grid_row = row as usize;
            if grid_row >= grid.len() {
                break;
            }
            for col in 0..area.width {
                let grid_col = col as usize;
                if grid_col >= grid[grid_row].len() {
                    break;
                }
                let cell = &grid[grid_row][grid_col];
                let (fg, bg) = if cell.reverse {
                    (convert_color(cell.bg), convert_color(cell.fg))
                } else {
                    (convert_color(cell.fg), convert_color(cell.bg))
                };

                let mut style = Style::default().fg(fg).bg(bg);
                if cell.bold {
                    style = style.add_modifier(Modifier::BOLD);
                }
                if cell.italic {
                    style = style.add_modifier(Modifier::ITALIC);
                }
                if cell.underline {
                    style = style.add_modifier(Modifier::UNDERLINED);
                }

                let x = area.x + col;
                let y = area.y + row;
                if x < area.x + area.width && y < area.y + area.height {
                    buf.set_string(x, y, &cell.ch.to_string(), style);
                }
            }
        }
    }
}

fn convert_color(color: Color) -> RColor {
    match color {
        Color::Default => RColor::Reset,
        Color::Indexed(n) => RColor::Indexed(n),
        Color::Rgb(r, g, b) => RColor::Rgb(r, g, b),
    }
}
