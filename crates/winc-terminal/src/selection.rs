//! Terminal grid selection state and boundary calculations.

/// 终端网格中的位置：绝对行号和显示列。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Point {
    /// 绝对行号，由辅助进程从会话开始编号。
    pub line: u64,
    /// 行中的显示列，从 0 开始。
    pub col: usize,
}

/// 终端选区扩展的单位。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    /// 按字符扩展。
    Char,
    /// 按词扩展；路径中的 `/` 和 `:` 也属于词。
    Word,
    /// 按整行扩展。
    Line,
}

/// 终端网格中的选区。
///
/// `anchor` 是按下鼠标的位置，`head` 随鼠标移动；绘制和复制时按 [`Unit`] 扩展。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Selection {
    /// 选择起点。
    pub anchor: Point,
    /// 随指针移动的选择终点。
    pub head: Point,
    /// 选择扩展单位。
    pub unit: Unit,
}

/// 根据终端文本边界计算选区范围，返回的结束位置不包含在范围内。
///
/// `word_at` 返回包含位置的单词范围，`char_span` 返回字符占据的起止显示列，
/// `logical_rows` 返回逻辑行覆盖的首尾绝对行号。
pub fn selection_range(
    selection: Selection,
    mut word_at: impl FnMut(Point) -> Option<(Point, Point)>,
    mut char_span: impl FnMut(u64, usize) -> Option<(usize, usize)>,
    mut logical_rows: impl FnMut(u64) -> (u64, u64),
) -> Option<(Point, Point)> {
    let (from, to) = if selection.anchor <= selection.head {
        (selection.anchor, selection.head)
    } else {
        (selection.head, selection.anchor)
    };
    let range = match selection.unit {
        Unit::Char => (from, to),
        Unit::Word => {
            let start = word_at(from).map_or_else(
                || Point {
                    col: char_span(from.line, from.col).map_or(from.col, |(start, _)| start),
                    ..from
                },
                |(start, _)| start,
            );
            let end = word_at(to).map_or_else(
                || Point {
                    col: char_span(to.line, to.col)
                        .map_or_else(|| to.col.saturating_add(1), |(_, end)| end),
                    ..to
                },
                |(_, end)| end,
            );
            (start, end)
        }
        Unit::Line => (
            Point {
                line: logical_rows(from.line).0,
                col: 0,
            },
            Point {
                line: logical_rows(to.line).1,
                col: usize::MAX,
            },
        ),
    };
    (range.0 < range.1).then_some(range)
}

/// 返回 `line` 上被选中的列范围，结束列不包含在范围内。
pub fn selected_columns(range: (Point, Point), line: u64) -> Option<(usize, usize)> {
    let (from, to) = range;
    if line < from.line || line > to.line {
        return None;
    }
    let start = if line == from.line { from.col } else { 0 };
    let end = if line == to.line { to.col } else { usize::MAX };
    (start < end).then_some((start, end))
}

/// 返回浮点格位置 `at` 对应的字符边界。
///
/// 字符跨多个显示格时，在其中心切换边界。没有可用字符范围时，按最近的整数格取整。
pub fn char_boundary(
    line: u64,
    at: f32,
    mut char_span: impl FnMut(u64, usize) -> Option<(usize, usize)>,
) -> usize {
    if at <= 0.0 {
        return 0;
    }
    match char_span(line, at.floor() as usize) {
        Some((start, end)) if at < (start + end) as f32 * 0.5 => start,
        Some((_, end)) => end,
        None => at.round() as usize,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_ranges_delegate_word_and_logical_line_boundaries() {
        let word = Selection {
            anchor: Point { line: 4, col: 8 },
            head: Point { line: 4, col: 3 },
            unit: Unit::Word,
        };
        let range = selection_range(
            word,
            |_| Some((Point { line: 4, col: 1 }, Point { line: 4, col: 10 })),
            |_, _| None,
            |_| (0, 0),
        );
        assert_eq!(
            range,
            Some((Point { line: 4, col: 1 }, Point { line: 4, col: 10 }))
        );

        let lines = Selection {
            anchor: Point { line: 4, col: 2 },
            head: Point { line: 5, col: 3 },
            unit: Unit::Line,
        };
        let range = selection_range(lines, |_| None, |_, _| None, |line| (line - 1, line + 1));
        assert_eq!(
            range,
            Some((
                Point { line: 3, col: 0 },
                Point {
                    line: 6,
                    col: usize::MAX
                }
            ))
        );
    }

    #[test]
    fn character_boundaries_and_selected_columns_respect_wide_cells() {
        let span = |_, _| Some((2, 4));
        assert_eq!(char_boundary(1, 2.5, span), 2);
        assert_eq!(char_boundary(1, 3.5, span), 4);
        assert_eq!(
            selected_columns((Point { line: 1, col: 2 }, Point { line: 3, col: 5 }), 2),
            Some((0, usize::MAX))
        );
    }
}
