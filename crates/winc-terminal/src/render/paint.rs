//! 终端颜色换算：把程序指定的颜色与样式换成界面颜色。

use cpui_render::Color;
use winc_pty::protocol::{Attrs, Color as TermColor, Style};
use winc_theme::{Palette, readable};

/// 一段文字绘制用的颜色（见 [`Colors::style`]）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Paint {
    /// 文字的颜色：已按最低对比度调整。
    pub fg: Color,
    /// 以颜色拼接图形的字符（见 [`is_shape`]）的颜色：程序指定的字色，不按对比度调整。
    pub shape: Color,
    /// 底色；是默认底色时为 `None`，不必绘制。
    pub bg: Option<Color>,
}

/// 字符 `c` 是否以颜色拼接图形：制表符与方块元素（U+2500–259F）、Powerline 分隔符
/// （U+E0B0–E0D7）。
///
/// 这类字符的字色须与相邻格子的底色完全一致，图形才能与相邻的色块衔接；提高对比度会改变字色，
/// 衔接处出现颜色不同的色块，因此不做对比度调整。
pub fn is_shape(c: char) -> bool {
    matches!(c, '\u{2500}'..='\u{259f}' | '\u{e0b0}'..='\u{e0d7}')
}

/// 把终端的颜色换成界面颜色。
pub struct Colors<'a> {
    /// 绘制用的配色。
    p: &'a Palette,
    /// 整屏反色（DECSCNM）。
    pub reverse: bool,
    /// 对比度保护的最低对比度（0 表示关）。
    pub min: f32,
    /// 粗体的前 8 种颜色绘制成亮色（`terminal.boldIsBright`）。
    pub bright: bool,
}

impl<'a> Colors<'a> {
    /// 按配色、整屏反色、最低对比度与粗体亮色设置构造颜色换算。
    pub fn new(p: &'a Palette, reverse: bool, min: f32, bright: bool) -> Self {
        Colors {
            p,
            reverse,
            min,
            bright,
        }
    }

    /// 默认字色；已按整屏反色调整。
    pub fn default_fg(&self) -> Color {
        if self.reverse {
            self.p.editor_bg
        } else {
            self.p.syntax_text
        }
    }

    /// 默认底色；已按整屏反色调整。
    pub fn default_bg(&self) -> Color {
        if self.reverse {
            self.p.syntax_text
        } else {
            self.p.editor_bg
        }
    }

    /// 把程序指定的颜色换成界面颜色；默认色取 `default`。
    pub fn resolve(&self, color: TermColor, default: Color) -> Color {
        match color {
            TermColor::Default => default,
            TermColor::Indexed(i @ 0..=15) => self.p.ansi[usize::from(i)],
            TermColor::Indexed(i) => {
                let [r, g, b] = winc_pty::protocol::Theme::default().color(i);
                rgb(r, g, b)
            }
            TermColor::Rgb(r, g, b) => rgb(r, g, b),
        }
    }

    /// 一段文字绘制用的颜色：反色、淡色、隐藏都算进去。
    pub fn style(&self, style: &Style) -> Paint {
        let attrs = style.attrs;
        let fg = match style.fg {
            TermColor::Indexed(i @ 0..=7) if self.bright && attrs.has(Attrs::BOLD) => {
                TermColor::Indexed(i + 8)
            }
            fg => fg,
        };
        let mut fg = self.resolve(fg, self.default_fg());
        let mut bg = match style.bg {
            TermColor::Default => None,
            color => Some(self.resolve(color, self.default_bg())),
        };
        if attrs.has(Attrs::INVERSE) {
            let back = bg.unwrap_or_else(|| self.default_bg());
            bg = Some(fg);
            fg = back;
        }
        let under = bg.unwrap_or_else(|| self.default_bg());
        if attrs.has(Attrs::DIM) {
            fg = blend(fg, under, 0.5);
        }
        if attrs.has(Attrs::HIDDEN) {
            fg = under;
        }
        let shape = fg;
        if !attrs.has(Attrs::HIDDEN) && !attrs.has(Attrs::DIM) {
            // 淡色是程序有意压低的亮度，不再提高对比度。
            fg = readable(fg, under, self.min);
        }
        Paint { fg, shape, bg }
    }
}

fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::hex(u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b))
}

/// `fg` 和 `bg` 按 `t`（`fg` 的比例）调和。
fn blend(fg: Color, bg: Color, t: f32) -> Color {
    let mix = |a: f32, b: f32| a * t + b * (1.0 - t);
    Color {
        r: mix(fg.r, bg.r),
        g: mix(fg.g, bg.g),
        b: mix(fg.b, bg.b),
        a: 1.0,
    }
}
