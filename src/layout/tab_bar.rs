use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::widgets::Widget;

pub struct TabBar {
    pub tabs: Vec<String>,
    pub active: usize,
}

impl Default for TabBar {
    fn default() -> Self {
        Self {
            tabs: vec!["Welcome".to_string()],
            active: 0,
        }
    }
}

impl TabBar {
    pub fn add_tab(&mut self, title: String) {
        self.tabs.push(title);
    }

    pub fn remove_tab(&mut self, index: usize) {
        if index < self.tabs.len() && self.tabs.len() > 0 {
            self.tabs.remove(index);
            if self.active >= self.tabs.len() && self.tabs.len() > 0 {
                self.active = self.tabs.len() - 1;
            }
        }
    }

    pub fn set_active(&mut self, index: usize) {
        if index < self.tabs.len() {
            self.active = index;
        }
    }

    pub fn active_title(&self) -> &str {
        self.tabs.get(self.active).map(|s| s.as_str()).unwrap_or("")
    }
}

impl Widget for &TabBar {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let normal = Style::default().fg(Color::DarkGray);
        let active_style = Style::default().fg(Color::Black).bg(Color::White);

        let mut x = area.x;
        for (i, tab) in self.tabs.iter().enumerate() {
            let label = format!(" [{}] ", tab);
            let style = if i == self.active { active_style } else { normal };
            let width = label.len() as u16;
            if x + width > area.x + area.width {
                break;
            }
            buf.set_string(x, area.y, &label, style);
            x += width;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_has_one_welcome_tab_at_index_zero() {
        // Default TabBar must start with exactly one "Welcome" tab, active at 0.
        let tb = TabBar::default();
        assert_eq!(tb.tabs.len(), 1);
        assert_eq!(tb.tabs[0], "Welcome");
        assert_eq!(tb.active, 0);
    }

    #[test]
    fn add_tab_appends_to_the_end() {
        // add_tab must place the new title at the last position.
        let mut tb = TabBar::default();
        tb.add_tab("Alpha".to_string());
        tb.add_tab("Beta".to_string());

        assert_eq!(tb.tabs.len(), 3);
        assert_eq!(tb.tabs[1], "Alpha");
        assert_eq!(tb.tabs[2], "Beta");
    }

    #[test]
    fn remove_tab_shrinks_list() {
        // Removing a middle tab leaves the remaining tabs in order.
        let mut tb = TabBar::default();
        tb.add_tab("Alpha".to_string());
        tb.add_tab("Beta".to_string());
        tb.remove_tab(1); // remove "Alpha"

        assert_eq!(tb.tabs.len(), 2);
        assert_eq!(tb.tabs[0], "Welcome");
        assert_eq!(tb.tabs[1], "Beta");
    }

    #[test]
    fn remove_active_tab_clamps_active_index() {
        // When the active tab is the last one and gets removed, active must not go out of bounds.
        let mut tb = TabBar::default();
        tb.add_tab("Alpha".to_string());
        tb.set_active(1); // activate "Alpha"
        tb.remove_tab(1); // remove the active tab

        assert_eq!(tb.tabs.len(), 1);
        assert_eq!(tb.active, 0, "active should clamp to last valid index");
    }

    #[test]
    fn remove_tab_out_of_bounds_is_a_noop() {
        // Removing a non-existent index must not panic or mutate the list.
        let mut tb = TabBar::default();
        tb.remove_tab(99);
        assert_eq!(tb.tabs.len(), 1);
    }

    #[test]
    fn set_active_moves_to_valid_index() {
        // set_active must update active when the index exists.
        let mut tb = TabBar::default();
        tb.add_tab("Alpha".to_string());
        tb.set_active(1);
        assert_eq!(tb.active, 1);
    }

    #[test]
    fn set_active_clamps_to_valid_range() {
        // set_active with an out-of-bounds index must be a no-op.
        let mut tb = TabBar::default();
        tb.set_active(99);
        assert_eq!(tb.active, 0, "active should stay unchanged for invalid index");
    }

    #[test]
    fn active_title_returns_correct_string() {
        // active_title must reflect whichever tab is currently active.
        let mut tb = TabBar::default();
        tb.add_tab("Editor".to_string());

        assert_eq!(tb.active_title(), "Welcome");

        tb.set_active(1);
        assert_eq!(tb.active_title(), "Editor");
    }

    #[test]
    fn active_title_on_empty_tabs_returns_empty_string() {
        // active_title must not panic when the tab list is logically empty.
        let mut tb = TabBar::default();
        // Force an empty state by removing the only tab.
        tb.remove_tab(0);
        // tabs is now empty; active_title should return ""
        assert_eq!(tb.active_title(), "");
    }
}
