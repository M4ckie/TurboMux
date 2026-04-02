use std::path::{Path, PathBuf};
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use crate::config::EditorConfig;
use crate::pty::PaneId;

pub struct EditorTab {
    pub file_path: PathBuf,
    pub pane_id: PaneId,
    pub title: String,
}

#[allow(dead_code)]
pub enum SplitTree {
    Leaf(PaneId),
    HSplit { left: Box<SplitTree>, right: Box<SplitTree>, ratio: f32 },
    VSplit { top: Box<SplitTree>, bottom: Box<SplitTree>, ratio: f32 },
}

impl SplitTree {
    pub fn compute_rects(&self, area: Rect) -> Vec<(PaneId, Rect)> {
        match self {
            SplitTree::Leaf(id) => vec![(*id, area)],
            SplitTree::HSplit { left, right, ratio } => {
                let left_width = (area.width as f32 * ratio) as u16;
                let right_width = area.width.saturating_sub(left_width);
                let chunks = Layout::default()
                    .direction(Direction::Horizontal)
                    .constraints([Constraint::Length(left_width), Constraint::Length(right_width)])
                    .split(area);
                let mut result = left.compute_rects(chunks[0]);
                result.extend(right.compute_rects(chunks[1]));
                result
            }
            SplitTree::VSplit { top, bottom, ratio } => {
                let top_height = (area.height as f32 * ratio) as u16;
                let bottom_height = area.height.saturating_sub(top_height);
                let chunks = Layout::default()
                    .direction(Direction::Vertical)
                    .constraints([Constraint::Length(top_height), Constraint::Length(bottom_height)])
                    .split(area);
                let mut result = top.compute_rects(chunks[0]);
                result.extend(bottom.compute_rects(chunks[1]));
                result
            }
        }
    }
}

pub struct EditorManager {
    pub tabs: Vec<EditorTab>,
    pub active_tab: Option<usize>,
    pub split_tree: Option<SplitTree>,
    pub config: EditorConfig,
}

impl EditorManager {
    pub fn new(config: EditorConfig) -> Self {
        Self {
            tabs: vec![],
            active_tab: None,
            split_tree: None,
            config,
        }
    }

    pub fn find_tab_by_path(&self, path: &Path) -> Option<usize> {
        self.tabs.iter().position(|t| t.file_path == path)
    }

    pub fn add_tab(&mut self, path: PathBuf, pane_id: PaneId) -> usize {
        let title = path.file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| path.to_string_lossy().to_string());
        self.tabs.push(EditorTab { file_path: path, pane_id, title });
        let idx = self.tabs.len() - 1;
        self.active_tab = Some(idx);
        // Update split tree to single leaf for active pane
        self.split_tree = Some(SplitTree::Leaf(pane_id));
        idx
    }

    pub fn switch_tab(&mut self, index: usize) {
        if index < self.tabs.len() {
            self.active_tab = Some(index);
            self.split_tree = Some(SplitTree::Leaf(self.tabs[index].pane_id));
        }
    }

    pub fn close_tab(&mut self, index: usize) -> Option<PaneId> {
        if index >= self.tabs.len() { return None; }
        let tab = self.tabs.remove(index);
        let pane_id = tab.pane_id;

        if self.tabs.is_empty() {
            self.active_tab = None;
            self.split_tree = None;
        } else {
            let new_active = if index >= self.tabs.len() {
                self.tabs.len() - 1
            } else {
                index
            };
            self.active_tab = Some(new_active);
            self.split_tree = Some(SplitTree::Leaf(self.tabs[new_active].pane_id));
        }

        Some(pane_id)
    }

    pub fn active_pane_id(&self) -> Option<PaneId> {
        self.active_tab.and_then(|i| self.tabs.get(i).map(|t| t.pane_id))
    }

    pub fn compute_editor_rects(&self, area: Rect) -> Vec<(PaneId, Rect)> {
        match &self.split_tree {
            Some(tree) => tree.compute_rects(area),
            None => vec![],
        }
    }

    pub fn owns_pane(&self, pane_id: PaneId) -> bool {
        self.tabs.iter().any(|t| t.pane_id == pane_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::layout::Rect;

    fn make_manager() -> EditorManager {
        // Build an EditorManager without touching environment variables.
        let cfg = crate::config::EditorConfig {
            command: "vim".to_string(),
            editor_name: "vim".to_string(),
            base_args: vec![],
        };
        EditorManager::new(cfg)
    }

    // --- add_tab ---

    #[test]
    fn add_tab_creates_tab_and_sets_active() {
        // After add_tab the manager has one tab and active_tab points to it.
        let mut mgr = make_manager();
        let idx = mgr.add_tab(PathBuf::from("/tmp/foo.rs"), 1);
        assert_eq!(idx, 0);
        assert_eq!(mgr.tabs.len(), 1);
        assert_eq!(mgr.active_tab, Some(0));
        assert_eq!(mgr.tabs[0].pane_id, 1);
    }

    #[test]
    fn add_tab_second_tab_becomes_active() {
        // The most recently added tab is always the active one.
        let mut mgr = make_manager();
        mgr.add_tab(PathBuf::from("/tmp/a.rs"), 10);
        let idx = mgr.add_tab(PathBuf::from("/tmp/b.rs"), 20);
        assert_eq!(idx, 1);
        assert_eq!(mgr.active_tab, Some(1));
    }

    #[test]
    fn add_tab_derives_title_from_filename() {
        // The title should be just the file name component, not the full path.
        let mut mgr = make_manager();
        mgr.add_tab(PathBuf::from("/some/deep/path/main.rs"), 1);
        assert_eq!(mgr.tabs[0].title, "main.rs");
    }

    #[test]
    fn add_tab_sets_split_tree_to_leaf_of_pane() {
        // After add_tab the split_tree must be a Leaf holding the new pane_id.
        let mut mgr = make_manager();
        mgr.add_tab(PathBuf::from("/tmp/x.rs"), 42);
        match &mgr.split_tree {
            Some(SplitTree::Leaf(id)) => assert_eq!(*id, 42),
            _ => panic!("expected SplitTree::Leaf"),
        }
    }

    // --- find_tab_by_path ---

    #[test]
    fn find_tab_by_path_returns_correct_index() {
        // The index of the tab whose path matches should be returned.
        let mut mgr = make_manager();
        mgr.add_tab(PathBuf::from("/tmp/a.rs"), 1);
        mgr.add_tab(PathBuf::from("/tmp/b.rs"), 2);
        let idx = mgr.find_tab_by_path(Path::new("/tmp/b.rs"));
        assert_eq!(idx, Some(1));
    }

    #[test]
    fn find_tab_by_path_returns_none_for_unknown_path() {
        // A path that was never added must return None.
        let mut mgr = make_manager();
        mgr.add_tab(PathBuf::from("/tmp/a.rs"), 1);
        assert_eq!(mgr.find_tab_by_path(Path::new("/tmp/nope.rs")), None);
    }

    // --- close_tab ---

    #[test]
    fn close_tab_removes_and_returns_pane_id() {
        // close_tab must remove the tab from the list and return its pane_id.
        let mut mgr = make_manager();
        mgr.add_tab(PathBuf::from("/tmp/a.rs"), 55);
        let pane_id = mgr.close_tab(0);
        assert_eq!(pane_id, Some(55));
        assert!(mgr.tabs.is_empty());
    }

    #[test]
    fn close_tab_when_empty_returns_none() {
        // Closing an index that does not exist returns None without panicking.
        let mut mgr = make_manager();
        assert_eq!(mgr.close_tab(0), None);
    }

    #[test]
    fn close_tab_adjusts_active_to_last_remaining() {
        // When the last tab is closed, active_tab becomes None.
        // When closing the active tab and a previous one remains, the index steps back.
        let mut mgr = make_manager();
        mgr.add_tab(PathBuf::from("/tmp/a.rs"), 1);
        mgr.add_tab(PathBuf::from("/tmp/b.rs"), 2);
        // active is 1 (b.rs); close it — the remaining tab is at index 0.
        mgr.close_tab(1);
        assert_eq!(mgr.active_tab, Some(0));
    }

    #[test]
    fn close_tab_sets_active_none_when_all_tabs_gone() {
        // With no tabs remaining, active_tab must be None.
        let mut mgr = make_manager();
        mgr.add_tab(PathBuf::from("/tmp/a.rs"), 1);
        mgr.close_tab(0);
        assert_eq!(mgr.active_tab, None);
    }

    // --- active_pane_id ---

    #[test]
    fn active_pane_id_returns_pane_of_active_tab() {
        // active_pane_id should reflect the pane_id of the active tab.
        let mut mgr = make_manager();
        mgr.add_tab(PathBuf::from("/tmp/a.rs"), 99);
        assert_eq!(mgr.active_pane_id(), Some(99));
    }

    // --- owns_pane ---

    #[test]
    fn owns_pane_returns_true_for_registered_pane() {
        let mut mgr = make_manager();
        mgr.add_tab(PathBuf::from("/tmp/a.rs"), 7);
        assert!(mgr.owns_pane(7));
    }

    #[test]
    fn owns_pane_returns_false_for_unknown_pane() {
        // A pane_id that was never added must return false.
        let mut mgr = make_manager();
        mgr.add_tab(PathBuf::from("/tmp/a.rs"), 7);
        assert!(!mgr.owns_pane(999));
    }

    // --- SplitTree::compute_rects ---

    #[test]
    fn split_tree_leaf_compute_rects_returns_single_rect() {
        // A Leaf node must return exactly one (pane_id, rect) pair matching the area.
        let tree = SplitTree::Leaf(5);
        let area = Rect::new(0, 0, 100, 40);
        let rects = tree.compute_rects(area);
        assert_eq!(rects.len(), 1);
        assert_eq!(rects[0].0, 5);
        assert_eq!(rects[0].1, area);
    }

    #[test]
    fn split_tree_hsplit_compute_rects_returns_two_rects() {
        // An HSplit node must produce exactly two rects covering the full width.
        let tree = SplitTree::HSplit {
            left: Box::new(SplitTree::Leaf(1)),
            right: Box::new(SplitTree::Leaf(2)),
            ratio: 0.5,
        };
        let area = Rect::new(0, 0, 100, 40);
        let rects = tree.compute_rects(area);
        assert_eq!(rects.len(), 2);
        // Left pane uses the left half.
        assert_eq!(rects[0].0, 1);
        assert!(rects[0].1.width > 0);
        // Right pane uses the right half.
        assert_eq!(rects[1].0, 2);
        assert!(rects[1].1.width > 0);
        // Combined widths should equal the total area width.
        assert_eq!(rects[0].1.width + rects[1].1.width, area.width);
    }

    #[test]
    fn split_tree_hsplit_ratio_controls_proportions() {
        // A ratio of 0.25 gives the left pane 25 % of the width.
        let tree = SplitTree::HSplit {
            left: Box::new(SplitTree::Leaf(1)),
            right: Box::new(SplitTree::Leaf(2)),
            ratio: 0.25,
        };
        let area = Rect::new(0, 0, 100, 40);
        let rects = tree.compute_rects(area);
        assert_eq!(rects[0].1.width, 25);
        assert_eq!(rects[1].1.width, 75);
    }
}
