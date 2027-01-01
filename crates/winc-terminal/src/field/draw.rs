//! 单行输入框的绘制：选区、文本、输入法组字和光标，与宿主应用的窗口状态无关。

use cpui_render::{Color, Font, Frame, Rect};
use unicode_segmentation::UnicodeSegmentation;

use super::{FieldView, TextField};
use crate::render::text::{UiCtx, fit};

/// 遮盖输入框中一个圆点占的宽度（逻辑像素）。
pub const MASK_W: f32 = 10.0;
/// 遮盖输入框中圆点的直径（逻辑像素）：不随字体变化，圆点大小在各平台上一致。
pub const MASK_DOT: f32 = 6.0;
/// 输入光标的宽度（逻辑像素）。
pub const CARET_W: f32 = 1.5;

/// 单行输入框绘制所需的宿主状态。
pub struct FieldCtx<'a> {
    /// 界面文字的配色、字号与度量。
    pub text: UiCtx<'a>,
    /// 输入法组字中的文字；没有组字时为空串。
    pub preedit: &'a str,
    /// 输入法在组字文字中的光标（字节偏移）；输入法要求隐藏时为 `None`。
    pub preedit_cursor: Option<usize>,
    /// 光标当前是否处于闪烁的可见阶段。
    pub caret_visible: bool,
}

/// 从 `x` 起绘制 `count` 个圆点，返回末尾的横坐标。
pub fn draw_mask(frame: &mut Frame<'_>, x: f32, area: Rect, count: usize, color: Color) -> f32 {
    let y = area.y + (area.h - MASK_DOT) / 2.0;
    for i in 0..count {
        let dot_x = x + i as f32 * MASK_W + (MASK_W - MASK_DOT) / 2.0;
        let dot = Rect::new(dot_x, y, MASK_DOT, MASK_DOT);
        frame.rect_clipped(dot, MASK_DOT / 2.0, color, area);
    }
    x + count as f32 * MASK_W
}

/// 返回绘制用的文字：制表符换成空格。两者都占一个字节，字素边界的字节偏移不变。
pub fn tabs_as_spaces(text: &str) -> std::borrow::Cow<'_, str> {
    match text.contains('\t') {
        true => text.replace('\t', " ").into(),
        false => text.into(),
    }
}

/// 绘制输入光标：在 `row` 内垂直居中，不超出 `clip`。
///
/// `x` 是字素边界的横坐标，光标以该边界为中线：两侧的字形都不被光标遮住。
pub fn draw_field_caret(
    ctx: &FieldCtx<'_>,
    frame: &mut Frame<'_>,
    x: f32,
    row: Rect,
    clip: Rect,
    note_blink: &mut dyn FnMut(Rect),
) {
    let x = (x - CARET_W / 2.0).min(clip.right() - CARET_W);
    let rect = Rect::new(x, row.y + (row.h - 16.0) / 2.0, CARET_W, 16.0);
    note_blink(rect.intersect(clip));
    if ctx.caret_visible {
        frame.rect_clipped(rect, 0.0, ctx.text.palette.caret, clip);
    }
}

/// 绘制单行输入框：选区、文本、输入法组字和光标，并把本次绘制的几何信息写入 `field.view`。
///
/// 文本比 `area` 宽时横向滚动，使光标始终可见。`dim_unfocused` 为真时，失去焦点后文字变淡并
/// 保留非活动选区；有焦点时返回光标的矩形，供输入法候选框定位。
#[allow(clippy::too_many_arguments)]
pub fn draw_single_line(
    ctx: &FieldCtx<'_>,
    frame: &mut Frame<'_>,
    area: Rect,
    field: &mut TextField,
    placeholder: &str,
    focused: bool,
    dim_unfocused: bool,
    note_blink: &mut dyn FnMut(Rect),
) -> Option<Rect> {
    let p = ctx.text.palette;
    let ui = ctx.text.ui;
    let ui_ctx = ctx.text;
    let font = Font::ui(ui);
    let put = |frame: &mut Frame<'_>, x: f32, text: &str, color: Color| {
        ui_ctx.ui_text(frame, x, area, text, color, area)
    };
    let preedit = if focused { ctx.preedit } else { "" };
    // 遮盖输入框把每个字素绘制为一个圆点，输入法组字中的文本同样遮盖。
    let masked = field.is_masked();
    let count = |text: &str| text.graphemes(true).count();

    // 记录每个字素簇（grapheme）边界相对文本起点的 x 偏移（逻辑像素）。文字和字号都没变时沿用
    // 上一帧量好的结果（`FieldView::measured`）：输入框每帧都画，文字很长时测量是主要开销。
    let mut stops = std::mem::take(&mut field.view.stops);
    let size = font.size;
    let fresh = field
        .view
        .measured
        .as_ref()
        .is_some_and(|(text, at)| text == field.text() && *at == size);
    if !fresh || stops.is_empty() {
        stops.clear();
        let mut width = 0.0;
        stops.push((0, 0.0));
        let widths = match masked {
            true => Vec::new(),
            false => grapheme_widths(frame, font, &tabs_as_spaces(field.text())),
        };
        for (k, (start, grapheme)) in field.text().grapheme_indices(true).enumerate() {
            width += widths.get(k).copied().unwrap_or(MASK_W);
            stops.push((start + grapheme.len(), width));
        }
        field.view.measured = Some((field.text().to_owned(), size));
    }
    let width = stops.last().map_or(0.0, |&(_, x)| x);

    // 仅当光标（连同输入法组字中的文本）超出可见范围时才横向滚动；文本变短时滚动量相应回收。
    let caret_x = stops[stops.partition_point(|&(pos, _)| pos < field.caret())].1;
    let preedit_w = if masked {
        count(preedit) as f32 * MASK_W
    } else {
        frame.measure(font, preedit)
    };
    let room = area.w - 4.0;
    let mut scroll = field.view.scroll;
    // 滚轮滚动之后，光标和文字都未变化时不跟随光标。
    let here = (field.caret(), field.text().len());
    let wheeled = field
        .view
        .wheeled
        .filter(|&at| at == here && preedit.is_empty());

    if wheeled.is_none() {
        if caret_x + preedit_w - scroll > room {
            scroll = caret_x + preedit_w - room;
        }
        scroll = scroll.min(caret_x);
    }

    scroll = scroll.min((width + preedit_w - room).max(0.0)).max(0.0);
    let origin = area.x - scroll;
    field.view = FieldView {
        area,
        origin,
        scroll,
        stops,
        measured: field.view.measured.take(),
        wheeled,
        ..FieldView::default()
    };

    let text = tabs_as_spaces(field.text());
    let text = text.as_ref();
    let caret_rect = |x: f32| Rect::new(x, area.y + (area.h - 16.0) / 2.0, 2.0, 16.0);

    if text.is_empty() && preedit.is_empty() {
        let shown = fit(frame, placeholder, ui, area.w, false);
        ui_ctx.ui_text(frame, area.x, area, &shown, p.text_dim, area);

        // 没有文本时，光标绘制在占位文本左侧，不覆盖占位文本的第一个字符。
        if focused {
            draw_field_caret(
                ctx,
                frame,
                area.x - 3.0,
                area,
                area.inset(-3.0, 0.0),
                note_blink,
            );
        }

        return focused.then(|| caret_rect(area.x));
    }

    let (from, to) = field.selection();

    if from != to && (focused || dim_unfocused) {
        let (x0, x1) = (origin + field.view.x_of(from), origin + field.view.x_of(to));
        let rect = Rect::new(x0, area.y + (area.h - 20.0) / 2.0, x1 - x0, 20.0);
        let color = if focused {
            p.selection
        } else {
            p.selected_inactive
        };
        frame.rect_clipped(rect, 3.0, color, area);
    }

    // 输入法组字中的文本插在光标处，绘制在光标前后两段文本之间。
    let color = if focused || !dim_unfocused {
        p.text
    } else {
        p.text_muted
    };
    let (before, after) = text.split_at(field.caret());
    let mut x = if masked {
        draw_mask(frame, origin, area, count(before), color)
    } else {
        put(frame, origin, before, color)
    };

    // 光标：组字时位于输入法在组字文字中的光标处，输入法要求隐藏时不显示。
    let mut caret = Some(x);
    if !preedit.is_empty() {
        let start = x;
        x = if masked {
            draw_mask(frame, x, area, count(preedit), p.text)
        } else {
            put(frame, x, preedit, p.text)
        };
        let underline = Rect::new(start, area.y + area.h / 2.0 + 8.0, x - start, 1.0);
        frame.rect_clipped(underline, 0.0, p.accent, area);
        caret = ctx.preedit_cursor.map(|at| {
            let head = &preedit[..at];
            match masked {
                true => start + count(head) as f32 * MASK_W,
                false => start + frame.measure(font, head),
            }
        });
    }

    if masked {
        draw_mask(frame, x, area, count(after), color);
    } else {
        put(frame, x, after, color);
    }

    // 有选区时不显示光标，选区本身已指示位置。
    if let Some(caret) = caret.filter(|_| focused && from == to) {
        draw_field_caret(ctx, frame, caret, area, area.inset(-3.0, 0.0), note_blink);
    }

    focused.then(|| caret_rect(caret.unwrap_or(x)))
}

/// 返回 `text` 中每个字素按字体 `font` 绘制时所占的宽度（逻辑像素），换行符为 0。
///
/// 界面文字整行排版，有字距调整和连字：单独量每个字素再相加，会与绘制出的位置错开。每段（两个
/// 换行符之间）各按一行排版。
pub fn grapheme_widths(frame: &mut Frame<'_>, font: Font, text: &str) -> Vec<f32> {
    let mut widths = Vec::new();
    for (k, paragraph) in text.split('\n').enumerate() {
        if k > 0 {
            widths.push(0.0);
        }
        let chars: Vec<char> = paragraph.chars().collect();
        let advances = frame.advances(font, &chars);
        let mut at = 0;
        for grapheme in paragraph.graphemes(true) {
            let n = grapheme.chars().count();
            widths.push(advances[at..at + n].iter().sum());
            at += n;
        }
    }
    widths
}
