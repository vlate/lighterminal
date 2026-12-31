//! Terminal text utilities measured in display cells.

use winc_pty::protocol::{Attrs, Line};
use winc_pty::width::cells;

/// Returns each printable character with its starting display cell and width.
pub(crate) fn cell_chars(text: &str) -> Vec<(usize, usize, char)> {
    let mut out = Vec::with_capacity(text.len());
    let mut col = 0;
    for (character, width) in cells(text) {
        if width == 0 {
            continue;
        }
        out.push((col, width, character));
        col += width;
    }
    out
}

/// Returns text overlapping display cells `start..end`.
///
/// Combining characters follow their base character. A wide character is included when either
/// of its display cells overlaps the requested range.
pub fn cells_text(line: &Line, start: usize, end: usize) -> String {
    let mut out = String::new();
    let mut col = 0;
    let mut inside = false;
    for (character, width) in cells(&line.text) {
        if width == 0 {
            if inside {
                out.push(character);
            }
            continue;
        }
        inside = col + width > start && col < end;
        if inside {
            out.push(character);
        }
        col += width;
    }
    out
}

/// Returns the searchable text of a line, excluding a filler cell used for soft wrapping.
pub fn logical_text(line: &Line) -> &str {
    let filler = line.wrapped
        && line
            .runs
            .last()
            .is_some_and(|run| run.style.attrs.has(Attrs::FILLER));
    if filler {
        line.text.strip_suffix(' ').unwrap_or(&line.text)
    } else {
        &line.text
    }
}

/// Returns the display-cell column corresponding to a UTF-8 byte offset.
pub fn col_at(text: &str, byte: usize) -> usize {
    let mut seen = 0;
    let mut col = 0;
    for (character, width) in cells(text) {
        if seen >= byte {
            break;
        }
        seen += character.len_utf8();
        col += width;
    }
    col
}
