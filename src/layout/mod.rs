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
            bottom_panel_height_percent: 30,
        }
    }
}

pub struct LayoutRegions {
    pub tab_bar: Rect,
    pub sidebar: Option<Rect>,
    pub editor_area: Rect,
    pub bottom_panel: Option<Rect>,
}

impl LayoutState {
    pub fn compute_regions(&self, area: Rect) -> LayoutRegions {
        // 1. Split vertical: [tab_bar=1 row, rest]
        let outer = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(1), Constraint::Min(0)])
            .split(area);
        let tab_bar = outer[0];
        let rest = outer[1];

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

        LayoutRegions { tab_bar, sidebar, editor_area, bottom_panel }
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

        // main area (editor + sidebar) should occupy all rows except the tab bar row
        let expected_main_height = area.height - 1; // 1 row reserved for tab bar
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

        // tab_bar + editor_area must together account for the full height
        assert_eq!(regions.tab_bar.height, 1);
        assert_eq!(regions.tab_bar.height + regions.editor_area.height, area.height);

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
}
