use std::collections::VecDeque;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Color {
    Default,
    Indexed(u8),
    Rgb(u8, u8, u8),
}

#[derive(Debug, Clone)]
pub struct Cell {
    pub ch: char,
    pub fg: Color,
    pub bg: Color,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub reverse: bool,
}

impl Default for Cell {
    fn default() -> Self {
        Self {
            ch: ' ',
            fg: Color::Default,
            bg: Color::Default,
            bold: false,
            italic: false,
            underline: false,
            reverse: false,
        }
    }
}

pub struct TerminalBuffer {
    pub cols: u16,
    pub rows: u16,
    pub grid: Vec<Vec<Cell>>,
    pub scrollback: VecDeque<Vec<Cell>>,
    pub scrollback_limit: usize,
    pub cursor_row: u16,
    pub cursor_col: u16,
    pub saved_cursor: Option<(u16, u16)>,
    pub scroll_top: u16,
    pub scroll_bottom: u16,
    pub current_attr: Cell,
    pub parser: vte::Parser,
}

impl TerminalBuffer {
    pub fn new(cols: u16, rows: u16) -> Self {
        let grid = (0..rows).map(|_| vec![Cell::default(); cols as usize]).collect();
        Self {
            cols,
            rows,
            grid,
            scrollback: VecDeque::new(),
            scrollback_limit: 10_000,
            cursor_row: 0,
            cursor_col: 0,
            saved_cursor: None,
            scroll_top: 0,
            scroll_bottom: rows.saturating_sub(1),
            current_attr: Cell::default(),
            parser: vte::Parser::new(),
        }
    }

    pub fn resize(&mut self, cols: u16, rows: u16) {
        let new_grid: Vec<Vec<Cell>> = (0..rows)
            .map(|r| {
                if (r as usize) < self.grid.len() {
                    let mut row = self.grid[r as usize].clone();
                    row.resize(cols as usize, Cell::default());
                    row
                } else {
                    vec![Cell::default(); cols as usize]
                }
            })
            .collect();
        self.grid = new_grid;
        self.cols = cols;
        self.rows = rows;
        self.cursor_row = self.cursor_row.min(rows.saturating_sub(1));
        self.cursor_col = self.cursor_col.min(cols.saturating_sub(1));
        self.scroll_top = 0;
        self.scroll_bottom = rows.saturating_sub(1);
    }

    pub fn put_char(&mut self, ch: char) {
        if self.cursor_col >= self.cols {
            self.cursor_col = 0;
            self.newline();
        }
        let mut cell = self.current_attr.clone();
        cell.ch = ch;
        self.grid[self.cursor_row as usize][self.cursor_col as usize] = cell;
        self.cursor_col += 1;
    }

    pub fn newline(&mut self) {
        if self.cursor_row == self.scroll_bottom {
            self.scroll_up(1);
        } else if self.cursor_row < self.rows.saturating_sub(1) {
            self.cursor_row += 1;
        }
    }

    pub fn carriage_return(&mut self) {
        self.cursor_col = 0;
    }

    pub fn backspace(&mut self) {
        self.cursor_col = self.cursor_col.saturating_sub(1);
    }

    pub fn tab(&mut self) {
        let next_tab = ((self.cursor_col / 8) + 1) * 8;
        self.cursor_col = next_tab.min(self.cols.saturating_sub(1));
    }

    pub fn move_cursor_up(&mut self, n: u16) {
        self.cursor_row = self.cursor_row.saturating_sub(n).max(self.scroll_top);
    }

    pub fn move_cursor_down(&mut self, n: u16) {
        self.cursor_row = (self.cursor_row + n).min(self.scroll_bottom);
    }

    pub fn move_cursor_left(&mut self, n: u16) {
        self.cursor_col = self.cursor_col.saturating_sub(n);
    }

    pub fn move_cursor_right(&mut self, n: u16) {
        self.cursor_col = (self.cursor_col + n).min(self.cols.saturating_sub(1));
    }

    pub fn move_cursor_to(&mut self, row: u16, col: u16) {
        self.cursor_row = row.min(self.rows.saturating_sub(1));
        self.cursor_col = col.min(self.cols.saturating_sub(1));
    }

    pub fn save_cursor(&mut self) {
        self.saved_cursor = Some((self.cursor_row, self.cursor_col));
    }

    pub fn restore_cursor(&mut self) {
        if let Some((row, col)) = self.saved_cursor {
            self.cursor_row = row;
            self.cursor_col = col;
        }
    }

    pub fn scroll_up(&mut self, n: u16) {
        for _ in 0..n {
            let top = self.scroll_top as usize;
            let bottom = self.scroll_bottom as usize;
            if top <= bottom && bottom < self.grid.len() {
                let removed = self.grid.remove(top);
                if self.scroll_top == 0 {
                    self.scrollback.push_back(removed);
                    if self.scrollback.len() > self.scrollback_limit {
                        self.scrollback.pop_front();
                    }
                }
                self.grid.insert(bottom, vec![Cell::default(); self.cols as usize]);
            }
        }
    }

    pub fn scroll_down(&mut self, n: u16) {
        for _ in 0..n {
            let top = self.scroll_top as usize;
            let bottom = self.scroll_bottom as usize;
            if top <= bottom && bottom < self.grid.len() {
                self.grid.remove(bottom);
                self.grid.insert(top, vec![Cell::default(); self.cols as usize]);
            }
        }
    }
}

// SGR parsing
impl TerminalBuffer {
    pub fn apply_sgr(&mut self, params: &[u16]) {
        let mut i = 0;
        while i < params.len() {
            match params[i] {
                0 => self.current_attr = Cell::default(),
                1 => self.current_attr.bold = true,
                3 => self.current_attr.italic = true,
                4 => self.current_attr.underline = true,
                7 => self.current_attr.reverse = true,
                22 => self.current_attr.bold = false,
                23 => self.current_attr.italic = false,
                24 => self.current_attr.underline = false,
                27 => self.current_attr.reverse = false,
                // Standard foreground
                30..=37 => self.current_attr.fg = Color::Indexed((params[i] - 30) as u8),
                // Standard background
                40..=47 => self.current_attr.bg = Color::Indexed((params[i] - 40) as u8),
                // Bright foreground
                90..=97 => self.current_attr.fg = Color::Indexed((params[i] - 90 + 8) as u8),
                // Bright background
                100..=107 => self.current_attr.bg = Color::Indexed((params[i] - 100 + 8) as u8),
                // 256-color / truecolor foreground
                38 => {
                    if i + 1 < params.len() {
                        match params[i + 1] {
                            5 if i + 2 < params.len() => {
                                self.current_attr.fg = Color::Indexed(params[i + 2] as u8);
                                i += 2;
                            }
                            2 if i + 4 < params.len() => {
                                self.current_attr.fg = Color::Rgb(
                                    params[i + 2] as u8,
                                    params[i + 3] as u8,
                                    params[i + 4] as u8,
                                );
                                i += 4;
                            }
                            _ => {}
                        }
                    }
                }
                // 256-color / truecolor background
                48 => {
                    if i + 1 < params.len() {
                        match params[i + 1] {
                            5 if i + 2 < params.len() => {
                                self.current_attr.bg = Color::Indexed(params[i + 2] as u8);
                                i += 2;
                            }
                            2 if i + 4 < params.len() => {
                                self.current_attr.bg = Color::Rgb(
                                    params[i + 2] as u8,
                                    params[i + 3] as u8,
                                    params[i + 4] as u8,
                                );
                                i += 4;
                            }
                            _ => {}
                        }
                    }
                }
                39 => self.current_attr.fg = Color::Default,
                49 => self.current_attr.bg = Color::Default,
                _ => {} // Unknown, ignore
            }
            i += 1;
        }
    }
}

// Erase operations
impl TerminalBuffer {
    pub fn erase_in_display(&mut self, mode: u16) {
        match mode {
            0 => {
                // Clear from cursor to end of screen
                for col in self.cursor_col..self.cols {
                    self.grid[self.cursor_row as usize][col as usize] = Cell::default();
                }
                for row in (self.cursor_row + 1)..self.rows {
                    for col in 0..self.cols {
                        self.grid[row as usize][col as usize] = Cell::default();
                    }
                }
            }
            1 => {
                // Clear from start to cursor
                for row in 0..self.cursor_row {
                    for col in 0..self.cols {
                        self.grid[row as usize][col as usize] = Cell::default();
                    }
                }
                for col in 0..=self.cursor_col.min(self.cols - 1) {
                    self.grid[self.cursor_row as usize][col as usize] = Cell::default();
                }
            }
            2 => {
                // Clear entire screen
                for row in &mut self.grid {
                    for cell in row.iter_mut() {
                        *cell = Cell::default();
                    }
                }
            }
            3 => {
                // Clear screen + scrollback
                for row in &mut self.grid {
                    for cell in row.iter_mut() {
                        *cell = Cell::default();
                    }
                }
                self.scrollback.clear();
            }
            _ => {}
        }
    }

    pub fn erase_in_line(&mut self, mode: u16) {
        let row = self.cursor_row as usize;
        match mode {
            0 => {
                for col in self.cursor_col..self.cols {
                    self.grid[row][col as usize] = Cell::default();
                }
            }
            1 => {
                for col in 0..=self.cursor_col.min(self.cols - 1) {
                    self.grid[row][col as usize] = Cell::default();
                }
            }
            2 => {
                for col in 0..self.cols {
                    self.grid[row][col as usize] = Cell::default();
                }
            }
            _ => {}
        }
    }

    pub fn set_scroll_region(&mut self, top: u16, bottom: u16) {
        let t = top.min(self.rows.saturating_sub(1));
        let b = bottom.min(self.rows.saturating_sub(1));
        if t < b {
            self.scroll_top = t;
            self.scroll_bottom = b;
        }
        self.cursor_row = 0;
        self.cursor_col = 0;
    }

    pub fn insert_lines(&mut self, n: u16) {
        let row = self.cursor_row as usize;
        let bottom = self.scroll_bottom as usize;
        for _ in 0..n {
            if row <= bottom && bottom < self.grid.len() {
                self.grid.remove(bottom);
                self.grid.insert(row, vec![Cell::default(); self.cols as usize]);
            }
        }
    }

    pub fn delete_lines(&mut self, n: u16) {
        let row = self.cursor_row as usize;
        let bottom = self.scroll_bottom as usize;
        for _ in 0..n {
            if row <= bottom && bottom < self.grid.len() {
                self.grid.remove(row);
                self.grid.insert(bottom, vec![Cell::default(); self.cols as usize]);
            }
        }
    }
}

// VTE integration

/// Helper that borrows all TerminalBuffer fields except the parser,
/// so we can pass it as a Performer while the parser is borrowed separately.
struct Performer<'a> {
    cols: &'a mut u16,
    rows: &'a u16,
    grid: &'a mut Vec<Vec<Cell>>,
    scrollback: &'a mut VecDeque<Vec<Cell>>,
    scrollback_limit: &'a usize,
    cursor_row: &'a mut u16,
    cursor_col: &'a mut u16,
    saved_cursor: &'a mut Option<(u16, u16)>,
    scroll_top: &'a mut u16,
    scroll_bottom: &'a mut u16,
    current_attr: &'a mut Cell,
}

impl Performer<'_> {
    fn cols(&self) -> u16 { *self.cols }
    fn rows(&self) -> u16 { *self.rows }

    fn put_char(&mut self, ch: char) {
        if *self.cursor_col >= self.cols() {
            *self.cursor_col = 0;
            self.do_newline();
        }
        let mut cell = self.current_attr.clone();
        cell.ch = ch;
        self.grid[*self.cursor_row as usize][*self.cursor_col as usize] = cell;
        *self.cursor_col += 1;
    }

    fn do_newline(&mut self) {
        if *self.cursor_row == *self.scroll_bottom {
            self.do_scroll_up(1);
        } else if *self.cursor_row < self.rows().saturating_sub(1) {
            *self.cursor_row += 1;
        }
    }

    fn do_scroll_up(&mut self, n: u16) {
        for _ in 0..n {
            let top = *self.scroll_top as usize;
            let bottom = *self.scroll_bottom as usize;
            if top <= bottom && bottom < self.grid.len() {
                let removed = self.grid.remove(top);
                if *self.scroll_top == 0 {
                    self.scrollback.push_back(removed);
                    if self.scrollback.len() > *self.scrollback_limit {
                        self.scrollback.pop_front();
                    }
                }
                self.grid.insert(bottom, vec![Cell::default(); self.cols() as usize]);
            }
        }
    }

    fn do_scroll_down(&mut self, n: u16) {
        for _ in 0..n {
            let top = *self.scroll_top as usize;
            let bottom = *self.scroll_bottom as usize;
            if top <= bottom && bottom < self.grid.len() {
                self.grid.remove(bottom);
                self.grid.insert(top, vec![Cell::default(); self.cols() as usize]);
            }
        }
    }

    fn apply_sgr(&mut self, params: &[u16]) {
        let mut i = 0;
        while i < params.len() {
            match params[i] {
                0 => *self.current_attr = Cell::default(),
                1 => self.current_attr.bold = true,
                3 => self.current_attr.italic = true,
                4 => self.current_attr.underline = true,
                7 => self.current_attr.reverse = true,
                22 => self.current_attr.bold = false,
                23 => self.current_attr.italic = false,
                24 => self.current_attr.underline = false,
                27 => self.current_attr.reverse = false,
                30..=37 => self.current_attr.fg = Color::Indexed((params[i] - 30) as u8),
                40..=47 => self.current_attr.bg = Color::Indexed((params[i] - 40) as u8),
                90..=97 => self.current_attr.fg = Color::Indexed((params[i] - 90 + 8) as u8),
                100..=107 => self.current_attr.bg = Color::Indexed((params[i] - 100 + 8) as u8),
                38 => {
                    if i + 1 < params.len() {
                        match params[i + 1] {
                            5 if i + 2 < params.len() => {
                                self.current_attr.fg = Color::Indexed(params[i + 2] as u8);
                                i += 2;
                            }
                            2 if i + 4 < params.len() => {
                                self.current_attr.fg = Color::Rgb(params[i+2] as u8, params[i+3] as u8, params[i+4] as u8);
                                i += 4;
                            }
                            _ => {}
                        }
                    }
                }
                48 => {
                    if i + 1 < params.len() {
                        match params[i + 1] {
                            5 if i + 2 < params.len() => {
                                self.current_attr.bg = Color::Indexed(params[i + 2] as u8);
                                i += 2;
                            }
                            2 if i + 4 < params.len() => {
                                self.current_attr.bg = Color::Rgb(params[i+2] as u8, params[i+3] as u8, params[i+4] as u8);
                                i += 4;
                            }
                            _ => {}
                        }
                    }
                }
                39 => self.current_attr.fg = Color::Default,
                49 => self.current_attr.bg = Color::Default,
                _ => {}
            }
            i += 1;
        }
    }
}

impl vte::Perform for Performer<'_> {
    fn print(&mut self, ch: char) {
        self.put_char(ch);
    }

    fn execute(&mut self, byte: u8) {
        match byte {
            0x08 => *self.cursor_col = self.cursor_col.saturating_sub(1), // BS
            0x09 => *self.cursor_col = ((*self.cursor_col / 8) + 1) * 8, // TAB (will clamp on next put_char)
            0x0A | 0x0B | 0x0C => self.do_newline(), // LF, VT, FF
            0x0D => *self.cursor_col = 0, // CR
            _ => {}
        }
        // Clamp tab
        if *self.cursor_col >= self.cols() {
            *self.cursor_col = self.cols().saturating_sub(1);
        }
    }

    fn csi_dispatch(&mut self, params: &vte::Params, intermediates: &[u8], _ignore: bool, action: char) {
        // Flatten vte::Params into a Vec<u16>
        let flat: Vec<u16> = params.iter().map(|sub| sub.first().copied().unwrap_or(0)).collect();
        let p = |idx: usize, default: u16| -> u16 {
            flat.get(idx).copied().filter(|&v| v != 0).unwrap_or(default)
        };

        if !intermediates.is_empty() {
            return; // We don't handle intermediate-modified CSI sequences yet
        }

        match action {
            'A' => *self.cursor_row = self.cursor_row.saturating_sub(p(0, 1)).max(*self.scroll_top),
            'B' => *self.cursor_row = (*self.cursor_row + p(0, 1)).min(*self.scroll_bottom),
            'C' => *self.cursor_col = (*self.cursor_col + p(0, 1)).min(self.cols().saturating_sub(1)),
            'D' => *self.cursor_col = self.cursor_col.saturating_sub(p(0, 1)),
            'H' | 'f' => {
                *self.cursor_row = (p(0, 1) - 1).min(self.rows().saturating_sub(1));
                *self.cursor_col = (p(1, 1) - 1).min(self.cols().saturating_sub(1));
            }
            'J' => {
                let mode = flat.first().copied().unwrap_or(0);
                // Inline erase_in_display
                match mode {
                    0 => {
                        for col in *self.cursor_col..self.cols() {
                            self.grid[*self.cursor_row as usize][col as usize] = Cell::default();
                        }
                        for row in (*self.cursor_row + 1)..self.rows() {
                            for col in 0..self.cols() {
                                self.grid[row as usize][col as usize] = Cell::default();
                            }
                        }
                    }
                    1 => {
                        for row in 0..*self.cursor_row {
                            for col in 0..self.cols() {
                                self.grid[row as usize][col as usize] = Cell::default();
                            }
                        }
                        for col in 0..=(*self.cursor_col).min(self.cols() - 1) {
                            self.grid[*self.cursor_row as usize][col as usize] = Cell::default();
                        }
                    }
                    2 => {
                        for row in self.grid.iter_mut() {
                            for cell in row.iter_mut() {
                                *cell = Cell::default();
                            }
                        }
                    }
                    3 => {
                        for row in self.grid.iter_mut() {
                            for cell in row.iter_mut() {
                                *cell = Cell::default();
                            }
                        }
                        self.scrollback.clear();
                    }
                    _ => {}
                }
            }
            'K' => {
                let mode = flat.first().copied().unwrap_or(0);
                let row = *self.cursor_row as usize;
                match mode {
                    0 => {
                        for col in *self.cursor_col..self.cols() {
                            self.grid[row][col as usize] = Cell::default();
                        }
                    }
                    1 => {
                        for col in 0..=(*self.cursor_col).min(self.cols() - 1) {
                            self.grid[row][col as usize] = Cell::default();
                        }
                    }
                    2 => {
                        for col in 0..self.cols() {
                            self.grid[row][col as usize] = Cell::default();
                        }
                    }
                    _ => {}
                }
            }
            'm' => {
                // SGR -- flatten params including sub-params for 256/truecolor
                let sgr_params: Vec<u16> = params.iter().flat_map(|sub| sub.iter().copied()).collect();
                self.apply_sgr(&sgr_params);
            }
            'r' => {
                // Set scroll region
                let top = (p(0, 1) - 1).min(self.rows().saturating_sub(1));
                let bot = (p(1, self.rows()) - 1).min(self.rows().saturating_sub(1));
                if top < bot {
                    *self.scroll_top = top;
                    *self.scroll_bottom = bot;
                }
                *self.cursor_row = 0;
                *self.cursor_col = 0;
            }
            'L' => {
                let n = p(0, 1);
                let row = *self.cursor_row as usize;
                let bottom = *self.scroll_bottom as usize;
                for _ in 0..n {
                    if row <= bottom && bottom < self.grid.len() {
                        self.grid.remove(bottom);
                        self.grid.insert(row, vec![Cell::default(); self.cols() as usize]);
                    }
                }
            }
            'M' => {
                let n = p(0, 1);
                let row = *self.cursor_row as usize;
                let bottom = *self.scroll_bottom as usize;
                for _ in 0..n {
                    if row <= bottom && bottom < self.grid.len() {
                        self.grid.remove(row);
                        self.grid.insert(bottom, vec![Cell::default(); self.cols() as usize]);
                    }
                }
            }
            'S' => self.do_scroll_up(p(0, 1)),
            'T' => self.do_scroll_down(p(0, 1)),
            's' => *self.saved_cursor = Some((*self.cursor_row, *self.cursor_col)),
            'u' => {
                if let Some((r, c)) = *self.saved_cursor {
                    *self.cursor_row = r;
                    *self.cursor_col = c;
                }
            }
            'd' => {
                // VPA - vertical position absolute
                *self.cursor_row = (p(0, 1) - 1).min(self.rows().saturating_sub(1));
            }
            'G' | '`' => {
                // CHA - cursor horizontal absolute
                *self.cursor_col = (p(0, 1) - 1).min(self.cols().saturating_sub(1));
            }
            'X' => {
                // ECH - erase characters
                let n = p(0, 1) as usize;
                let row = *self.cursor_row as usize;
                for i in 0..n {
                    let col = *self.cursor_col as usize + i;
                    if col < self.cols() as usize {
                        self.grid[row][col] = Cell::default();
                    }
                }
            }
            'P' => {
                // DCH - delete characters (shift left)
                let n = p(0, 1) as usize;
                let row = *self.cursor_row as usize;
                let col = *self.cursor_col as usize;
                let cols = self.cols() as usize;
                for _ in 0..n {
                    if col < cols {
                        self.grid[row].remove(col);
                        self.grid[row].push(Cell::default());
                    }
                }
            }
            '@' => {
                // ICH - insert characters (shift right)
                let n = p(0, 1) as usize;
                let row = *self.cursor_row as usize;
                let col = *self.cursor_col as usize;
                let cols = self.cols() as usize;
                for _ in 0..n {
                    if col < cols {
                        self.grid[row].pop();
                        self.grid[row].insert(col, Cell::default());
                    }
                }
            }
            _ => {} // Unhandled CSI
        }
    }

    fn esc_dispatch(&mut self, _intermediates: &[u8], _ignore: bool, byte: u8) {
        match byte {
            b'7' => *self.saved_cursor = Some((*self.cursor_row, *self.cursor_col)),
            b'8' => {
                if let Some((r, c)) = *self.saved_cursor {
                    *self.cursor_row = r;
                    *self.cursor_col = c;
                }
            }
            b'D' => self.do_newline(), // Index (move down, scroll if needed)
            b'M' => { // Reverse Index (move up, scroll down if needed)
                if *self.cursor_row == *self.scroll_top {
                    self.do_scroll_down(1);
                } else {
                    *self.cursor_row = self.cursor_row.saturating_sub(1);
                }
            }
            _ => {}
        }
    }

    fn osc_dispatch(&mut self, _params: &[&[u8]], _bell_terminated: bool) {
        // Ignore OSC (window titles, etc.) for MVP
    }

    fn hook(&mut self, _params: &vte::Params, _intermediates: &[u8], _ignore: bool, _action: char) {}
    fn put(&mut self, _byte: u8) {}
    fn unhook(&mut self) {}
}

impl TerminalBuffer {
    pub fn process_bytes(&mut self, data: &[u8]) {
        for &byte in data {
            let mut performer = Performer {
                cols: &mut self.cols,
                rows: &self.rows,
                grid: &mut self.grid,
                scrollback: &mut self.scrollback,
                scrollback_limit: &self.scrollback_limit,
                cursor_row: &mut self.cursor_row,
                cursor_col: &mut self.cursor_col,
                saved_cursor: &mut self.saved_cursor,
                scroll_top: &mut self.scroll_top,
                scroll_bottom: &mut self.scroll_bottom,
                current_attr: &mut self.current_attr,
            };
            self.parser.advance(&mut performer, byte);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_buf(cols: u16, rows: u16) -> TerminalBuffer {
        TerminalBuffer::new(cols, rows)
    }

    // --- new() ---

    #[test]
    fn new_creates_correct_dimensions() {
        // Grid has the requested number of rows and cols.
        let buf = make_buf(80, 24);
        assert_eq!(buf.cols, 80);
        assert_eq!(buf.rows, 24);
        assert_eq!(buf.grid.len(), 24);
        assert_eq!(buf.grid[0].len(), 80);
    }

    #[test]
    fn new_cursor_starts_at_origin() {
        // Cursor must begin at row 0, col 0.
        let buf = make_buf(80, 24);
        assert_eq!(buf.cursor_row, 0);
        assert_eq!(buf.cursor_col, 0);
    }

    #[test]
    fn new_scroll_region_covers_full_screen() {
        // scroll_top at 0, scroll_bottom at rows-1.
        let buf = make_buf(80, 24);
        assert_eq!(buf.scroll_top, 0);
        assert_eq!(buf.scroll_bottom, 23);
    }

    // --- put_char ---

    #[test]
    fn put_char_writes_to_current_position() {
        // Character lands at the cursor position.
        let mut buf = make_buf(80, 24);
        buf.put_char('X');
        assert_eq!(buf.grid[0][0].ch, 'X');
    }

    #[test]
    fn put_char_advances_cursor_col() {
        // After writing a char the column increments by one.
        let mut buf = make_buf(80, 24);
        buf.put_char('A');
        assert_eq!(buf.cursor_col, 1);
    }

    #[test]
    fn put_char_at_col_boundary_wraps_to_next_line() {
        // Writing at the last column wraps to the next row.
        let mut buf = make_buf(4, 4);
        buf.cursor_col = 4; // already past the edge
        buf.put_char('Z');
        assert_eq!(buf.cursor_row, 1);
        assert_eq!(buf.cursor_col, 1);
        assert_eq!(buf.grid[1][0].ch, 'Z');
    }

    // --- newline / scroll_up ---

    #[test]
    fn newline_at_bottom_scrolls_and_preserves_scrollback() {
        // Newline at scroll_bottom must call scroll_up; top row goes to scrollback.
        let mut buf = make_buf(4, 3);
        // Write a distinct char to row 0 so we can trace it.
        buf.grid[0][0].ch = 'Q';
        // Position cursor at the last row.
        buf.cursor_row = buf.scroll_bottom;
        buf.newline();
        // The old row 0 should now be the first scrollback entry.
        assert_eq!(buf.scrollback.len(), 1);
        assert_eq!(buf.scrollback[0][0].ch, 'Q');
        // Cursor row should still be at the bottom (content scrolled up).
        assert_eq!(buf.cursor_row, buf.scroll_bottom);
    }

    #[test]
    fn newline_not_at_bottom_moves_cursor_down() {
        // Newline in the middle of the screen just moves the cursor.
        let mut buf = make_buf(80, 24);
        buf.cursor_row = 5;
        buf.newline();
        assert_eq!(buf.cursor_row, 6);
        assert_eq!(buf.scrollback.len(), 0);
    }

    // --- carriage_return ---

    #[test]
    fn carriage_return_sets_col_to_zero() {
        // CR must reset the column to 0 without changing the row.
        let mut buf = make_buf(80, 24);
        buf.cursor_col = 40;
        buf.cursor_row = 5;
        buf.carriage_return();
        assert_eq!(buf.cursor_col, 0);
        assert_eq!(buf.cursor_row, 5);
    }

    // --- tab ---

    #[test]
    fn tab_advances_to_next_multiple_of_8_from_col_0() {
        // Tab from column 0 jumps to column 8.
        let mut buf = make_buf(80, 24);
        buf.cursor_col = 0;
        buf.tab();
        assert_eq!(buf.cursor_col, 8);
    }

    #[test]
    fn tab_advances_to_next_multiple_of_8_from_col_3() {
        // Tab from column 3 jumps to column 8.
        let mut buf = make_buf(80, 24);
        buf.cursor_col = 3;
        buf.tab();
        assert_eq!(buf.cursor_col, 8);
    }

    #[test]
    fn tab_advances_to_next_multiple_of_8_from_col_8() {
        // Tab from column 8 jumps to column 16.
        let mut buf = make_buf(80, 24);
        buf.cursor_col = 8;
        buf.tab();
        assert_eq!(buf.cursor_col, 16);
    }

    #[test]
    fn tab_clamps_at_last_col() {
        // Tab near the right edge must not exceed cols-1.
        let mut buf = make_buf(10, 5);
        buf.cursor_col = 9;
        buf.tab();
        assert_eq!(buf.cursor_col, 9); // clamped
    }

    // --- move_cursor_to ---

    #[test]
    fn move_cursor_to_exact_position() {
        // Valid position is stored exactly.
        let mut buf = make_buf(80, 24);
        buf.move_cursor_to(10, 20);
        assert_eq!(buf.cursor_row, 10);
        assert_eq!(buf.cursor_col, 20);
    }

    #[test]
    fn move_cursor_to_clamps_row_to_rows_minus_one() {
        // Row beyond the grid is clamped to rows-1.
        let mut buf = make_buf(80, 24);
        buf.move_cursor_to(100, 0);
        assert_eq!(buf.cursor_row, 23);
    }

    #[test]
    fn move_cursor_to_clamps_col_to_cols_minus_one() {
        // Column beyond the grid is clamped to cols-1.
        let mut buf = make_buf(80, 24);
        buf.move_cursor_to(0, 200);
        assert_eq!(buf.cursor_col, 79);
    }

    // --- erase_in_display ---

    #[test]
    fn erase_in_display_mode_2_clears_all_cells() {
        // Mode 2 (clear whole screen) must blank every cell.
        let mut buf = make_buf(4, 4);
        for row in buf.grid.iter_mut() {
            for cell in row.iter_mut() {
                cell.ch = 'X';
            }
        }
        buf.erase_in_display(2);
        for row in &buf.grid {
            for cell in row {
                assert_eq!(cell.ch, ' ');
            }
        }
    }

    #[test]
    fn erase_in_display_mode_3_also_clears_scrollback() {
        // Mode 3 clears the screen and the scrollback buffer.
        let mut buf = make_buf(4, 4);
        buf.scrollback.push_back(vec![Cell::default(); 4]);
        buf.erase_in_display(3);
        assert!(buf.scrollback.is_empty());
    }

    // --- erase_in_line ---

    #[test]
    fn erase_in_line_mode_0_clears_from_cursor_to_end() {
        // Mode 0 erases from cursor position to end of line; cells before cursor are untouched.
        let mut buf = make_buf(8, 4);
        for cell in buf.grid[0].iter_mut() {
            cell.ch = 'A';
        }
        buf.cursor_col = 3;
        buf.erase_in_line(0);
        // Columns 0-2 still have 'A'.
        for col in 0..3 {
            assert_eq!(buf.grid[0][col].ch, 'A', "col {col} should be untouched");
        }
        // Columns 3-7 are blanked.
        for col in 3..8 {
            assert_eq!(buf.grid[0][col].ch, ' ', "col {col} should be erased");
        }
    }

    #[test]
    fn erase_in_line_mode_2_clears_entire_line() {
        // Mode 2 erases every cell in the current row.
        let mut buf = make_buf(8, 4);
        for cell in buf.grid[0].iter_mut() {
            cell.ch = 'B';
        }
        buf.erase_in_line(2);
        for cell in &buf.grid[0] {
            assert_eq!(cell.ch, ' ');
        }
    }

    // --- scroll_up ---

    #[test]
    fn scroll_up_moves_top_row_to_scrollback() {
        // After scroll_up(1) the former top row appears in scrollback.
        let mut buf = make_buf(4, 3);
        buf.grid[0][0].ch = 'T';
        buf.scroll_up(1);
        assert_eq!(buf.scrollback.len(), 1);
        assert_eq!(buf.scrollback[0][0].ch, 'T');
    }

    #[test]
    fn scroll_up_inserts_blank_row_at_bottom() {
        // A fresh blank row is inserted at scroll_bottom after scrolling.
        let mut buf = make_buf(4, 3);
        for cell in buf.grid[2].iter_mut() {
            cell.ch = 'Z';
        }
        buf.scroll_up(1);
        for cell in &buf.grid[2] {
            assert_eq!(cell.ch, ' ');
        }
    }

    // --- apply_sgr ---

    #[test]
    fn apply_sgr_reset_zeroes_all_attributes() {
        // SGR 0 must return current_attr to its default state.
        let mut buf = make_buf(80, 24);
        buf.current_attr.bold = true;
        buf.current_attr.fg = Color::Indexed(1);
        buf.apply_sgr(&[0]);
        assert!(!buf.current_attr.bold);
        assert_eq!(buf.current_attr.fg, Color::Default);
    }

    #[test]
    fn apply_sgr_bold_sets_bold_flag() {
        // SGR 1 enables bold.
        let mut buf = make_buf(80, 24);
        buf.apply_sgr(&[1]);
        assert!(buf.current_attr.bold);
    }

    #[test]
    fn apply_sgr_standard_fg_colors_30_to_37() {
        // SGR 30-37 map to Indexed colors 0-7 for foreground.
        let mut buf = make_buf(80, 24);
        buf.apply_sgr(&[31]); // red = index 1
        assert_eq!(buf.current_attr.fg, Color::Indexed(1));
        buf.apply_sgr(&[37]); // white = index 7
        assert_eq!(buf.current_attr.fg, Color::Indexed(7));
    }

    #[test]
    fn apply_sgr_256_color_fg() {
        // SGR 38;5;N selects 256-color foreground N.
        let mut buf = make_buf(80, 24);
        buf.apply_sgr(&[38, 5, 200]);
        assert_eq!(buf.current_attr.fg, Color::Indexed(200));
    }

    #[test]
    fn apply_sgr_truecolor_fg() {
        // SGR 38;2;R;G;B selects RGB foreground.
        let mut buf = make_buf(80, 24);
        buf.apply_sgr(&[38, 2, 10, 20, 30]);
        assert_eq!(buf.current_attr.fg, Color::Rgb(10, 20, 30));
    }

    #[test]
    fn apply_sgr_256_color_bg() {
        // SGR 48;5;N selects 256-color background N.
        let mut buf = make_buf(80, 24);
        buf.apply_sgr(&[48, 5, 100]);
        assert_eq!(buf.current_attr.bg, Color::Indexed(100));
    }

    #[test]
    fn apply_sgr_truecolor_bg() {
        // SGR 48;2;R;G;B selects RGB background.
        let mut buf = make_buf(80, 24);
        buf.apply_sgr(&[48, 2, 50, 60, 70]);
        assert_eq!(buf.current_attr.bg, Color::Rgb(50, 60, 70));
    }

    // --- process_bytes ---

    #[test]
    fn process_bytes_plain_text_appears_on_grid() {
        // ASCII bytes for "Hello" should land starting at (0,0).
        let mut buf = make_buf(80, 24);
        buf.process_bytes(b"Hello");
        assert_eq!(buf.grid[0][0].ch, 'H');
        assert_eq!(buf.grid[0][1].ch, 'e');
        assert_eq!(buf.grid[0][2].ch, 'l');
        assert_eq!(buf.grid[0][3].ch, 'l');
        assert_eq!(buf.grid[0][4].ch, 'o');
        assert_eq!(buf.cursor_col, 5);
    }

    #[test]
    fn process_bytes_erase_display_2j_clears_screen() {
        // \x1b[2J must blank every cell in the grid.
        let mut buf = make_buf(4, 4);
        for row in buf.grid.iter_mut() {
            for cell in row.iter_mut() {
                cell.ch = 'X';
            }
        }
        buf.process_bytes(b"\x1b[2J");
        for row in &buf.grid {
            for cell in row {
                assert_eq!(cell.ch, ' ');
            }
        }
    }

    #[test]
    fn process_bytes_sgr_color_sequence() {
        // \x1b[31m sets fg to red (index 1); \x1b[0m resets it.
        let mut buf = make_buf(80, 24);
        buf.process_bytes(b"\x1b[31mRed\x1b[0m");
        // "Red" characters at columns 0-2 should carry the red attribute.
        assert_eq!(buf.grid[0][0].fg, Color::Indexed(1));
        assert_eq!(buf.grid[0][0].ch, 'R');
        // After reset, current_attr fg is back to Default.
        assert_eq!(buf.current_attr.fg, Color::Default);
    }
}
