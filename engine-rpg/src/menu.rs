use std::ops::Range;

/// Cursor and scrolling for a vertical list menu: it knows which entry is
/// selected and which rows to show, and nothing about drawing or input.
///
/// The cursor wraps at both ends, and the window of `visible_rows` follows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListMenu {
    len: usize,
    visible_rows: usize,
    selected: usize,
    scroll: usize,
}

impl ListMenu {
    /// A menu of `len` entries showing at most `visible_rows` (at least 1) at a time.
    pub fn new(len: usize, visible_rows: usize) -> Self {
        Self { len, visible_rows: visible_rows.max(1), selected: 0, scroll: 0 }
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// The selected entry, or `None` for an empty menu.
    pub fn selected(&self) -> Option<usize> {
        (self.len > 0).then_some(self.selected)
    }

    pub fn next(&mut self) {
        if self.len > 0 {
            self.selected = (self.selected + 1) % self.len;
            self.follow();
        }
    }

    pub fn prev(&mut self) {
        if self.len > 0 {
            self.selected = (self.selected + self.len - 1) % self.len;
            self.follow();
        }
    }

    /// Changes the number of entries (e.g. after using up an item). The cursor
    /// stays on the same row where possible, otherwise moves to the last entry.
    pub fn set_len(&mut self, len: usize) {
        self.len = len;
        self.selected = self.selected.min(len.saturating_sub(1));
        self.scroll = self.scroll.min(len.saturating_sub(self.visible_rows));
        self.follow();
    }

    /// The entries to draw, as indices.
    pub fn visible(&self) -> Range<usize> {
        self.scroll..(self.scroll + self.visible_rows).min(self.len)
    }

    /// Whether entries exist above / below the visible window (for "more" arrows).
    pub fn more_above(&self) -> bool {
        self.scroll > 0
    }

    pub fn more_below(&self) -> bool {
        self.scroll + self.visible_rows < self.len
    }

    fn follow(&mut self) {
        if self.selected < self.scroll {
            self.scroll = self.selected;
        } else if self.selected >= self.scroll + self.visible_rows {
            self.scroll = self.selected + 1 - self.visible_rows;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moves_and_wraps() {
        let mut m = ListMenu::new(3, 3);
        assert_eq!(m.selected(), Some(0));
        m.prev();
        assert_eq!(m.selected(), Some(2));
        m.next();
        assert_eq!(m.selected(), Some(0));
        m.next();
        assert_eq!(m.selected(), Some(1));
    }

    #[test]
    fn the_window_follows_the_cursor() {
        let mut m = ListMenu::new(10, 4);
        assert_eq!(m.visible(), 0..4);
        assert!(!m.more_above() && m.more_below());
        for _ in 0..4 {
            m.next();
        }
        assert_eq!(m.selected(), Some(4));
        assert_eq!(m.visible(), 1..5);
        assert!(m.more_above());
        m.prev();
        m.prev();
        m.prev();
        m.prev(); // back to 0
        assert_eq!(m.visible(), 0..4);
    }

    #[test]
    fn wrapping_jumps_the_window_to_the_other_end() {
        let mut m = ListMenu::new(10, 4);
        m.prev();
        assert_eq!(m.selected(), Some(9));
        assert_eq!(m.visible(), 6..10);
        assert!(!m.more_below());
        m.next();
        assert_eq!(m.selected(), Some(0));
        assert_eq!(m.visible(), 0..4);
    }

    #[test]
    fn short_lists_show_everything() {
        let m = ListMenu::new(2, 6);
        assert_eq!(m.visible(), 0..2);
        assert!(!m.more_above() && !m.more_below());
    }

    #[test]
    fn empty_menus_have_no_selection_and_ignore_input() {
        let mut m = ListMenu::new(0, 4);
        m.next();
        m.prev();
        assert_eq!(m.selected(), None);
        assert_eq!(m.visible(), 0..0);
        assert!(m.is_empty());
    }

    #[test]
    fn shrinking_keeps_the_cursor_and_window_valid() {
        let mut m = ListMenu::new(10, 4);
        m.prev(); // last entry, window 6..10
        m.set_len(7);
        assert_eq!(m.selected(), Some(6));
        assert_eq!(m.visible(), 3..7);
        m.set_len(2);
        assert_eq!(m.selected(), Some(1));
        assert_eq!(m.visible(), 0..2);
        m.set_len(0);
        assert_eq!(m.selected(), None);
        m.set_len(5);
        assert_eq!(m.selected(), Some(0), "growing from empty starts at the top");
    }

    #[test]
    fn zero_visible_rows_is_treated_as_one() {
        let mut m = ListMenu::new(3, 0);
        m.next();
        assert_eq!(m.visible(), 1..2);
    }
}
