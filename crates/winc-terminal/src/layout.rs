//! Mapping terminal history lines to visible rows, including folded output.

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
}
