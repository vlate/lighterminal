//! Terminal grid selection state and boundary calculations.

use winc_pty::protocol::{Attrs, Line};

use super::text::{cell_chars, cells_text};

/// Read-only access to terminal lines needed for selection operations.
pub trait SelectionSource {
    /// Returns a cached or on-screen line by its absolute number.
    fn line(&self, line: u64) -> Option<&Line>;

    /// Returns the first line still available in scrollback.
    fn history_start(&self) -> u64;
}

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

/// Returns the display-cell range of the character at `col`, if present.
pub fn char_span(source: &impl SelectionSource, line: u64, col: usize) -> Option<(usize, usize)> {
    let row = source.line(line)?;
    let cells = cell_chars(&row.text);
    let &(start, width, _) = cells
        .iter()
        .find(|&&(start, width, _)| col < start + width)?;
    Some((start, start + width))
}

/// Returns the word around `point`, extending across adjacent soft-wrapped rows.
pub fn word_at(source: &impl SelectionSource, point: Point) -> Option<(Point, Point)> {
    const WRAP_ROWS: u64 = 1024;

    let line = source.line(point.line)?;
    let cells = cell_chars(&line.text);
    let at = cells
        .iter()
        .position(|&(col, width, _)| point.col < col + width)?;
    if !is_word(cells[at].2) {
        return None;
    }
    let mut start = at;
    while start > 0 && is_word(cells[start - 1].2) {
        start -= 1;
    }
    let mut end = at;
    while end + 1 < cells.len() && is_word(cells[end + 1].2) {
        end += 1;
    }
    let mut from = Point {
        line: point.line,
        col: cells[start].0,
    };
    let (col, width, _) = cells[end];
    let mut to = Point {
        line: point.line,
        col: col + width,
    };
    let mut reached = start == 0;
    while reached && from.line > source.history_start() && point.line - from.line < WRAP_ROWS {
        let Some(above) = source.line(from.line - 1).filter(|line| line.wrapped) else {
            break;
        };
        let cells = cell_chars(&above.text);
        let word = cells
            .iter()
            .rev()
            .take_while(|cell| is_word(cell.2))
            .count();
        if word == 0 {
            break;
        }
        from = Point {
            line: from.line - 1,
            col: cells[cells.len() - word].0,
        };
        reached = word == cells.len();
    }
    let mut row = line;
    let mut reached = end + 1 == cells.len();
    while reached && row.wrapped && to.line - point.line < WRAP_ROWS {
        let Some(below) = source.line(to.line + 1) else {
            break;
        };
        let cells = cell_chars(&below.text);
        let word = cells.iter().take_while(|cell| is_word(cell.2)).count();
        if word == 0 {
            break;
        }
        let (col, width, _) = cells[word - 1];
        to = Point {
            line: to.line + 1,
            col: col + width,
        };
        reached = word == cells.len();
        row = below;
    }
    Some((from, to))
}

/// Returns the first and last rows joined to `line` by soft wrapping.
pub fn logical_rows(source: &impl SelectionSource, line: u64) -> (u64, u64) {
    const WRAP_ROWS: u64 = 1024;

    let wraps = |line| source.line(line).is_some_and(|row| row.wrapped);
    let mut first = line;
    while first > source.history_start() && line - first < WRAP_ROWS && wraps(first - 1) {
        first -= 1;
    }
    let mut last = line;
    while last - line < WRAP_ROWS && wraps(last) && source.line(last + 1).is_some() {
        last += 1;
    }
    (first, last)
}

/// Extracts selected text, optionally skipping lines that are not cached.
///
/// Soft-wrapped rows are joined; other rows are trimmed and separated by newlines.
///
/// # Errors
///
/// Returns the half-open range of missing rows when `lossy` is false and selected history is not
/// cached.
pub fn selected_text(
    range: Option<(Point, Point)>,
    source: &impl SelectionSource,
    lossy: bool,
) -> Result<Option<String>, (u64, u64)> {
    let Some((mut from, to)) = range else {
        return Ok(None);
    };
    let history_start = source.history_start();
    if to.line < history_start || from > to {
        return Ok(None);
    }
    if from.line < history_start {
        from = Point {
            line: history_start,
            col: 0,
        };
    }
    if !lossy {
        let mut missing = (from.line..=to.line).filter(|&line| source.line(line).is_none());
        if let Some(first) = missing.next() {
            let last = missing.next_back().unwrap_or(first);
            return Err((first, last + 1));
        }
    }
    let mut text = String::new();
    for line_number in from.line..=to.line {
        let Some(line) = source.line(line_number) else {
            continue;
        };
        let start = if line_number == from.line {
            from.col
        } else {
            0
        };
        let end = if line_number == to.line {
            to.col
        } else {
            usize::MAX
        };
        let part = cells_text(line, start, end);
        if line.wrapped && line_number != to.line {
            let filler = line
                .runs
                .last()
                .is_some_and(|run| run.style.attrs.has(Attrs::FILLER));
            text.push_str(if filler {
                part.strip_suffix(' ').unwrap_or(&part)
            } else {
                &part
            });
        } else {
            text.push_str(part.trim_end_matches(' '));
            if line_number != to.line {
                text.push('\n');
            }
        }
    }
    Ok(Some(text))
}

fn is_word(character: char) -> bool {
    character.is_alphanumeric()
        || matches!(
            character,
            '/' | '.' | '-' | '_' | '~' | ':' | '@' | '%' | '+' | '=' | '#'
        )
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
