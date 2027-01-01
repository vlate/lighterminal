//! 界面文字的排版：度量、截断与垂直居中绘制。
//!
//! 字号为逻辑像素；[`UiCtx`] 由宿主在绘制时构造，携带界面字号、字体度量与配色。终端标签栏、
//! 竖向列表、输入框等界面绘制共用本模块，不依赖宿主应用的状态。

use std::borrow::Cow;

use cpui_render::{Color, Font, Frame, Rect};
use unicode_segmentation::UnicodeSegmentation;
use winc_theme::Palette;

/// 界面文字绘制所需的字号、字体度量与配色。
#[derive(Debug, Clone, Copy)]
pub struct UiCtx<'a> {
    /// 当前配色。
    pub palette: &'a Palette,
    /// 正文字号（逻辑像素）。
    pub ui: f32,
    /// 小字号（逻辑像素）。
    pub ui_small: f32,
    /// 界面字体的小写字母高度（逻辑像素），用于垂直居中。
    pub x_height: f32,
    /// 界面字体的大写字母高度（逻辑像素），用于垂直居中。
    pub cap_height: f32,
}

impl<'a> UiCtx<'a> {
    /// 返回字号为 `size` 的界面文本的视觉中心相对行中心的偏移（逻辑像素）。
    pub fn optical_center(&self, size: f32) -> f32 {
        let k = size / self.ui;
        (self.x_height + self.cap_height) * k / 4.0
    }

    /// 返回字号为 `size` 的界面文本在 `row` 内垂直居中时的基线 y 坐标（逻辑像素，取整）。
    pub fn baseline(&self, row: Rect, size: f32) -> f32 {
        (row.y + row.h / 2.0 + self.optical_center(size)).round()
    }

    /// 返回与 `row` 内字号为 `size` 的界面文本对齐的图标中心 y 坐标（逻辑像素）。
    pub fn icon_center_y(&self, row: Rect, size: f32) -> f32 {
        let center = self.baseline(row, size) - self.optical_center(size);
        (center * 2.0).round() / 2.0
    }

    /// 在 `row` 内垂直居中绘制一段字号为 `size` 的界面文本，返回文本末尾的 x 坐标。
    ///
    /// `(x, row)` 为文本起点的 x 和所在的行；超出 `clip` 的部分不绘制。
    pub fn label(
        &self,
        frame: &mut Frame<'_>,
        size: f32,
        (x, row): (f32, Rect),
        text: &str,
        color: Color,
        clip: Rect,
    ) -> f32 {
        let baseline = self.baseline(row, size);
        frame.text(Font::ui(size), (x, baseline), text, color, clip)
    }

    /// 在 `row` 内按正文字号垂直居中绘制一段界面文本，返回文本末尾的 x 坐标。
    pub fn ui_text(
        &self,
        frame: &mut Frame<'_>,
        x: f32,
        row: Rect,
        text: &str,
        color: Color,
        clip: Rect,
    ) -> f32 {
        self.label(frame, self.ui, (x, row), text, color, clip)
    }

    /// 在 `row` 内按小字号垂直居中绘制一段界面文本，返回文本末尾的 x 坐标。
    pub fn ui_text_small(
        &self,
        frame: &mut Frame<'_>,
        x: f32,
        row: Rect,
        text: &str,
        color: Color,
        clip: Rect,
    ) -> f32 {
        self.label(frame, self.ui_small, (x, row), text, color, clip)
    }
}

/// 把字号为 `size` 的界面文本截短到 `max`（逻辑像素）以内，超出时从末尾截断并接上「…」。
///
/// 保留开头部分，「…」前不留空白。项目名、分支名、提交说明按开头辨认，保留开头即可识别条目。
pub fn truncate_end<'a>(frame: &mut Frame<'_>, text: &'a str, size: f32, max: f32) -> Cow<'a, str> {
    fit(frame, text, size, max, false)
}

/// 把字号为 `size` 的界面文本截短到 `max`（逻辑像素）以内，超出时从中间截断，保留开头和
/// 结尾（例如文件扩展名）。
pub fn ellipsize<'a>(frame: &mut Frame<'_>, text: &'a str, size: f32, max: f32) -> Cow<'a, str> {
    fit(frame, text, size, max, true)
}

/// 把文本截短到 `max`（逻辑像素）宽以内并接上「…」；[`truncate_end`] 与 [`ellipsize`] 的实现。
///
/// `middle` 为真时从中间截短（开头比结尾多留一个字素），否则从末尾截短。截短按字素进行
/// （带肤色修饰或组合字符的 emoji、带声调的字母各算一个字素），不会切开字素。先按各字素的宽度
/// 之和估出保留几个，再量整段结果校正：整段排版有字距调整，与逐个相加略有出入。从中间截短时
/// 至少截掉一个字素，避免原文完整却多出「…」。
pub fn fit<'a>(
    frame: &mut Frame<'_>,
    text: &'a str,
    size: f32,
    max: f32,
    middle: bool,
) -> Cow<'a, str> {
    fit_with(frame, text, size, Font::ui, max, middle)
}

/// 与 [`fit`] 相同，文本的字体为 `font(size)`：界面里的等宽文本用 `Font::mono`。
pub fn fit_with<'a>(
    frame: &mut Frame<'_>,
    text: &'a str,
    size: f32,
    font: fn(f32) -> Font,
    max: f32,
    middle: bool,
) -> Cow<'a, str> {
    if text.is_empty() || frame.measure(font(size), text) <= max {
        return Cow::Borrowed(text);
    }
    // 每个字素在 `text` 里的字节偏移和宽度。
    let chars: Vec<(usize, f32)> = text
        .grapheme_indices(true)
        .map(|(i, g)| (i, frame.measure(font(size), g)))
        .collect();
    let n = chars.len();
    // 保留 `keep` 个字素时，开头留 `keep - keep / 2` 个、结尾留 `keep / 2` 个；`keep` 每增加 1，
    // 偶数时开头多一个，奇数时结尾多一个，宽度随 `keep` 单调不减。
    let added = |keep: usize| match (middle, keep % 2) {
        (true, 1) => chars[n - 1 - keep / 2].1,
        (true, _) => chars[keep / 2].1,
        (false, _) => chars[keep].1,
    };
    let limit = if middle { n - 1 } else { n };
    let (mut keep, mut width) = (0, frame.measure(font(size), "…"));
    while keep < limit && width + added(keep) <= max {
        width += added(keep);
        keep += 1;
    }
    let byte = |i: usize| chars.get(i).map_or(text.len(), |c| c.0);
    let shortened = |keep: usize| {
        let (head, tail) = if middle {
            (keep - keep / 2, keep / 2)
        } else {
            (keep, 0)
        };
        // 「…」前面不留空白（截在两个词之间时开头会以空格结尾）。
        let (head, tail) = (text[..byte(head)].trim_end(), &text[byte(n - tail)..]);
        format!("{head}…{tail}")
    };
    let mut out = shortened(keep);
    while keep > 0 && frame.measure(font(size), &out) > max {
        keep -= 1;
        out = shortened(keep);
    }
    while keep < limit {
        let longer = shortened(keep + 1);
        if frame.measure(font(size), &longer) > max {
            break;
        }
        (keep, out) = (keep + 1, longer);
    }
    Cow::Owned(out)
}
