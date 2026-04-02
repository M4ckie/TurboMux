pub mod widget;

use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct FileEntry {
    pub path: PathBuf,
    pub name: String,
    pub depth: usize,
    pub is_dir: bool,
    pub expanded: bool,
}

pub fn read_dir_sorted(path: &Path, depth: usize) -> Vec<FileEntry> {
    let entries = match std::fs::read_dir(path) {
        Ok(rd) => rd,
        Err(_) => return vec![],
    };

    let mut items: Vec<FileEntry> = entries
        .filter_map(|e| e.ok())
        .map(|e| {
            let is_dir = e.file_type().map(|ft| ft.is_dir()).unwrap_or(false);
            let name = e.file_name().to_string_lossy().to_string();
            FileEntry {
                path: e.path(),
                name,
                depth,
                is_dir,
                expanded: false,
            }
        })
        .collect();

    // Sort: dirs first, then alphabetical case-insensitive
    items.sort_by(|a, b| {
        b.is_dir.cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    items
}

pub struct FileExplorer {
    #[allow(dead_code)]
    pub root: PathBuf,
    pub entries: Vec<FileEntry>,
    pub selected: usize,
    pub scroll_offset: usize,
}

impl FileExplorer {
    pub fn new(root: PathBuf) -> Self {
        let entries = read_dir_sorted(&root, 0);
        Self {
            root,
            entries,
            selected: 0,
            scroll_offset: 0,
        }
    }

    pub fn move_up(&mut self) {
        self.selected = self.selected.saturating_sub(1);
    }

    pub fn move_down(&mut self) {
        if !self.entries.is_empty() {
            self.selected = (self.selected + 1).min(self.entries.len() - 1);
        }
    }

    pub fn selected_entry(&self) -> Option<&FileEntry> {
        self.entries.get(self.selected)
    }

    pub fn select(&self) -> Option<PathBuf> {
        self.selected_entry().and_then(|e| {
            if e.is_dir { None } else { Some(e.path.clone()) }
        })
    }

    pub fn toggle_expand(&mut self) {
        let Some(entry) = self.entries.get(self.selected).cloned() else { return };
        if !entry.is_dir { return; }

        if entry.expanded {
            // Collapse: remove all children (entries with depth > entry.depth after this index)
            self.entries[self.selected].expanded = false;
            let depth = entry.depth;
            let remove_start = self.selected + 1;
            let mut remove_end = remove_start;
            while remove_end < self.entries.len() && self.entries[remove_end].depth > depth {
                remove_end += 1;
            }
            self.entries.drain(remove_start..remove_end);
            // Clamp selected
            if self.selected >= self.entries.len() && !self.entries.is_empty() {
                self.selected = self.entries.len() - 1;
            }
        } else {
            // Expand: insert children after current entry
            self.entries[self.selected].expanded = true;
            let children = read_dir_sorted(&entry.path, entry.depth + 1);
            let insert_pos = self.selected + 1;
            for (i, child) in children.into_iter().enumerate() {
                self.entries.insert(insert_pos + i, child);
            }
        }
    }

    pub fn ensure_visible(&mut self, visible_height: usize) {
        if visible_height == 0 { return; }
        if self.selected < self.scroll_offset {
            self.scroll_offset = self.selected;
        }
        if self.selected >= self.scroll_offset + visible_height {
            self.scroll_offset = self.selected - visible_height + 1;
        }
    }

    pub fn scroll_up(&mut self) {
        self.scroll_offset = self.scroll_offset.saturating_sub(1);
    }

    pub fn scroll_down(&mut self) {
        if self.scroll_offset < self.entries.len().saturating_sub(1) {
            self.scroll_offset += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    /// Create a unique temporary directory under the system temp dir.
    /// Layout:
    ///   <root>/
    ///     dir_a/
    ///       nested.txt
    ///     dir_b/
    ///     file_alpha.txt
    ///     file_beta.txt
    ///     file_gamma.txt
    fn make_temp_root(suffix: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("turbomux_test_{}", suffix));
        // Start fresh in case a previous run left debris.
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("dir_a")).unwrap();
        fs::create_dir_all(root.join("dir_b")).unwrap();
        fs::File::create(root.join("dir_a").join("nested.txt")).unwrap();
        fs::File::create(root.join("file_alpha.txt")).unwrap();
        fs::File::create(root.join("file_beta.txt")).unwrap();
        fs::File::create(root.join("file_gamma.txt")).unwrap();
        root
    }

    fn cleanup(root: &PathBuf) {
        let _ = fs::remove_dir_all(root);
    }

    // -------------------------------------------------------------------------
    // read_dir_sorted
    // -------------------------------------------------------------------------

    #[test]
    fn read_dir_sorted_dirs_come_before_files() {
        // Directories must appear before files in the returned list.
        let root = make_temp_root("sort_order");
        let entries = read_dir_sorted(&root, 0);

        let dir_end = entries.partition_point(|e| e.is_dir);
        // All entries up to dir_end are dirs; everything after is not.
        assert!(dir_end > 0, "expected at least one dir");
        for e in &entries[..dir_end] {
            assert!(e.is_dir, "expected dir but got file: {}", e.name);
        }
        for e in &entries[dir_end..] {
            assert!(!e.is_dir, "expected file but got dir: {}", e.name);
        }

        cleanup(&root);
    }

    #[test]
    fn read_dir_sorted_alphabetical_within_each_group() {
        // Within dirs-group and files-group entries must be alphabetically sorted.
        let root = make_temp_root("alpha_sort");
        let entries = read_dir_sorted(&root, 0);

        let dir_names: Vec<_> = entries.iter().filter(|e| e.is_dir).map(|e| e.name.to_lowercase()).collect();
        let file_names: Vec<_> = entries.iter().filter(|e| !e.is_dir).map(|e| e.name.to_lowercase()).collect();

        let mut sorted_dirs = dir_names.clone();
        sorted_dirs.sort();
        let mut sorted_files = file_names.clone();
        sorted_files.sort();

        assert_eq!(dir_names, sorted_dirs, "dirs not sorted alphabetically");
        assert_eq!(file_names, sorted_files, "files not sorted alphabetically");

        cleanup(&root);
    }

    #[test]
    fn read_dir_sorted_on_missing_path_returns_empty() {
        // A path that does not exist must return an empty vec without panicking.
        let bogus = PathBuf::from("/tmp/turbomux_does_not_exist_xyzzy");
        let entries = read_dir_sorted(&bogus, 0);
        assert!(entries.is_empty());
    }

    // -------------------------------------------------------------------------
    // move_up / move_down
    // -------------------------------------------------------------------------

    #[test]
    fn move_up_clamps_at_zero() {
        // move_up at the first entry must not underflow.
        let root = make_temp_root("move_up");
        let mut fe = FileExplorer::new(root.clone());
        fe.selected = 0;
        fe.move_up();
        assert_eq!(fe.selected, 0);
        cleanup(&root);
    }

    #[test]
    fn move_down_clamps_at_last_entry() {
        // move_down at the last entry must not exceed len-1.
        let root = make_temp_root("move_down");
        let mut fe = FileExplorer::new(root.clone());
        let last = fe.entries.len() - 1;
        fe.selected = last;
        fe.move_down();
        assert_eq!(fe.selected, last);
        cleanup(&root);
    }

    #[test]
    fn move_down_advances_selection() {
        // move_down from the first entry must advance selected by one.
        let root = make_temp_root("move_down_adv");
        let mut fe = FileExplorer::new(root.clone());
        fe.selected = 0;
        fe.move_down();
        assert_eq!(fe.selected, 1);
        cleanup(&root);
    }

    // -------------------------------------------------------------------------
    // select()
    // -------------------------------------------------------------------------

    #[test]
    fn select_returns_none_for_directory() {
        // Selecting a directory entry must return None.
        let root = make_temp_root("select_dir");
        let mut fe = FileExplorer::new(root.clone());
        // The first entry after sort is a dir (dir_a).
        fe.selected = 0;
        assert!(fe.entries[0].is_dir, "test assumption: first entry is a dir");
        assert!(fe.select().is_none());
        cleanup(&root);
    }

    #[test]
    fn select_returns_path_for_file() {
        // Selecting a file entry must return Some with its path.
        let root = make_temp_root("select_file");
        let mut fe = FileExplorer::new(root.clone());
        // Find the first file entry.
        let file_idx = fe.entries.iter().position(|e| !e.is_dir)
            .expect("test setup must include at least one file");
        fe.selected = file_idx;
        let result = fe.select();
        assert!(result.is_some(), "select() should return Some for a file");
        assert!(result.unwrap().is_file());
        cleanup(&root);
    }

    // -------------------------------------------------------------------------
    // toggle_expand
    // -------------------------------------------------------------------------

    #[test]
    fn toggle_expand_on_dir_inserts_children() {
        // Expanding a directory must insert its children immediately after it.
        let root = make_temp_root("expand");
        let mut fe = FileExplorer::new(root.clone());

        let dir_idx = fe.entries.iter().position(|e| e.is_dir && e.name == "dir_a")
            .expect("dir_a must exist");
        let count_before = fe.entries.len();

        fe.selected = dir_idx;
        fe.toggle_expand();

        assert!(fe.entries[dir_idx].expanded, "dir_a should be marked expanded");
        assert!(
            fe.entries.len() > count_before,
            "expanding a non-empty dir must add entries"
        );
        // The first inserted child must have depth = parent_depth + 1
        let child = &fe.entries[dir_idx + 1];
        assert_eq!(child.depth, fe.entries[dir_idx].depth + 1);

        cleanup(&root);
    }

    #[test]
    fn toggle_expand_on_expanded_dir_removes_children() {
        // Collapsing an already-expanded directory must remove all its children.
        let root = make_temp_root("collapse");
        let mut fe = FileExplorer::new(root.clone());

        let dir_idx = fe.entries.iter().position(|e| e.is_dir && e.name == "dir_a")
            .expect("dir_a must exist");
        fe.selected = dir_idx;
        fe.toggle_expand(); // expand
        let count_expanded = fe.entries.len();

        fe.selected = dir_idx; // re-select in case it moved
        fe.toggle_expand(); // collapse
        let count_collapsed = fe.entries.len();

        assert!(!fe.entries[dir_idx].expanded, "dir_a should be marked collapsed");
        assert!(
            count_collapsed < count_expanded,
            "collapsing must remove child entries"
        );

        cleanup(&root);
    }

    #[test]
    fn toggle_expand_on_file_is_a_noop() {
        // Calling toggle_expand on a file must not mutate entries.
        let root = make_temp_root("expand_file_noop");
        let mut fe = FileExplorer::new(root.clone());

        let file_idx = fe.entries.iter().position(|e| !e.is_dir)
            .expect("must have at least one file");
        fe.selected = file_idx;
        let count_before = fe.entries.len();
        fe.toggle_expand();
        assert_eq!(fe.entries.len(), count_before);

        cleanup(&root);
    }

    // -------------------------------------------------------------------------
    // ensure_visible
    // -------------------------------------------------------------------------

    #[test]
    fn ensure_visible_scrolls_down_when_selected_is_below_viewport() {
        // When selected is past the bottom of the viewport, scroll_offset must advance.
        let root = make_temp_root("scroll_down");
        let mut fe = FileExplorer::new(root.clone());
        fe.selected = 4;
        fe.scroll_offset = 0;
        fe.ensure_visible(3); // viewport shows rows 0-2
        assert!(
            fe.scroll_offset > 0,
            "scroll_offset should have moved to keep selected in view"
        );
        // selected must be within [scroll_offset, scroll_offset + visible_height)
        assert!(fe.selected >= fe.scroll_offset);
        assert!(fe.selected < fe.scroll_offset + 3);
        cleanup(&root);
    }

    #[test]
    fn ensure_visible_scrolls_up_when_selected_is_above_viewport() {
        // When selected is above the viewport, scroll_offset must shrink.
        let root = make_temp_root("scroll_up");
        let mut fe = FileExplorer::new(root.clone());
        fe.scroll_offset = 4;
        fe.selected = 1; // above current viewport
        fe.ensure_visible(3);
        assert_eq!(
            fe.scroll_offset, 1,
            "scroll_offset must equal selected when scrolling up"
        );
        cleanup(&root);
    }

    #[test]
    fn ensure_visible_does_nothing_when_already_in_view() {
        // When selected is already visible, scroll_offset must not change.
        let root = make_temp_root("scroll_noop");
        let mut fe = FileExplorer::new(root.clone());
        fe.scroll_offset = 0;
        fe.selected = 2;
        fe.ensure_visible(10);
        assert_eq!(fe.scroll_offset, 0);
        cleanup(&root);
    }

    #[test]
    fn ensure_visible_zero_height_is_a_noop() {
        // ensure_visible with height=0 must not change scroll_offset.
        let root = make_temp_root("scroll_zero_height");
        let mut fe = FileExplorer::new(root.clone());
        fe.scroll_offset = 2;
        fe.selected = 0;
        fe.ensure_visible(0);
        assert_eq!(fe.scroll_offset, 2);
        cleanup(&root);
    }

    // -------------------------------------------------------------------------
    // scroll_up / scroll_down (viewport scroll, not selection)
    // -------------------------------------------------------------------------

    #[test]
    fn scroll_up_decrements_offset() {
        let root = make_temp_root("scroll_up_dec");
        let mut fe = FileExplorer::new(root.clone());
        fe.scroll_offset = 2;
        fe.scroll_up();
        assert_eq!(fe.scroll_offset, 1);
        cleanup(&root);
    }

    #[test]
    fn scroll_up_at_zero_stays_zero() {
        let root = make_temp_root("scroll_up_zero");
        let mut fe = FileExplorer::new(root.clone());
        fe.scroll_offset = 0;
        fe.scroll_up();
        assert_eq!(fe.scroll_offset, 0);
        cleanup(&root);
    }

    #[test]
    fn scroll_down_increments_offset() {
        let root = make_temp_root("scroll_down_inc");
        let mut fe = FileExplorer::new(root.clone());
        // entries has 5 items (2 dirs + 3 files); set offset to 0
        fe.scroll_offset = 0;
        fe.scroll_down();
        assert_eq!(fe.scroll_offset, 1);
        cleanup(&root);
    }

    #[test]
    fn scroll_down_at_max_stays_clamped() {
        let root = make_temp_root("scroll_down_max");
        let mut fe = FileExplorer::new(root.clone());
        let max = fe.entries.len().saturating_sub(1);
        fe.scroll_offset = max;
        fe.scroll_down();
        assert_eq!(fe.scroll_offset, max);
        cleanup(&root);
    }

    #[test]
    fn scroll_down_empty_entries_does_not_panic() {
        // An explorer with no entries must not panic on scroll_down.
        let root = make_temp_root("scroll_down_empty");
        let mut fe = FileExplorer::new(root.clone());
        fe.entries.clear();
        fe.scroll_offset = 0;
        fe.scroll_down(); // must not panic
        assert_eq!(fe.scroll_offset, 0);
        cleanup(&root);
    }
}
