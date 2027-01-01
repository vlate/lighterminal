//! 终端网格与界面控件的绘制：颜色换算、按样式分段绘制一行、块元素、Powerline 分隔符、
//! 下划线与光标，以及标签与输入框共用的绘制原语。
//!
//! 各函数只依赖 [`RenderCtx`]、[`UiCtx`] 提供的配色与度量参数，不访问宿主应用的状态；
//! 原 Winc 应用的终端面板与独立终端应用共用本模块。

pub mod block;
pub mod chrome;
pub mod ligature;
pub mod line;
pub mod paint;
pub mod powerline;
pub mod shaped;
pub mod text;

pub use block::{block_parts, draw_block_element};
pub use chrome::{
    TAB_DOT, TAB_H, TAB_PAD_X, TAB_TAIL, TAB_TEXT_X, draw_tab_close, draw_tab_fill, draw_tab_label,
    field_box, over, tab_close, tab_width,
};
pub use line::{
    CURLY_STEP, Cluster, CursorLook, Segment, TEXT_LINE_WIDTH, cluster_at, draw_curly_underline,
    draw_cursor, draw_line, segments, width_at,
};
pub use paint::{Colors, Paint, is_shape};
pub use powerline::draw_powerline;
pub use shaped::{SHAPED_RUN, draw_shaped_run, joins};
pub use text::{UiCtx, ellipsize, fit, fit_with, truncate_end};

use cpui_render::Rect;
use winc_theme::Palette;

/// 终端绘制所需的界面状态；一次绘制开始时由宿主构造。
///
/// 宿主应用从主题与字体度量生成它，绘制函数据此换算颜色、字格与基线，不再直接读取应用状态。
#[derive(Debug, Clone, Copy)]
pub struct RenderCtx<'a> {
    /// 绘制用的配色（当前窗口配色或终端配色）。
    pub palette: &'a Palette,
    /// 终端网格每格的宽度（逻辑像素）。
    pub cell: f32,
    /// 终端字体的大小（逻辑像素）。
    pub font_size: f32,
    /// 删除线距基线的高度基准（逻辑像素）。
    pub x_height: f32,
    /// 字格中基线以上的高度（逻辑像素）。
    pub ascent: f32,
    /// 字格中基线以下的高度（逻辑像素）。
    pub descent: f32,
    /// 是否启用代码字体的连字。
    pub ligatures: bool,
}

impl<'a> RenderCtx<'a> {
    /// 按整屏反色、最低对比度与粗体亮色设置构造一行文字的配色。
    pub fn colors(&self, reverse: bool, min: f32, bright: bool) -> Colors<'a> {
        Colors::new(self.palette, reverse, min, bright)
    }
}

/// 返回 `rect` 中文字基线的纵坐标：文字块按 `ascent` 与 `descent` 在 `rect` 中垂直居中。
pub fn baseline_in(rect: Rect, ascent: f32, descent: f32) -> f32 {
    (rect.y + (rect.h - (ascent + descent)) / 2.0 + ascent).round()
}
