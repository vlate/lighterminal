//! Document-independent text search: plain or regular expression, with optional
//! case sensitivity and whole-word matching.

use std::ops::ControlFlow;
use std::time::Duration;

use crate::matcher::{Matcher, Options};

/// Time slice for the first search after a query or content change (milliseconds).
///
/// Fits between a keystroke and the next frame; remaining work continues in [`SLICE`].
pub const FIRST_SLICE: Duration = Duration::from_millis(3);

/// Time slice for continuing an unfinished search (milliseconds).
pub const SLICE: Duration = Duration::from_millis(8);

/// Text search that does not depend on an editor document.
///
/// Uses the same matching rules as the document [`Search`](crate::Search) and ignores
/// empty matches.
#[derive(Debug)]
pub struct TextSearch(Matcher);

impl TextSearch {
    /// Compiles `query` with the given options.
    ///
    /// # Errors
    ///
    /// Returns a description of the syntax error when the regular expression is invalid.
    pub fn new(
        query: &str,
        case_sensitive: bool,
        whole_word: bool,
        regex: bool,
    ) -> Result<Self, String> {
        let options = Options {
            case_sensitive,
            whole_word,
            regex,
        };
        Matcher::new(query, options).map(TextSearch)
    }

    /// Returns whether `text` contains a match; empty matches are ignored.
    pub fn is_match(&self, text: &str) -> bool {
        self.0
            .find_all(text, |_, _| ControlFlow::Break(()))
            .is_break()
    }

    /// Returns all non-overlapping matches in `text` as byte ranges, in order.
    pub fn find_all(&self, text: &str) -> Vec<(usize, usize)> {
        let mut found = Vec::new();
        let _ = self.0.find_all(text, |start, end| {
            found.push((start, end));
            ControlFlow::Continue(())
        });
        found
    }
}
