use std::path::{Path, PathBuf};

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Widget};

/// Directories to skip during the file walk.
const SKIP_DIRS: &[&str] = &[".git", "target", "node_modules"];

pub struct FileFinder {
    pub input: String,
    pub all_files: Vec<PathBuf>,
    /// Filtered results sorted by score descending: (score, path).
    pub filtered: Vec<(i64, PathBuf)>,
    pub selected: usize,
    pub visible: bool,
}

impl FileFinder {
    pub fn new() -> Self {
        Self {
            input: String::new(),
            all_files: Vec::new(),
            filtered: Vec::new(),
            selected: 0,
            visible: false,
        }
    }

    /// Walk `root` recursively, skipping SKIP_DIRS, and populate `all_files`.
    /// Sets `visible = true` and resets input/selection.
    pub fn open(&mut self, root: &Path) {
        self.input.clear();
        self.selected = 0;
        self.all_files.clear();
        walk_dir(root, &mut self.all_files);
        self.refilter();
        self.visible = true;
    }

    pub fn close(&mut self) {
        self.visible = false;
    }

    pub fn push_char(&mut self, c: char) {
        self.input.push(c);
        self.refilter();
    }

    pub fn pop_char(&mut self) {
        self.input.pop();
        self.refilter();
    }

    pub fn move_up(&mut self) {
        self.selected = self.selected.saturating_sub(1);
    }

    pub fn move_down(&mut self) {
        if !self.filtered.is_empty() {
            self.selected = (self.selected + 1).min(self.filtered.len() - 1);
        }
    }

    /// Returns the path at the current selection, if any.
    pub fn confirm(&self) -> Option<PathBuf> {
        self.filtered.get(self.selected).map(|(_, p)| p.clone())
    }

    pub fn refilter(&mut self) {
        let query = self.input.to_lowercase();
        if query.is_empty() {
            // Empty query: show all files with score 0, preserving walk order.
            self.filtered = self.all_files.iter()
                .map(|p| (0i64, p.clone()))
                .collect();
        } else {
            // Score each file and keep only those with a positive score.
            let mut scored: Vec<(i64, PathBuf)> = self.all_files.iter()
                .filter_map(|p| {
                    let name = p.to_string_lossy().to_lowercase();
                    let score = fuzzy_score(&name, &query);
                    if score > 0 {
                        Some((score, p.clone()))
                    } else {
                        None
                    }
                })
                .collect();
            // Sort descending by score (highest score first).
            scored.sort_by(|a, b| b.0.cmp(&a.0));
            self.filtered = scored;
        }

        // Clamp selection to valid range.
        if self.filtered.is_empty() {
            self.selected = 0;
        } else {
            self.selected = self.selected.min(self.filtered.len() - 1);
        }
    }

    /// Render the overlay centered at 70% width / 60% height over `area`.
    pub fn render(&self, area: Rect, buf: &mut Buffer, root: &Path) {
        if !self.visible {
            return;
        }

        // Compute centered popup: 70% width, 60% height.
        let popup_width = (area.width as f32 * 0.70) as u16;
        let popup_height = (area.height as f32 * 0.60) as u16;
        let popup_x = area.x + (area.width.saturating_sub(popup_width)) / 2;
        let popup_y = area.y + (area.height.saturating_sub(popup_height)) / 2;
        let popup_rect = Rect::new(popup_x, popup_y, popup_width, popup_height);

        // Clear background.
        Clear.render(popup_rect, buf);

        // Draw border.
        let block = Block::default()
            .borders(Borders::ALL)
            .title(" File Finder ")
            .border_style(Style::default().fg(Color::Cyan));
        let inner = block.inner(popup_rect);
        block.render(popup_rect, buf);

        if inner.height < 2 || inner.width < 4 {
            return;
        }

        // Input line (first row of inner).
        let input_line = format!("> {}_", self.input);
        let input_style = Style::default().fg(Color::Yellow);
        buf.set_string(inner.x, inner.y, &input_line, input_style);

        // File list (remaining rows).
        let list_area = Rect::new(inner.x, inner.y + 1, inner.width, inner.height.saturating_sub(1));

        for (i, (_, path)) in self.filtered.iter().enumerate() {
            if i as u16 >= list_area.height {
                break;
            }
            let y = list_area.y + i as u16;
            let is_selected = i == self.selected;

            // Display path relative to root when possible.
            let display = path.strip_prefix(root)
                .unwrap_or(path)
                .to_string_lossy()
                .to_string();

            let row_style = if is_selected {
                Style::default().fg(Color::Black).bg(Color::White).add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(Color::White)
            };

            let line = Line::from(vec![
                Span::styled(format!("  {}", display), row_style),
            ]);
            buf.set_line(list_area.x, y, &line, list_area.width);

            // Fill remaining width with highlight when selected.
            if is_selected {
                let content_len = 2 + display.len();
                for x in (list_area.x + content_len as u16)..(list_area.x + list_area.width) {
                    buf.set_string(x, y, " ", row_style);
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Directory walk
// ---------------------------------------------------------------------------

fn walk_dir(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = path.file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();

        if path.is_dir() {
            if SKIP_DIRS.contains(&name.as_str()) {
                continue;
            }
            walk_dir(&path, out);
        } else {
            out.push(path);
        }
    }
}

// ---------------------------------------------------------------------------
// Fuzzy scorer
// ---------------------------------------------------------------------------

/// Score `haystack` against `needle` (both already lowercased).
///
/// Scoring tiers:
///   - Exact substring match in the file name component: 10_000
///   - Exact substring match in the full path: 5_000
///   - Consecutive matched characters: +100 per consecutive pair
///   - Scattered matches (all chars present in order): 1 per matched char
///
/// Returns 0 if not all needle characters appear in haystack in order.
fn fuzzy_score(haystack: &str, needle: &str) -> i64 {
    if needle.is_empty() {
        return 1;
    }

    // Check all needle chars appear in order (subsequence check).
    if !is_subsequence(haystack, needle) {
        return 0;
    }

    let mut score: i64 = 0;

    // Bonus: exact substring in the full path.
    if haystack.contains(needle) {
        score += 5_000;

        // Extra bonus if the match is in the file-name component.
        let filename = haystack.rsplit('/').next().unwrap_or(haystack);
        if filename.contains(needle) {
            score += 5_000;
        }
    }

    // Consecutive character bonus: find best contiguous run of needle chars.
    score += consecutive_bonus(haystack, needle);

    // Base scatter score: one point per matched character.
    score += needle.len() as i64;

    score
}

/// Returns true if every character of `needle` appears in `haystack` in order.
fn is_subsequence(haystack: &str, needle: &str) -> bool {
    let mut it = haystack.chars();
    'outer: for nc in needle.chars() {
        loop {
            match it.next() {
                Some(hc) if hc == nc => continue 'outer,
                Some(_) => continue,
                None => return false,
            }
        }
    }
    true
}

/// Bonus for runs of consecutive matched characters.
/// For each run of length k, adds 100 * (k - 1).
fn consecutive_bonus(haystack: &str, needle: &str) -> i64 {
    let h_chars: Vec<char> = haystack.chars().collect();
    let n_chars: Vec<char> = needle.chars().collect();

    // Find a greedy match and count consecutive runs.
    let mut hi = 0;
    let mut bonus: i64 = 0;
    let mut run_len: usize = 0;
    let mut prev_matched_hi: Option<usize> = None;

    for &nc in &n_chars {
        while hi < h_chars.len() && h_chars[hi] != nc {
            hi += 1;
        }
        if hi < h_chars.len() {
            if let Some(prev) = prev_matched_hi {
                if hi == prev + 1 {
                    run_len += 1;
                    bonus += 100 * run_len as i64;
                } else {
                    run_len = 0;
                }
            }
            prev_matched_hi = Some(hi);
            hi += 1;
        }
    }

    bonus
}

// ---------------------------------------------------------------------------
// Unit tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn make_temp_tree() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();

        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(root.join("src/main.rs"), "fn main() {}").unwrap();
        fs::write(root.join("src/lib.rs"), "").unwrap();
        fs::write(root.join("Cargo.toml"), "[package]").unwrap();

        // Should be excluded.
        fs::create_dir_all(root.join(".git")).unwrap();
        fs::write(root.join(".git/HEAD"), "ref: refs/heads/main").unwrap();
        fs::create_dir_all(root.join("target/debug")).unwrap();
        fs::write(root.join("target/debug/binary"), "").unwrap();
        fs::create_dir_all(root.join("node_modules/@foo")).unwrap();
        fs::write(root.join("node_modules/@foo/index.js"), "").unwrap();

        dir
    }

    // ── construction ──────────────────────────────────────────────────────────

    #[test]
    fn new_starts_not_visible() {
        let ff = FileFinder::new();
        assert!(!ff.visible);
    }

    #[test]
    fn new_starts_with_empty_input() {
        let ff = FileFinder::new();
        assert!(ff.input.is_empty());
    }

    #[test]
    fn new_starts_with_empty_all_files() {
        let ff = FileFinder::new();
        assert!(ff.all_files.is_empty());
    }

    // ── open ──────────────────────────────────────────────────────────────────

    #[test]
    fn open_populates_all_files() {
        let dir = make_temp_tree();
        let mut ff = FileFinder::new();
        ff.open(dir.path());
        // Expect src/main.rs, src/lib.rs, Cargo.toml — 3 files.
        assert_eq!(ff.all_files.len(), 3, "expected 3 files, got {:?}", ff.all_files);
    }

    #[test]
    fn open_sets_visible() {
        let dir = make_temp_tree();
        let mut ff = FileFinder::new();
        ff.open(dir.path());
        assert!(ff.visible);
    }

    #[test]
    fn open_resets_input() {
        let dir = make_temp_tree();
        let mut ff = FileFinder::new();
        ff.input = "leftover".to_string();
        ff.open(dir.path());
        assert!(ff.input.is_empty());
    }

    #[test]
    fn open_resets_selection() {
        let dir = make_temp_tree();
        let mut ff = FileFinder::new();
        ff.selected = 99;
        ff.open(dir.path());
        assert_eq!(ff.selected, 0);
    }

    // ── excluded directories ──────────────────────────────────────────────────

    #[test]
    fn git_directory_excluded() {
        let dir = make_temp_tree();
        let mut ff = FileFinder::new();
        ff.open(dir.path());
        for (_, p) in &ff.filtered {
            assert!(
                !p.to_string_lossy().contains("/.git/"),
                ".git file leaked: {:?}",
                p
            );
        }
    }

    #[test]
    fn target_directory_excluded() {
        let dir = make_temp_tree();
        let mut ff = FileFinder::new();
        ff.open(dir.path());
        for (_, p) in &ff.filtered {
            assert!(
                !p.to_string_lossy().contains("/target/"),
                "target file leaked: {:?}",
                p
            );
        }
    }

    #[test]
    fn node_modules_directory_excluded() {
        let dir = make_temp_tree();
        let mut ff = FileFinder::new();
        ff.open(dir.path());
        for (_, p) in &ff.filtered {
            assert!(
                !p.to_string_lossy().contains("/node_modules/"),
                "node_modules file leaked: {:?}",
                p
            );
        }
    }

    // ── push_char / pop_char ─────────────────────────────────────────────────

    #[test]
    fn push_char_filters_results_for_main() {
        let dir = make_temp_tree();
        let mut ff = FileFinder::new();
        ff.open(dir.path());
        let before = ff.filtered.len();
        for c in "main".chars() {
            ff.push_char(c);
        }
        // "main" should match main.rs but not lib.rs or Cargo.toml.
        assert!(ff.filtered.len() < before, "expected fewer results after typing 'main'");
        for (_, p) in &ff.filtered {
            let name = p.to_string_lossy().to_lowercase();
            assert!(name.contains("main"), "unexpected result: {:?}", p);
        }
    }

    #[test]
    fn pop_char_broadens_results() {
        let dir = make_temp_tree();
        let mut ff = FileFinder::new();
        ff.open(dir.path());
        let baseline = ff.filtered.len();
        for c in "main".chars() {
            ff.push_char(c);
        }
        let narrowed = ff.filtered.len();
        ff.pop_char(); // "mai"
        ff.pop_char(); // "ma"
        ff.pop_char(); // "m"
        ff.pop_char(); // ""
        assert_eq!(ff.filtered.len(), baseline, "pop_char should restore full list on empty query");
        assert!(narrowed <= baseline);
    }

    // ── empty query ───────────────────────────────────────────────────────────

    #[test]
    fn empty_query_shows_all_files() {
        let dir = make_temp_tree();
        let mut ff = FileFinder::new();
        ff.open(dir.path());
        assert_eq!(ff.filtered.len(), ff.all_files.len());
    }

    // ── confirm ───────────────────────────────────────────────────────────────

    #[test]
    fn confirm_returns_selected_path() {
        let dir = make_temp_tree();
        let mut ff = FileFinder::new();
        ff.open(dir.path());
        assert!(ff.confirm().is_some());
        let returned = ff.confirm().unwrap();
        assert_eq!(returned, ff.filtered[0].1);
    }

    #[test]
    fn confirm_on_empty_filtered_returns_none() {
        let mut ff = FileFinder::new();
        // Don't call open -- filtered stays empty.
        assert_eq!(ff.confirm(), None);
    }

    // ── move_up / move_down ──────────────────────────────────────────────────

    #[test]
    fn move_down_advances_selection() {
        let dir = make_temp_tree();
        let mut ff = FileFinder::new();
        ff.open(dir.path());
        ff.move_down();
        assert_eq!(ff.selected, 1);
    }

    #[test]
    fn move_down_clamps_at_last() {
        let dir = make_temp_tree();
        let mut ff = FileFinder::new();
        ff.open(dir.path());
        let last = ff.filtered.len() - 1;
        ff.selected = last;
        ff.move_down();
        assert_eq!(ff.selected, last);
    }

    #[test]
    fn move_up_clamps_at_zero() {
        let dir = make_temp_tree();
        let mut ff = FileFinder::new();
        ff.open(dir.path());
        ff.selected = 0;
        ff.move_up();
        assert_eq!(ff.selected, 0);
    }

    #[test]
    fn move_up_decrements_selection() {
        let dir = make_temp_tree();
        let mut ff = FileFinder::new();
        ff.open(dir.path());
        ff.selected = 2;
        ff.move_up();
        assert_eq!(ff.selected, 1);
    }

    // ── close ─────────────────────────────────────────────────────────────────

    #[test]
    fn close_sets_not_visible() {
        let dir = make_temp_tree();
        let mut ff = FileFinder::new();
        ff.open(dir.path());
        ff.close();
        assert!(!ff.visible);
    }
}
