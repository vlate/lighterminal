//! Mapping terminal history lines to visible rows, including folded output, and
//! shared geometry for terminal tabs, split panes, and vertical tab lists.

use cpui_render::Rect;

/// Space reserved for a standard tab when laying out the tab strip (logical pixels).
pub const TAB_STANDARD: f32 = 120.0;
/// Maximum width of a tab regardless of its label (logical pixels).
pub const TAB_MAX: f32 = 220.0;
/// Minimum width of a squeezed tab (logical pixels).
pub const TAB_SQUEEZED: f32 = 72.0;
/// Gap between adjacent horizontal tabs (logical pixels).
pub const TAB_GAP: f32 = 4.0;
/// Gap between adjacent vertical list entries (logical pixels).
pub const LIST_GAP: f32 = 2.0;
/// Maximum default width of a vertical tab list (logical pixels).
pub const LIST_DEFAULT: f32 = 144.0;
/// Width of the divider between split panes (logical pixels).
pub const DIVIDER: f32 = 1.0;
/// Dragging tolerance on either side of a divider or list edge (logical pixels).
pub const GRIP: f32 = 3.0;
/// Minimum width or height of a split terminal pane (logical pixels).
pub const PANE_MIN: f32 = 80.0;
/// Minimum width reserved for terminal content next to a vertical tab list (logical pixels).
pub const MIN_WIDTH: f32 = 280.0;

/// Geometry values supplied by the host theme and window layout.
#[derive(Debug, Clone, Copy)]
pub struct Metrics {
    /// Height of the window top bar (logical pixels).
    pub top_bar: f32,
    /// Y coordinate below the window top bar (logical pixels).
    pub top_bar_end: f32,
    /// Height of a tab row (logical pixels).
    pub tab_height: f32,
    /// Height of the terminal panel header (logical pixels).
    pub header: f32,
    /// Width of the divider between split panes (logical pixels).
    pub divider: f32,
    /// Dragging tolerance around dividers (logical pixels).
    pub grip: f32,
    /// Minimum width reserved for terminal content (logical pixels).
    pub min_width: f32,
    /// Minimum width or height of a split terminal pane (logical pixels).
    pub pane_min: f32,
}

impl Metrics {
    /// Returns the height of the terminal header for a panel at `card`.
    pub fn header_height(&self, card: Rect) -> f32 {
        if card.y < self.top_bar_end {
            self.top_bar
        } else {
            self.header
        }
    }

    /// Returns the vertical inset of the first tab from the panel's top edge.
    pub fn tab_inset(&self, card: Rect) -> f32 {
        (self.header_height(card) - self.tab_height) / 2.0
    }

    /// Splits `card` among panes with relative `shares`; `column` stacks panes vertically.
    ///
    /// Vertical panes include the extra header lift so each pane's grid starts below its
    /// own tab header.
    pub fn pane_cards(&self, card: Rect, shares: &[f32], column: bool) -> Vec<Rect> {
        let n = shares.len().max(1);
        let gaps = self.divider * (n - 1) as f32;
        let header = if column {
            self.header_height(card)
        } else {
            0.0
        };
        let (start, length) = match column {
            false => (card.x, card.w),
            true => (card.y + header, card.h - header),
        };
        let room = (length - gaps).max(0.0);
        let total: f32 = shares.iter().sum();
        let fraction = |s: f32| {
            if total > 0.0 {
                s / total
            } else {
                1.0 / n as f32
            }
        };
        let mut at = start;
        (0..n)
            .map(|i| {
                let last = i + 1 == n;
                let size = match last {
                    true => (start + length - at).max(0.0),
                    false => (room * fraction(shares.get(i).copied().unwrap_or(1.0))).floor(),
                };
                let rect = match column {
                    false => Rect::new(at, card.y, size, card.h),
                    true if i == 0 => Rect::new(card.x, card.y, card.w, size + header),
                    true => {
                        let lift =
                            self.header_height(Rect::new(card.x, at - self.header, card.w, 0.0));
                        Rect::new(card.x, at - lift, card.w, size + lift)
                    }
                };
                at += size + self.divider;
                rect
            })
            .collect()
    }

    /// Returns the width of a vertical tab list for a column `card_w` wide.
    ///
    /// `wanted` is the dragged width; `0` means the list has not been dragged.
    pub fn list_width(&self, card_w: f32, wanted: f32) -> f32 {
        let default = (card_w / 3.0).min(LIST_DEFAULT).floor();
        if wanted <= 0.0 {
            return default;
        }
        let most = (card_w - self.min_width).max(default);
        wanted.clamp(default.min(TAB_SQUEEZED), most).floor()
    }
}

/// Shrinks `widths` together when they exceed `room`, starting with the widest.
///
/// Tabs already narrower than [`TAB_SQUEEZED`] keep their width.
pub fn fit_tabs(widths: &mut [f32], room: f32) {
    let gaps = TAB_GAP * widths.len().saturating_sub(1) as f32;
    let room = room - gaps;
    if widths.iter().sum::<f32>() <= room {
        return;
    }
    let cap = shared_limit(widths, room);
    for w in widths {
        let least = w.min(TAB_SQUEEZED);
        *w = w.min(cap).max(least).floor();
    }
}

/// Finds a cap such that values below it stay unchanged and the rest sum to `room`.
fn shared_limit(values: &[f32], room: f32) -> f32 {
    let mut cap = room / values.len().max(1) as f32;
    loop {
        let narrow = values.iter().filter(|&&w| w < cap);
        let (sum, count) = narrow.fold((0.0, 0), |(s, n), w| (s + w, n + 1));
        let next = (room - sum) / (values.len() - count).max(1) as f32;
        if next <= cap || count == values.len() {
            return cap;
        }
        cap = next;
    }
}

/// Computes tab widths in `widths` from the label widths `names`, capped at [`TAB_MAX`].
pub fn fit_named_tabs(names: &[f32], room: f32, widths: &mut Vec<f32>) {
    widths.clear();
    widths.extend(names.iter().map(|&w| w.min(TAB_MAX)));
    fit_tabs(widths, room);
}

/// Returns whether `widths` are narrower than their label widths `names`.
///
/// Differences below one logical pixel caused by [`fit_tabs`] rounding are ignored.
pub fn tabs_narrowed(names: &[f32], widths: &[f32]) -> bool {
    names
        .iter()
        .zip(widths)
        .any(|(&name, &width)| width <= name.min(TAB_MAX) - 1.0)
}

/// A folded range of history lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DisplayFold {
    /// First source line in the range.
    pub start: u64,
    /// First source line after the range.
    pub end: u64,
    /// Index of the corresponding command block.
    pub block: usize,
}

/// What a displayed terminal row represents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewRow {
    /// An individual absolute terminal line.
    Line(u64),
    /// A folded command block and the number of hidden lines.
    Fold(usize, u64),
}

/// Screen state used to preview the grid before its resized contents arrive.
#[derive(Debug, Clone, Copy)]
pub struct PreviewState {
    /// Number of rows available to the terminal pane.
    pub grid_rows: u64,
    /// Number of rows in the most recently received screen.
    pub screen_rows: usize,
    /// Whether the terminal is using its alternate screen.
    pub alternate_screen: bool,
    /// Last non-empty or wrapped row in the screen.
    pub last_content_row: Option<usize>,
    /// Cursor row in the screen.
    pub cursor_row: usize,
    /// Whether the cursor is currently visible.
    pub cursor_visible: bool,
    /// First line in the scrollback history.
    pub history_start: u64,
    /// First line after the scrollback history.
    pub history_end: u64,
    /// First line excluded by a screen clear.
    pub cleared_until: u64,
}

/// Maps absolute terminal lines to rows after folded ranges are compacted.
pub struct DisplayLayout {
    folds: Vec<DisplayFold>,
    first: u64,
    len: u64,
    end: u64,
}

impl DisplayLayout {
    /// Creates a layout over the half-open absolute line range `first..last`.
    ///
    /// Fold ranges must be ordered, non-overlapping, and contained within that range.
    pub fn new(folds: Vec<DisplayFold>, first: u64, last: u64) -> Self {
        let hidden = folds
            .iter()
            .map(|fold| fold.end - fold.start - 1)
            .sum::<u64>();
        let len = last - first - hidden;
        Self {
            folds,
            first,
            len,
            end: len,
        }
    }

    /// Replaces the default end row with the row used to anchor the current viewport.
    pub fn with_end(mut self, end: u64) -> Self {
        self.end = end;
        self
    }

    /// Returns the number of displayed rows.
    pub fn len(&self) -> u64 {
        self.len
    }

    /// Returns whether the layout has no display rows.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Returns the display row after the grid's last row when following new output.
    pub fn end(&self) -> u64 {
        self.end
    }

    /// Calculates the viewport anchor to use while a resized screen is still pending.
    ///
    /// Main-screen previews retain visible content and the cursor without pulling cleared
    /// history back into the grid. Alternate-screen previews stay anchored at the top.
    pub fn preview_end(&self, state: PreviewState) -> u64 {
        if state.grid_rows == state.screen_rows as u64 || state.screen_rows == 0 {
            return self.len;
        }
        let screen = self.display_of(state.history_end);
        if state.alternate_screen {
            return screen + state.grid_rows;
        }
        let cursor = state
            .last_content_row
            .filter(|_| !state.cursor_visible)
            .map_or(state.cursor_row, |last| state.cursor_row.min(last));
        let used = state
            .last_content_row
            .map_or(0, |row| row + 1)
            .max(cursor + 1)
            .min(state.screen_rows);
        let last = self.display_of(state.history_end + used as u64 - 1) + 1;
        let cursor = self.display_of(state.history_end + cursor as u64);
        let floor = state
            .cleared_until
            .clamp(state.history_start, state.history_end);
        last.max(self.display_of(floor) + state.grid_rows)
            .min(cursor + state.grid_rows)
    }

    /// Returns the first display row in the viewport.
    pub fn top(&self, grid_rows: u64, scroll: usize) -> u64 {
        self.end
            .saturating_sub(grid_rows.saturating_add(scroll as u64))
    }

    /// Maps an absolute source line to its compacted display row.
    pub fn display_of(&self, line: u64) -> u64 {
        let line = line.max(self.first);
        let mut display = line - self.first;
        for fold in &self.folds {
            if fold.start >= line {
                break;
            }
            if line < fold.end {
                display -= line - fold.start;
                break;
            }
            display -= fold.end - fold.start - 1;
        }
        display
    }

    /// Returns the row at display offset `display`, or `None` when it is outside the layout.
    pub fn row_at(&self, display: u64) -> Option<ViewRow> {
        if display >= self.len {
            return None;
        }
        let mut line = self.first + display;
        for fold in &self.folds {
            if fold.start == line {
                return Some(ViewRow::Fold(fold.block, fold.end - fold.start));
            }
            if fold.start > line {
                break;
            }
            line += fold.end - fold.start - 1;
        }
        Some(ViewRow::Line(line))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folded_lines_share_one_display_row_and_keep_source_mapping() {
        let layout = DisplayLayout::new(
            vec![DisplayFold {
                start: 12,
                end: 16,
                block: 3,
            }],
            10,
            20,
        );
        assert_eq!(layout.len(), 7);
        assert_eq!(layout.display_of(15), 2);
        assert_eq!(layout.display_of(16), 3);
        assert_eq!(layout.row_at(2), Some(ViewRow::Fold(3, 4)));
        assert_eq!(layout.row_at(3), Some(ViewRow::Line(16)));
        assert_eq!(layout.row_at(7), None);
        assert_eq!(layout.with_end(8).top(3, 1), 4);
    }

    #[test]
    fn preview_end_tracks_grid_resize_and_alternate_screen() {
        let layout = DisplayLayout::new(Vec::new(), 100, 103);
        let state = PreviewState {
            grid_rows: 5,
            screen_rows: 3,
            alternate_screen: false,
            last_content_row: Some(1),
            cursor_row: 2,
            cursor_visible: true,
            history_start: 100,
            history_end: 103,
            cleared_until: 100,
        };
        assert_eq!(layout.preview_end(state), 6);
        assert_eq!(
            layout.preview_end(PreviewState {
                alternate_screen: true,
                ..state
            }),
            8
        );
        assert_eq!(
            layout.preview_end(PreviewState {
                cursor_visible: false,
                ..state
            }),
            5
        );
        assert_eq!(
            layout.preview_end(PreviewState {
                cleared_until: 102,
                ..state
            }),
            7
        );
    }

    #[test]
    fn fit_tabs_squeezes_wide_tabs_and_keeps_narrow_ones() {
        let mut widths = [40.0, 120.0, 180.0];
        fit_tabs(&mut widths, 240.0);
        assert_eq!(widths[0], 40.0);
        assert!(widths.iter().sum::<f32>() + TAB_GAP * 2.0 <= 240.0);
        assert!(widths[1] >= TAB_SQUEEZED && widths[2] >= TAB_SQUEEZED);
    }

    #[test]
    fn pane_cards_cover_the_whole_card_without_overlap() {
        let metrics = Metrics {
            top_bar: 40.0,
            top_bar_end: 46.0,
            tab_height: 26.0,
            header: 36.0,
            divider: DIVIDER,
            grip: GRIP,
            min_width: MIN_WIDTH,
            pane_min: PANE_MIN,
        };
        let card = Rect::new(0.0, 100.0, 600.0, 400.0);
        let cards = metrics.pane_cards(card, &[1.0, 3.0], false);
        assert_eq!(cards.len(), 2);
        assert_eq!(cards[0].x, 0.0);
        assert_eq!(cards[1].right(), card.right());
        assert_eq!(cards[1].x - cards[0].right(), DIVIDER);
        assert_eq!(cards[0].w + cards[1].w + DIVIDER, card.w);
    }
}
