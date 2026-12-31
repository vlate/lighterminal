//! Recognizes `file:line` locations and URLs in terminal output.
//!
//! Supported forms include `path:line:col` (`rustc`, `gcc`, `grep`), `path(line,col)`
//! (`tsc`, `msbuild`), and `File "path", line N` (Python tracebacks). Windows drive
//! paths such as `D:\work\a.rs:3` keep their drive letter. A path with a line number
//! must contain `/`, `\`, or `.` so timestamps (`12:30:45`) and ports
//! (`localhost:8080`) are not mistaken for files. Whether a path exists is decided by
//! the caller using the command's working directory.

use std::path::{Path, PathBuf};

use winc_pty::protocol::Line;
use winc_pty::width::cells as char_cells;

/// A location recognized in a single displayed line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Location {
    /// Starting cell in the line.
    pub start: usize,
    /// Ending cell, exclusive.
    pub end: usize,
    /// Path as written in the output (relative paths are resolved by the caller).
    pub path: String,
    /// One-based line number, or `None` for bare paths.
    pub line: Option<usize>,
    /// One-based column number, when written.
    pub col: Option<usize>,
}

/// Resolves a reported path against the terminal root and command working directory.
///
/// `reported` converts a path reported by the shell into a path usable by the host;
/// `join` resolves a relative path against the command's working directory.
pub fn resolve_location(
    location: &Location,
    root: Option<&Path>,
    cwd: Option<&Path>,
    reported: impl FnOnce(Option<&Path>, PathBuf) -> Option<PathBuf>,
    join: impl FnOnce(&Path, &str) -> PathBuf,
) -> Option<PathBuf> {
    let path = reported(root, PathBuf::from(&location.path))?;
    Some(match cwd {
        Some(dir) if !path.is_absolute() => join(dir, &location.path),
        _ => path,
    })
}

/// Characters allowed in a recognized path (spaces are excluded on purpose).
fn path_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '/' | '.' | '_' | '-' | '~' | '+' | '@' | '\\')
}

/// Characters and their starting cells in a displayed line.
fn cells(line: &Line) -> (Vec<char>, Vec<usize>, usize) {
    let mut text = Vec::with_capacity(line.text.len());
    let mut cols = Vec::with_capacity(line.text.len());
    let mut col = 0;
    for (c, w) in char_cells(&line.text) {
        if w == 0 {
            continue;
        }
        text.push(c);
        cols.push(col);
        col += w;
    }
    (text, cols, col)
}

/// Returns all locations in `line`, in order of appearance.
///
/// When `bare` is true, paths without line numbers are also recognized.
pub fn locations(line: &Line, bare: bool) -> Vec<Location> {
    let (text, cols, cell_end) = cells(line);
    let col_of = |i: usize| cols.get(i).copied().unwrap_or(cell_end);

    let mut out: Vec<Location> = Vec::new();
    let mut i = 0;
    while i < text.len() {
        if !path_char(text[i]) || (i > 0 && path_char(text[i - 1])) {
            i += 1;
            continue;
        }
        let start = i;
        // The colon after a Windows drive letter belongs to the path itself.
        let drive = text.get(i).is_some_and(char::is_ascii_alphabetic)
            && text.get(i + 1) == Some(&':')
            && matches!(text.get(i + 2), Some('/' | '\\'));
        let mut end = i + if drive { 2 } else { 0 };
        while end < text.len() && path_char(text[end]) {
            end += 1;
        }
        // A trailing period is sentence punctuation (`see a.rs.`).
        let path_end = trim_dots(&text, start, end);
        let path: String = text[start..path_end].iter().collect();
        if path_end == end
            && (path.contains('/') || path.contains('\\') || path.contains('.'))
            && !path.ends_with(['/', '\\'])
            && let Some((line_no, col_no, stop)) = position(&text, end)
        {
            out.push(Location {
                start: col_of(start),
                end: col_of(stop),
                path,
                line: Some(line_no),
                col: col_no,
            });
            i = stop;
            continue;
        }
        // Words without separators (`src`, `Makefile`) may still be files or directories.
        if bare && !path.is_empty() && path != "." && path != ".." {
            out.push(Location {
                start: col_of(start),
                end: col_of(path_end),
                path,
                line: None,
                col: None,
            });
        }
        i = end;
    }
    // Insert Python traceback locations in place, replacing bare paths at the same start.
    for found in python(&text, &col_of) {
        let at = out.partition_point(|l| l.start < found.start);
        match out.get_mut(at) {
            Some(same) if same.start == found.start => *same = found,
            _ => out.insert(at, found),
        }
    }
    out
}

/// Returns the URL spanning cell `(row, col)` across wrapped display lines.
///
/// The returned tuple contains the cell range within `row` and the full URL.
pub fn url_across(rows: &[&Line], row: usize, col: usize) -> Option<(usize, usize, String)> {
    let mut text = Vec::new();
    // Display line, starting cell, and ending cell for each character.
    let mut places = Vec::new();
    for (index, line) in rows.iter().enumerate() {
        let (chars, cols, cell_end) = cells(line);
        for (i, c) in chars.into_iter().enumerate() {
            text.push(c);
            places.push((index, cols[i], cols.get(i + 1).copied().unwrap_or(cell_end)));
        }
    }
    let inside =
        |&(at, start, end): &(usize, usize, usize)| at == row && (start..end).contains(&col);
    scan_urls(&text).into_iter().find_map(|(start, end, url)| {
        places[start..end]
            .iter()
            .any(inside)
            .then_some(())
            .and_then(|()| {
                let mut cells = places[start..end].iter().filter(|place| place.0 == row);
                let first = cells.next()?;
                let last = cells.next_back().unwrap_or(first);
                Some((first.1, last.2, url))
            })
    })
}

/// URLs in a character sequence: `(start index, end index, URL)`.
///
/// Recognizes `http://`, `https://`, and `file://` up to whitespace or quotes; trailing
/// punctuation and unmatched closing brackets are excluded.
fn scan_urls(text: &[char]) -> Vec<(usize, usize, String)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < text.len() {
        let rest = &text[i..];
        let starts = ["https://", "http://", "file://"]
            .iter()
            .any(|p| rest.iter().take(p.len()).copied().eq(p.chars()));
        if !starts || (i > 0 && text[i - 1].is_alphanumeric()) {
            i += 1;
            continue;
        }
        let mut end = i;
        while end < text.len()
            && !text[end].is_whitespace()
            && !matches!(text[end], '"' | '\'' | '<' | '>' | '`')
        {
            end += 1;
        }
        while let Some(&last) = text[i..end].last() {
            let unmatched = |open: char, close: char| {
                last == close
                    && text[i..end].iter().filter(|&&c| c == close).count()
                        > text[i..end].iter().filter(|&&c| c == open).count()
            };
            if matches!(last, '.' | ',' | ';' | ':' | '!' | '?')
                || unmatched('(', ')')
                || unmatched('[', ']')
            {
                end -= 1;
            } else {
                break;
            }
        }
        let url: String = text[i..end].iter().collect();
        if url.len() > 8 {
            out.push((i, end, url));
        }
        i = end.max(i + 1);
    }
    out
}

fn trim_dots(text: &[char], start: usize, mut end: usize) -> usize {
    while end > start + 1 && text[end - 1] == '.' {
        end -= 1;
    }
    end
}

/// Parses the line and column immediately after a path: `:3:5`, `:3`, `(3,5)`, `(3)`.
///
/// Returns `(line, column, end index)`.
pub fn position(text: &[char], at: usize) -> Option<(usize, Option<usize>, usize)> {
    let number = |from: usize| -> Option<(usize, usize)> {
        let digits = text[from.min(text.len())..]
            .iter()
            .take_while(|c| c.is_ascii_digit())
            .count();
        if digits == 0 || digits > 9 {
            return None;
        }
        let value: String = text[from..from + digits].iter().collect();
        let value = value.parse().ok().filter(|&v: &usize| v > 0)?;
        Some((value, from + digits))
    };
    match text.get(at)? {
        ':' => {
            let (line, after) = number(at + 1)?;
            if text.get(after) == Some(&':')
                && let Some((col, stop)) = number(after + 1)
            {
                return Some((line, Some(col), stop));
            }
            Some((line, None, after))
        }
        '(' => {
            let (line, after) = number(at + 1)?;
            match text.get(after)? {
                ')' => Some((line, None, after + 1)),
                ',' => {
                    let (col, stop) = number(after + 1)?;
                    (text.get(stop) == Some(&')')).then_some((line, Some(col), stop + 1))
                }
                _ => None,
            }
        }
        _ => None,
    }
}

/// Python's `File "path", line N` traceback entries.
fn python(text: &[char], col_of: &impl Fn(usize) -> usize) -> Vec<Location> {
    const HEAD: &str = "File \"";
    const LINE: &str = "\", line ";
    let s: String = text.iter().collect();
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(found) = s[from..].find(HEAD) {
        let head = from + found;
        let path_start = head + HEAD.len();
        let Some(close) = s[path_start..].find(LINE) else {
            break;
        };
        let path = &s[path_start..path_start + close];
        let digits_start = path_start + close + LINE.len();
        let digits: String = s[digits_start..]
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        from = digits_start;
        if let Ok(line) = digits.parse::<usize>()
            && line > 0
            && !path.is_empty()
            && !path.starts_with('<')
        {
            let index = |byte: usize| s[..byte].chars().count();
            out.push(Location {
                start: col_of(index(path_start)),
                end: col_of(index(path_start) + path.chars().count()),
                path: path.to_string(),
                line: Some(line),
                col: None,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests;
