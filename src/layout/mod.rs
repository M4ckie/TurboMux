use ratatui::layout::{Constraint, Direction, Layout, Rect};

pub mod tab_bar;
pub mod sidebar;
pub mod editor_area;
pub mod bottom_panel;

pub struct LayoutState {
    pub sidebar_visible: bool,
    pub sidebar_width_percent: u16,
    pub bottom_panel_visible: bool,
    pub bottom_panel_height_percent: u16,
}

impl Default for LayoutState {
    fn default() -> Self {
        Self {
            sidebar_visible: true,
            sidebar_width_percent: 20,
            bottom_panel_visible: true,
            bottom_panel_height_percent: 50,
        }
    }
}

pub struct LayoutRegions {
    pub tab_bar: Rect,
    pub sidebar: Option<Rect>,
    pub editor_area: Rect,
    pub bottom_panel: Option<Rect>,
    pub status_bar: Rect,
}

impl LayoutState {
    /// Apply optional overrides from a loaded config file.
    /// Only fields that are `Some` are applied; `None` fields keep the default.
    pub fn apply_config(
        &mut self,
        sidebar_width: Option<u16>,
        sidebar_visible: Option<bool>,
        bottom_panel_height: Option<u16>,
        bottom_panel_visible: Option<bool>,
    ) {
        if let Some(w) = sidebar_width {
            // Clamp to a sane 1–99 range so the layout never collapses.
            self.sidebar_width_percent = w.clamp(1, 99);
        }
        if let Some(v) = sidebar_visible {
            self.sidebar_visible = v;
        }
        if let Some(h) = bottom_panel_height {
            self.bottom_panel_height_percent = h.clamp(1, 99);
        }
        if let Some(v) = bottom_panel_visible {
            self.bottom_panel_visible = v;
        }
    }

    pub fn compute_regions(&self, area: Rect) -> LayoutRegions {
        // 1. Split vertical: [tab_bar=1 row, middle, status_bar=1 row]
        let outer = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(1), Constraint::Min(0), Constraint::Length(1)])
            .split(area);
        let tab_bar = outer[0];
        let rest = outer[1];
        let status_bar = outer[2];

        // 2. Split rest vertical: [main, bottom_panel] if bottom visible
        let (main_area, bottom_panel) = if self.bottom_panel_visible {
            let v = Layout::default()
                .direction(Direction::Vertical)
                .constraints([
                    Constraint::Percentage(100 - self.bottom_panel_height_percent),
                    Constraint::Percentage(self.bottom_panel_height_percent),
                ])
                .split(rest);
            (v[0], Some(v[1]))
        } else {
            (rest, None)
        };

        // 3. Split main horizontal: [sidebar, editor] if sidebar visible
        let (sidebar, editor_area) = if self.sidebar_visible {
            let h = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([
                    Constraint::Percentage(self.sidebar_width_percent),
                    Constraint::Percentage(100 - self.sidebar_width_percent),
                ])
                .split(main_area);
            (Some(h[0]), h[1])
        } else {
            (None, main_area)
        };

        LayoutRegions { tab_bar, sidebar, editor_area, bottom_panel, status_bar }
    }

    pub fn toggle_sidebar(&mut self) {
        self.sidebar_visible = !self.sidebar_visible;
    }

    pub fn toggle_bottom_panel(&mut self) {
        self.bottom_panel_visible = !self.bottom_panel_visible;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::layout::Rect;

    fn rect(w: u16, h: u16) -> Rect {
        Rect { x: 0, y: 0, width: w, height: h }
    }

    #[test]
    fn default_state_produces_all_four_regions() {
        // All four regions must be Some with a full-size area.
        let state = LayoutState::default();
        let regions = state.compute_regions(rect(100, 40));

        assert!(regions.sidebar.is_some(), "sidebar should be visible by default");
        assert!(regions.bottom_panel.is_some(), "bottom_panel should be visible by default");
        // editor_area is always present (non-Option)
        assert!(regions.editor_area.width > 0);
    }

    #[test]
    fn tab_bar_is_always_one_row_tall() {
        // Tab bar height must equal 1 regardless of other visibility flags.
        let area = rect(100, 40);

        let mut state = LayoutState::default();
        assert_eq!(state.compute_regions(area).tab_bar.height, 1);

        state.toggle_sidebar();
        assert_eq!(state.compute_regions(area).tab_bar.height, 1);

        state.toggle_bottom_panel();
        assert_eq!(state.compute_regions(area).tab_bar.height, 1);
    }

    #[test]
    fn toggle_sidebar_off_hides_sidebar_and_editor_fills_width() {
        // sidebar becomes None and editor_area takes the full horizontal space.
        let area = rect(100, 40);
        let mut state = LayoutState::default();
        state.toggle_sidebar();

        let regions = state.compute_regions(area);

        assert!(regions.sidebar.is_none(), "sidebar should be None after toggle");
        // editor_area should span the full width of the area
        assert_eq!(regions.editor_area.x, area.x);
        assert_eq!(regions.editor_area.width, area.width);
    }

    #[test]
    fn toggle_bottom_panel_off_hides_bottom_panel_and_main_fills_height() {
        // bottom_panel becomes None and the combined main area fills the remaining height.
        let area = rect(100, 40);
        let mut state = LayoutState::default();
        state.toggle_bottom_panel();

        let regions = state.compute_regions(area);

        assert!(regions.bottom_panel.is_none(), "bottom_panel should be None after toggle");

        // main area (editor + sidebar) should occupy all rows except tab bar and status bar
        let expected_main_height = area.height - 2; // 1 row tab bar + 1 row status bar
        let actual_main_height = regions.editor_area.height;
        assert_eq!(
            actual_main_height, expected_main_height,
            "editor_area height should fill all space below tab bar"
        );
    }

    #[test]
    fn both_toggled_off_leaves_only_tab_bar_and_editor_area() {
        // With both panels hidden only tab_bar and editor_area exist.
        let area = rect(100, 40);
        let mut state = LayoutState::default();
        state.toggle_sidebar();
        state.toggle_bottom_panel();

        let regions = state.compute_regions(area);

        assert!(regions.sidebar.is_none());
        assert!(regions.bottom_panel.is_none());

        // tab_bar + editor_area + status_bar must together account for the full height
        assert_eq!(regions.tab_bar.height, 1);
        assert_eq!(regions.status_bar.height, 1);
        assert_eq!(regions.tab_bar.height + regions.editor_area.height + regions.status_bar.height, area.height);

        // editor_area spans the full width
        assert_eq!(regions.editor_area.width, area.width);
    }

    #[test]
    fn sidebar_width_respects_percent_setting() {
        // Sidebar width should be proportional to sidebar_width_percent.
        let area = rect(100, 40);
        let state = LayoutState { sidebar_width_percent: 20, ..LayoutState::default() };
        let regions = state.compute_regions(area);

        let sidebar = regions.sidebar.expect("sidebar should be visible");
        // ratatui percentage layout may round, so allow ±1 pixel tolerance
        let expected: u16 = 20;
        assert!(
            (sidebar.width as i32 - expected as i32).abs() <= 1,
            "sidebar width {} not close to {}% of 100", sidebar.width, 20
        );
    }

    // ── status_bar geometry ───────────────────────────────────────────────────

    #[test]
    fn status_bar_is_always_one_row_tall() {
        // status_bar must be exactly 1 row regardless of which panels are visible.
        let area = rect(100, 40);

        // All panels visible (default)
        let regions = LayoutState::default().compute_regions(area);
        assert_eq!(regions.status_bar.height, 1, "default: status_bar must be 1 row");

        // Sidebar hidden
        let mut state = LayoutState::default();
        state.toggle_sidebar();
        assert_eq!(state.compute_regions(area).status_bar.height, 1, "no sidebar: status_bar must be 1 row");

        // Bottom panel hidden
        let mut state = LayoutState::default();
        state.toggle_bottom_panel();
        assert_eq!(state.compute_regions(area).status_bar.height, 1, "no bottom panel: status_bar must be 1 row");

        // Both hidden
        let mut state = LayoutState::default();
        state.toggle_sidebar();
        state.toggle_bottom_panel();
        assert_eq!(state.compute_regions(area).status_bar.height, 1, "nothing visible: status_bar must be 1 row");
    }

    #[test]
    fn status_bar_y_is_flush_with_bottom_of_area() {
        // The bottom edge of status_bar must equal area.y + area.height.
        // i.e., status_bar.y + status_bar.height == area.y + area.height.
        for h in [10u16, 24, 40, 80] {
            let area = rect(100, h);
            let regions = LayoutState::default().compute_regions(area);
            assert_eq!(
                regions.status_bar.y + regions.status_bar.height,
                area.y + area.height,
                "status_bar must be flush with the bottom of the area (h={})",
                h
            );
        }
    }

    #[test]
    fn all_vertical_regions_sum_to_area_height() {
        // tab_bar.height + middle_content_height + status_bar.height == area.height
        // for every combination of panel visibility.
        let area = rect(120, 40);

        let configs: &[(bool, bool)] = &[
            (true, true),   // default
            (false, true),  // sidebar hidden
            (true, false),  // bottom panel hidden
            (false, false), // both hidden
        ];

        for (sidebar, bottom) in configs {
            let mut state = LayoutState::default();
            if !sidebar { state.toggle_sidebar(); }
            if !bottom  { state.toggle_bottom_panel(); }

            let regions = state.compute_regions(area);

            // Compute the middle height: editor_area includes any splits.
            // For the accounting test the exact split doesn't matter —
            // we need the row occupied between the two 1-row fixed strips.
            let bottom_height = regions.bottom_panel.map(|r| r.height).unwrap_or(0);
            let middle_height = regions.editor_area.height + bottom_height;

            let total = regions.tab_bar.height + middle_height + regions.status_bar.height;
            assert_eq!(
                total,
                area.height,
                "heights must sum to area.height for sidebar={} bottom={}: {} + {} + {} != {}",
                sidebar, bottom,
                regions.tab_bar.height, middle_height, regions.status_bar.height,
                area.height
            );
        }
    }

    #[test]
    fn status_bar_x_and_width_span_full_area_width() {
        // The status bar must start at area.x and span the full area width.
        let area = Rect { x: 0, y: 0, width: 120, height: 40 };
        let regions = LayoutState::default().compute_regions(area);
        assert_eq!(regions.status_bar.x, area.x, "status_bar must start at area.x");
        assert_eq!(regions.status_bar.width, area.width, "status_bar must span full area width");
    }
}
