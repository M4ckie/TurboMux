use std::io::{self, Write};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color as RColor, Modifier, Style};

use super::buffer::{Color, TerminalBuffer};

pub struct PtyPane {
    #[allow(dead_code)]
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
        let h = area.height as usize;

        // Build the set of highlighted positions for search.
        // key: (visible_row_in_view, col)
        use std::collections::HashSet;
        let mut match_cells: HashSet<(usize, usize)> = HashSet::new();
        let mut current_match_cells: HashSet<(usize, usize)> = HashSet::new();

        let view_offset = self.buffer.view_offset;
        let total_virtual = self.buffer.scrollback.len() + self.buffer.grid.len();
        // The visible window starts at virtual row `start`.
        let end = total_virtual.saturating_sub(view_offset);
        let start = end.saturating_sub(h);

        // Build the set of selected cells (visible_row, col).
        let mut selected_cells: HashSet<(usize, usize)> = HashSet::new();
        if self.buffer.select_anchor.is_some() {
            for vis_row in 0..h {
                let vrow = start + vis_row;
                for col in 0..(area.width as usize) {
                    if self.buffer.selection_contains(vrow, col) {
                        selected_cells.insert((vis_row, col));
                    }
                }
            }
        }

        if !self.buffer.search_matches.is_empty() {
            let query_len = self.buffer.search_query.as_deref().map(|q| q.len()).unwrap_or(0);
            for (mi, &(abs_row, abs_col)) in self.buffer.search_matches.iter().enumerate() {
                if abs_row >= start && abs_row < end {
                    let visible_row = abs_row - start;
                    for c in abs_col..abs_col + query_len {
                        if mi == self.buffer.current_match {
                            current_match_cells.insert((visible_row, c));
                        } else {
                            match_cells.insert((visible_row, c));
                        }
                    }
                }
            }
        }

        // Obtain visible rows using the buffer's virtual-line logic.
        let visible = self.buffer.visible_rows(h);

        for (row_idx, row_cells) in visible.iter().enumerate() {
            let row = row_idx as u16;
            for col in 0..area.width {
                let grid_col = col as usize;
                if grid_col >= row_cells.len() {
                    break;
                }
                let cell = &row_cells[grid_col];

                let (mut fg, mut bg) = if cell.reverse {
                    (convert_color(cell.bg), convert_color(cell.fg))
                } else {
                    (convert_color(cell.fg), convert_color(cell.bg))
                };

                // Search highlight overrides
                if current_match_cells.contains(&(row_idx, grid_col)) {
                    // Current match: black on yellow
                    fg = RColor::Black;
                    bg = RColor::Yellow;
                } else if match_cells.contains(&(row_idx, grid_col)) {
                    // Other matches: yellow on black
                    fg = RColor::Yellow;
                    bg = RColor::Black;
                }

                // Selection highlight overrides cell colours (and search highlights).
                if selected_cells.contains(&(row_idx, grid_col)) {
                    fg = RColor::White;
                    bg = RColor::Rgb(60, 60, 180);
                }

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

    /// Returns a scroll indicator string like "[SCROLL 42/1523]" when scrolled,
    /// or None when at the live edge.
    pub fn scroll_indicator(&self) -> Option<String> {
        let offset = self.buffer.view_offset;
        if offset == 0 {
            return None;
        }
        let total = self.buffer.virtual_row_count();
        Some(format!("[SCROLL {}/{}]", offset, total))
    }
}

fn convert_color(color: Color) -> RColor {
    match color {
        Color::Default => RColor::Reset,
        Color::Indexed(n) => RColor::Indexed(n),
        Color::Rgb(r, g, b) => RColor::Rgb(r, g, b),
    }
}
