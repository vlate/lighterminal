//! Resolves the terminal cursor shape and blink state from program preferences and
//! user settings.

use winc_pty::protocol::{Cursor, CursorShape};

/// User preference for the cursor shape when a program does not specify one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorPreference {
    /// Vertical bar.
    Line,
    /// Filled block.
    Block,
    /// Underline.
    Underline,
}

/// Returns the effective cursor shape and blink state.
///
/// Program-provided values take precedence; otherwise the user's preference is used.
pub fn resolve(
    cursor: Cursor,
    preference: CursorPreference,
    blinking: bool,
) -> (CursorShape, bool) {
    let shape = cursor.shape.unwrap_or(match preference {
        CursorPreference::Line => CursorShape::Bar,
        CursorPreference::Block => CursorShape::Block,
        CursorPreference::Underline => CursorShape::Underline,
    });
    let blink = cursor.blink.unwrap_or(blinking);
    (shape, blink)
}
