//! 两个桌面应用共享的终端交互状态与纯终端逻辑。

pub mod layout;
pub mod selection;
pub mod text;
pub mod viewport;

pub use layout::{DisplayFold, DisplayLayout, PreviewState, ViewRow};
pub use selection::{Point, Selection, Unit, char_boundary, selected_columns, selection_range};
pub use viewport::{ViewportState, scroll_offset, scroll_position, viewport_position};
