//! 两个桌面应用共享的终端交互状态、绘制原语与通用界面工具（输入框、图标、过渡动画、文字排版）。

pub mod animation;
pub mod blocks;
pub mod cursor;
pub mod field;
pub mod find;
pub mod host;
pub mod icons;
pub mod images;
pub mod input;
pub mod layout;
pub mod locate;
pub mod panel;
pub mod paste;
pub mod render;
pub mod selection;
pub mod shells;
pub mod text;
pub mod viewport;

pub use layout::{DisplayFold, DisplayLayout, PreviewState, ViewRow};
pub use selection::{Point, Selection, Unit, char_boundary, selected_columns, selection_range};
pub use viewport::{ViewportState, scroll_offset, scroll_position, viewport_position};
