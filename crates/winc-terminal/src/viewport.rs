//! Terminal viewport and scroll position calculations.

/// Scroll offset and viewport inset for one terminal pane.
#[derive(Debug, Clone, Copy, Default)]
pub struct ViewportState {
    /// Number of whole rows scrolled back from the newest output.
    pub scroll: usize,
    /// Fractional row offset used for pixel scrolling.
    pub scroll_frac: f32,
    /// Accumulated fractional input before a whole-row movement.
    pub scroll_rest: f32,
    /// Extra top inset used while the pane is resizing.
    pub slack: f32,
}

impl ViewportState {
    /// Returns whether the pane is scrolled away from the newest output.
    pub fn is_scrolled(self) -> bool {
        self.scroll > 0 || self.scroll_frac > 0.0
    }

    /// Returns the continuous scroll position and its limit.
    pub fn position(self, max_scroll: usize) -> (f64, f64) {
        scroll_position(self.scroll, self.scroll_frac, max_scroll, self.slack)
    }

    /// Updates the scroll offset from a continuous position.
    pub fn set_position(&mut self, position: f64, max_scroll: usize) {
        (self.scroll, self.scroll_frac) = scroll_offset(position, max_scroll, self.slack);
    }

    /// Clamps the stored offset to the current scroll limit.
    pub fn clamp(&mut self, max_scroll: usize) {
        self.scroll = self.scroll.min(max_scroll);
        if self.scroll == max_scroll {
            self.scroll_frac = 0.0;
        }
    }

    /// Returns the first partially visible row and its clipped fraction.
    pub fn visible_top(self, top: u64, alt_screen: bool) -> (u64, f32) {
        viewport_position(top, self.scroll_frac, self.slack, alt_screen)
    }
}

/// 返回连续滚动位置和可滚动上限。
///
/// `slack` 是视口顶部预留的行高余量；到达最大滚动量时会吸附到上限。
pub fn scroll_position(
    scroll: usize,
    scroll_frac: f32,
    max_scroll: usize,
    slack: f32,
) -> (f64, f64) {
    let limit = (max_scroll as f64 - f64::from(slack)).max(0.0);
    let position = if scroll >= max_scroll {
        limit
    } else {
        scroll as f64 + f64::from(scroll_frac)
    };
    (position, limit)
}

/// 将连续滚动位置转换为整数行和行内偏移，并夹在滚动范围内。
pub fn scroll_offset(position: f64, max_scroll: usize, slack: f32) -> (usize, f32) {
    let (_, limit) = scroll_position(0, 0.0, max_scroll, slack);
    let position = position.clamp(0.0, limit);
    if position >= limit {
        (max_scroll, 0.0)
    } else {
        (
            position.floor() as usize,
            (position - position.floor()) as f32,
        )
    }
}

/// 返回视口顶部露出的绝对行号和被裁掉的比例。
pub fn viewport_position(top: u64, scroll_frac: f32, slack: f32, alt_screen: bool) -> (u64, f32) {
    if top == 0 || alt_screen {
        return (top, 0.0);
    }
    let shift = scroll_frac + slack;
    if shift <= 0.0 {
        return (top, 0.0);
    }
    let above = shift.ceil();
    match top.checked_sub(above as u64) {
        Some(first) => (first, above - shift),
        None => (0, 0.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scroll_positions_clamp_and_preserve_fractional_rows() {
        assert_eq!(scroll_position(4, 0.25, 10, 0.5), (4.25, 9.5));
        assert_eq!(scroll_position(10, 0.75, 10, 0.5), (9.5, 9.5));
        assert_eq!(scroll_offset(-1.0, 10, 0.5), (0, 0.0));
        assert_eq!(scroll_offset(4.25, 10, 0.5), (4, 0.25));
        assert_eq!(scroll_offset(20.0, 10, 0.5), (10, 0.0));
    }

    #[test]
    fn viewport_position_accounts_for_fractional_scroll_and_alt_screen() {
        assert_eq!(viewport_position(5, 0.25, 0.25, false), (4, 0.5));
        assert_eq!(viewport_position(0, 0.5, 0.5, false), (0, 0.0));
        assert_eq!(viewport_position(5, 0.5, 0.5, true), (5, 0.0));
        assert_eq!(viewport_position(1, 0.5, 0.5, false), (0, 0.0));
    }

    #[test]
    fn viewport_state_keeps_scroll_operations_together() {
        let mut viewport = ViewportState {
            scroll: 4,
            scroll_frac: 0.25,
            slack: 0.5,
            ..ViewportState::default()
        };
        assert!(viewport.is_scrolled());
        assert_eq!(viewport.position(10), (4.25, 9.5));
        assert_eq!(viewport.visible_top(5, false), (4, 0.25));

        viewport.set_position(20.0, 10);
        assert_eq!((viewport.scroll, viewport.scroll_frac), (10, 0.0));
        viewport.scroll = 12;
        viewport.scroll_frac = 0.5;
        viewport.clamp(10);
        assert_eq!((viewport.scroll, viewport.scroll_frac), (10, 0.0));
    }
}
