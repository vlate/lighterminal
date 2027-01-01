//! 终端网格每一行的绘制：按样式分段、底色与选区、字符与连字、下划线、光标。

use cpui_render::{Color, Font, Frame, Rect, Stroke};
use winc_core::text::shaping::needs_shaping;
use winc_pty::protocol::{Attrs, CursorShape, Line, Style, Underline};
use winc_pty::width::{cells, char_width, is_emoji_tail};
use winc_theme::TERMINAL_FONT;

use crate::render::block::draw_block_element;
use crate::render::ligature::ligature_at;
use crate::render::paint::{Colors, Paint, is_shape};
use crate::render::powerline::draw_powerline;
use crate::render::shaped::{self, SHAPED_RUN};
use crate::render::{RenderCtx, baseline_in};

/// 文字装饰线（波浪下划线、删除线）的线宽（逻辑像素，1）。
pub const TEXT_LINE_WIDTH: f32 = 1.0;

/// 波浪下划线每一笔的水平跨度（逻辑像素，2），即半个周期。
///
/// 每笔在上下两个高度之间斜行，相邻两笔方向相反，连成周期 4、高 2 的折线，在常见字号下起伏清楚。
pub const CURLY_STEP: f32 = 2.0;

/// 字符 `c` 是否是可向右侧空格借宽的 Unicode 私有区图标（Nerd Font 等），不含拼接图形。
fn is_private_use(c: char) -> bool {
    !is_shape(c)
        && matches!(
            c,
            '\u{e000}'..='\u{f8ff}' | '\u{f0000}'..='\u{ffffd}' | '\u{100000}'..='\u{10fffd}'
        )
}

/// 私有区图标占据 1 格且紧邻的下一格为空格、背景与选区一致时，允许向右侧借用 1 格宽度。
#[allow(clippy::too_many_arguments)]
fn spare_cell(
    c: char,
    w: usize,
    col: usize,
    part_idx: usize,
    after: &str,
    parts: &[Segment<'_>],
    styles: &[Paint],
    marks: &[(usize, usize, Color)],
    cell: f32,
    row_width: f32,
) -> usize {
    if w != 1 || !is_private_use(c) {
        return 0;
    }
    let next = col + 1;
    if (next as f32 + 1.0) * cell > row_width + 0.5 {
        return 0;
    }
    if marks
        .iter()
        .any(|&(s, e, _)| (s..e).contains(&col) != (s..e).contains(&next))
    {
        return 0;
    }
    if let Some((next_ch, _)) = cells(after).find(|&(_, w)| w > 0) {
        return usize::from(next_ch == ' ');
    }
    let current_bg = styles[part_idx].bg;
    if let Some((next_part, next_style)) = parts.get(part_idx + 1).zip(styles.get(part_idx + 1))
        && next_part.start == next
    {
        let clean = next_style.bg == current_bg
            && next_part.style.attrs.underline() == Underline::None
            && !next_part.style.attrs.has(Attrs::STRIKE);
        return usize::from(
            clean
                && cells(next_part.text)
                    .find(|&(_, w)| w > 0)
                    .is_some_and(|(ch, _)| ch == ' '),
        );
    }
    usize::from(current_bg.is_none())
}

/// 一行里的一段：从第几格到第几格，文字和样式。
pub struct Segment<'a> {
    /// 起始格（从 0 起）。
    pub start: usize,
    /// 结束格（不含）；宽字占两格。
    pub end: usize,
    /// 这一段的文字（`line.text` 中的一段）。
    pub text: &'a str,
    /// 绘制这一段用的颜色与属性。
    style: Style,
}

/// 按样式段把一行切开。
pub fn segments(line: &Line) -> Vec<Segment<'_>> {
    let default = [winc_pty::protocol::Run {
        start: 0,
        style: Style::default(),
    }];
    let runs = if line.runs.is_empty() {
        &default[..]
    } else {
        &line.runs[..]
    };

    let mut out = Vec::with_capacity(runs.len());
    let (mut col, mut byte) = (0, 0);
    let mut chars = cells(&line.text).peekable();
    for (i, run) in runs.iter().enumerate() {
        let until = runs.get(i + 1).map_or(usize::MAX, |r| usize::from(r.start));
        let (start, from) = (col, byte);
        while let Some(&(c, w)) = chars.peek() {
            // 组合字符跟着前一个字，留在这一段里。
            if w > 0 && col >= until {
                break;
            }
            col += w;
            byte += c.len_utf8();
            chars.next();
        }
        out.push(Segment {
            start,
            end: col,
            text: &line.text[from..byte],
            style: run.style,
        });
    }
    out
}

/// 绘制一行。
///
/// `marks` 是要铺的底色（选区、查找的匹配）：（起始格，结束格，颜色）。
#[allow(clippy::too_many_arguments)]
pub fn draw_line(
    ctx: &RenderCtx<'_>,
    frame: &mut Frame<'_>,
    colors: &Colors<'_>,
    line: &Line,
    row: Rect,
    baseline: f32,
    marks: &[(usize, usize, Color)],
    clip: Rect,
) {
    let (cell, size) = (ctx.cell, ctx.font_size);
    let parts = segments(line);
    let styles: Vec<Paint> = parts.iter().map(|p| colors.style(&p.style)).collect();
    let x_of = |col: usize| row.x + col as f32 * cell;

    for (part, paint) in parts.iter().zip(&styles) {
        if let Some(bg) = paint.bg
            && part.end > part.start
        {
            let rect = Rect::new(
                x_of(part.start),
                row.y,
                (part.end - part.start) as f32 * cell,
                row.h,
            );
            frame.rect_clipped(rect, 0.0, bg, clip);
        }
    }
    for &(start, end, color) in marks {
        // 面板刚变窄、重排好的屏幕还没回来时，选区的起点可能在新的宽度外面：底色最多铺 10000 格，
        // 屏幕宽度远小于这个上限，异常的值不会画到屏幕外。
        let end = end.min(start + 10_000).max(start);
        let rect = Rect::new(x_of(start), row.y, (end - start) as f32 * cell, row.h);
        frame.rect_clipped(rect, 0.0, color, clip);
    }

    let ligatures = ctx.ligatures;
    let mut chars: Vec<char> = Vec::new();
    for (part_idx, (part, &Paint { fg, shape, .. })) in parts.iter().zip(&styles).enumerate() {
        let attrs = part.style.attrs;
        let mut font = Font::new(TERMINAL_FONT, size);
        if attrs.has(Attrs::BOLD) {
            font = font.bold();
        }
        font.italic = attrs.has(Attrs::ITALIC);
        let mut col = part.start;
        // 前一个占格子的字：所在列和占几格，组合字符画在它上面。
        let mut base: Option<(usize, usize)> = None;
        // 当前字符在 `part.text` 中的字节偏移。emoji 序列随首字符整体绘制；
        // `joined` 之前的字符已经绘制。
        let (mut offset, mut joined) = (0, 0);
        // 当前字符在 `part.text` 中的字符序号。
        let mut index = 0;
        if !attrs.has(Attrs::HIDDEN) {
            if !part.text.is_empty()
                && part.text.bytes().all(|b| (0x20..=0x7e).contains(&b))
                && (!ligatures || !part.text.bytes().any(|b| b.is_ascii_punctuation()))
            {
                frame.cell_ascii_run(
                    font,
                    (x_of(part.start), baseline),
                    cell,
                    part.text,
                    fg,
                    clip,
                );
            } else {
                if ligatures {
                    chars.clear();
                    chars.extend(part.text.chars());
                }
                for (c, w) in cells(part.text) {
                    index += 1;
                    let rest = &part.text[offset..];
                    offset += c.len_utf8();
                    if offset <= joined {
                        col += w;
                        continue;
                    }
                    if w == 0 {
                        if !is_emoji_tail(c) {
                            let at = base.map(|(at, cells)| (x_of(at), cells));
                            draw_mark(frame, (font, cell), (at, x_of(col), baseline), c, fg, clip);
                        }
                        continue;
                    }
                    base = Some((col, w));
                    let at = Rect::new(x_of(col), row.y, w as f32 * cell, row.h);
                    let fg = if is_shape(c) { shape } else { fg };
                    let start = (x_of(col), baseline);
                    // 连字只含单格的 ASCII 符号，字节数、字符数和格数相同，且不越出本段的样式。
                    if ligatures
                        && let Some(end) =
                            ligature_at(&chars, index - 1, (chars.len(), chars.len()))
                    {
                        let len = end - (index - 1);
                        if frame.cell_ligatures(font, start, cell, &rest[..len], fg, clip) {
                            joined = offset - c.len_utf8() + len;
                            base = Some((col + len - 1, 1));
                            col += w;
                            continue;
                        }
                    }
                    if let Some(drawn) =
                        draw_shaped(frame, (font, cell), start, rest, true, fg, clip)
                    {
                        joined = offset - c.len_utf8() + drawn;
                        col += w;
                        continue;
                    }
                    // 序列占其中各字符的格数之和：国旗的两个区域指示符各占一格。
                    let whole = sequence_prefix(rest).filter(|unit| {
                        let span = cells(unit).map(|(_, w)| w).sum();
                        let x = x_of(col);
                        frame.cell_sequence(size, (x, baseline), cell, span, unit, fg, clip)
                    });
                    if let Some(unit) = whole {
                        joined = offset - c.len_utf8() + unit.len();
                    } else if c != ' '
                        && !draw_block_element(frame, c, at, fg, clip)
                        && !draw_powerline(frame, c, at, fg, clip)
                    {
                        let at = (x_of(col), baseline);
                        let spare = spare_cell(
                            c,
                            w,
                            col,
                            part_idx,
                            &part.text[offset..],
                            &parts,
                            &styles,
                            marks,
                            cell,
                            row.w,
                        );
                        let span = cpui_render::CellSpan::new(w).with_spare(spare);
                        frame.cell_char_in(font, at, cell, span, c, fg, clip);
                    }
                    col += w;
                }
            }
        }
        let span = |y: f32, h: f32| {
            Rect::new(
                x_of(part.start),
                y,
                (part.end - part.start) as f32 * cell,
                h,
            )
        };
        let underline = attrs.underline();
        if underline != Underline::None && part.end > part.start {
            let color = match part.style.underline_color {
                winc_pty::protocol::Color::Default => fg,
                c => colors.resolve(c, fg),
            };
            let (x0, x1) = (x_of(part.start), x_of(part.end));
            draw_underline(frame, underline, (x0, x1), baseline + 2.0, color, clip);
        }
        if attrs.has(Attrs::STRIKE) && part.end > part.start {
            let y = (baseline - ctx.x_height / 2.0).round();
            frame.rect_clipped(span(y, 1.0), 0.0, fg, clip);
        }
    }
}

/// 整形绘制 `text` 开头需要整形的一段文字（见 [`shaped::draw_shaped_run`]），返回绘制的字节数；
/// 开头只有一个不需要整形的字符时不绘制，返回 `None`。`whole` 为假时只画第一个字形簇。
fn draw_shaped(
    frame: &mut Frame<'_>,
    font: (Font, f32),
    at: (f32, f32),
    text: &str,
    whole: bool,
    color: Color,
    clip: Rect,
) -> Option<usize> {
    let mut chars = text.char_indices();
    let (_, first) = chars.next()?;
    let (mut end, mut count, mut more) = (first.len_utf8(), 1, false);
    for (at, c) in chars.take_while(|&(_, c)| shaped::joins(c)) {
        if count == SHAPED_RUN {
            more = true;
            break;
        }
        (end, count) = (at + c.len_utf8(), count + 1);
    }
    if count == 1 && !needs_shaping(first) {
        return None;
    }
    let run = &text[..end];
    let drawn =
        shaped::draw_shaped_run(frame, font, at, run, char_width, (whole, more), color, clip);
    (drawn > 0).then_some(drawn)
}

/// `text` 以多字符的 emoji 序列开头时返回该序列，否则返回 `None`。
fn sequence_prefix(text: &str) -> Option<&str> {
    let mut chars = text.chars();
    let (first, next) = (chars.next()?, chars.next()?);
    if !winc_emoji::may_join(first, next) {
        return None;
    }
    let len = winc_emoji::sequence_len(text.chars());
    let end = text
        .char_indices()
        .nth(len)
        .map_or(text.len(), |(at, _)| at);
    (len > 1).then(|| &text[..end])
}

/// 绘制组合字符（重音符号），它不占格子。
///
/// 字形不占宽度时（多数字体），原点放在所附的字结束处（`end`）、不做居中，与编辑区的画法相同：字形
/// 自带向左的偏移，落在前一个字上。有的等宽字体给组合字符一整格的宽度、字形画在这一格里：那就和
/// 前一个字（`base`：左边和占几格）画在同一格里。
fn draw_mark(
    frame: &mut Frame<'_>,
    (font, cell): (Font, f32),
    (base, end, baseline): (Option<(f32, usize)>, f32, f32),
    c: char,
    color: Color,
    clip: Rect,
) {
    let mut buf = [0; 4];
    let advance = frame.measure(font, c.encode_utf8(&mut buf));
    let (x, cells) = match base {
        Some(base) if advance > 0.0 => base,
        _ => (end, 0),
    };
    frame.cell_char(font, (x, baseline), cell, cells, c, color, clip);
}

/// 第 `col` 格上的字占几格（光标遮住宽字符时绘制成两格宽）。
pub fn width_at(line: &Line, col: usize) -> usize {
    let mut at = 0;
    for (_, w) in cells(&line.text) {
        if w == 0 {
            continue;
        }
        if at == col {
            return w;
        }
        at += w;
        if at > col {
            break;
        }
    }
    1
}

/// 在 `x0..x1`（逻辑像素）、上沿为 `y` 处绘制样式为 `underline` 的下划线，线宽 1 逻辑像素。
///
/// 点线每 2 像素一点，虚线画 3 像素、空 2 像素，波浪线见 [`draw_curly_underline`]。
fn draw_underline(
    frame: &mut Frame<'_>,
    underline: Underline,
    (x0, x1): (f32, f32),
    y: f32,
    color: Color,
    clip: Rect,
) {
    let line = |frame: &mut Frame<'_>, from: f32, to: f32, y: f32| {
        frame.rect_clipped(Rect::new(from, y, to.min(x1) - from, 1.0), 0.0, color, clip);
    };
    // 只画落在裁剪范围内的部分：一行可能很宽，点线、虚线逐段绘制。
    let start = x0.max(clip.x);
    let end = x1.min(clip.right());
    let steps = |period: f32| {
        let first = x0 + ((start - x0) / period).floor() * period;
        (0..)
            .map(move |i| first + i as f32 * period)
            .take_while(move |&x| x < end)
    };
    match underline {
        Underline::None => {}
        Underline::Single => line(frame, x0, x1, y),
        Underline::Double => {
            line(frame, x0, x1, y);
            line(frame, x0, x1, y + 2.0);
        }
        Underline::Dotted => steps(2.0).for_each(|x| line(frame, x, x + 1.0, y)),
        Underline::Dashed => steps(5.0).for_each(|x| line(frame, x, x + 3.0, y)),
        Underline::Curly => draw_curly_underline(frame, (x0, x1), y, color, clip),
    }
}

/// 在 `x0..x1`（逻辑像素）、上沿为 `y` 处绘制波浪下划线，线宽 [`TEXT_LINE_WIDTH`]，折线在
/// `y - 0.5` 与 `y + 1.5` 之间起伏，中线与同一位置 1 像素高的直线下划线重合。
///
/// 只为落在 `clip` 左右范围内的部分生成线段，一行很宽时不按整段分配。波形的相位从 `x0` 起算，
/// 裁剪位置变化时波形不错动。
pub fn draw_curly_underline(
    frame: &mut Frame<'_>,
    (x0, x1): (f32, f32),
    y: f32,
    color: Color,
    clip: Rect,
) {
    let start = x0.max(clip.x);
    let end = x1.min(clip.right());
    let first = x0 + ((start - x0) / CURLY_STEP).floor() * CURLY_STEP;
    let wave: Vec<Stroke> = (0..)
        .map(|i| first + i as f32 * CURLY_STEP)
        .take_while(|&x| x < end)
        .map(|x| {
            let up = ((x - x0) / CURLY_STEP).round() as i64 % 2 == 0;
            let (a, b) = if up {
                (y + 1.5, y - 0.5)
            } else {
                (y - 0.5, y + 1.5)
            };
            Stroke::Line(x, a, (x + CURLY_STEP).min(x1), b)
        })
        .collect();
    frame.stroke(&wave, TEXT_LINE_WIDTH, color, clip);
}

/// 一格上的字：基本字符、所附的组合字符和样式。
pub struct Cluster {
    /// 占格子的字符。
    pub base: char,
    /// 所附的组合字符。
    pub marks: Vec<char>,
    /// 基本字符和连入它的 emoji 序列的其余字符；不是序列时只有基本字符。
    pub text: String,
    /// 这一格的样式。
    pub style: Style,
}

/// 返回第 `col` 格上的字；落在宽字符的后半格或空白处时返回 `None`。
pub fn cluster_at(line: &Line, col: usize) -> Option<Cluster> {
    let parts = segments(line);
    let part = parts.iter().find(|p| p.start <= col && col < p.end)?;
    let mut at = part.start;
    let mut found: Option<Cluster> = None;
    for (c, w) in cells(part.text) {
        match (&mut found, w) {
            (Some(cluster), 0) if !is_emoji_tail(c) => cluster.marks.push(c),
            (Some(cluster), 0) => cluster.text.push(c),
            (None, 0) => {}
            (Some(_), _) => break,
            (None, _) if at == col => {
                found = Some(Cluster {
                    base: c,
                    marks: Vec::new(),
                    text: c.to_string(),
                    style: part.style,
                });
            }
            (None, _) => at += w,
        }
    }
    found.filter(|cluster| cluster.base != ' ')
}

/// 在格子 `at` 里按样式绘制 `cluster`，颜色统一用 `color`（块光标里的字）。
fn draw_cluster(
    ctx: &RenderCtx<'_>,
    frame: &mut Frame<'_>,
    cluster: &Cluster,
    at: Rect,
    color: Color,
    clip: Rect,
) {
    let attrs = cluster.style.attrs;
    if attrs.has(Attrs::HIDDEN) || draw_block_element(frame, cluster.base, at, color, clip) {
        return;
    }
    let (cell, size) = (ctx.cell, ctx.font_size);
    let mut font = Font::new(TERMINAL_FONT, size);
    font.italic = attrs.has(Attrs::ITALIC);
    let cells = ((at.w / cell).round() as usize).max(1);
    let baseline = baseline_in(at, ctx.ascent, ctx.descent);
    if let Some(unit) = sequence_prefix(&cluster.text)
        && frame.cell_sequence(size, (at.x, baseline), cell, cells, unit, color, clip)
    {
        return;
    }
    let text: String = std::iter::once(cluster.base)
        .chain(cluster.marks.iter().copied())
        .collect();
    if draw_shaped(
        frame,
        (font, cell),
        (at.x, baseline),
        &text,
        true,
        color,
        clip,
    )
    .is_some()
    {
        return;
    }
    frame.cell_char(
        font,
        (at.x, baseline),
        cell,
        cells,
        cluster.base,
        color,
        clip,
    );
    if attrs.has(Attrs::BOLD) {
        let x = at.x + 1.0 / frame.scale().max(1.0);
        frame.cell_char(font, (x, baseline), cell, cells, cluster.base, color, clip);
    }
    for &mark in &cluster.marks {
        draw_mark(
            frame,
            (font, cell),
            (Some((at.x, cells)), at.right(), baseline),
            mark,
            color,
            clip,
        );
    }
}

/// 光标的状态：形状与闪烁。
#[derive(Debug, Clone, Copy)]
pub struct CursorLook {
    /// 光标形状。
    pub shape: CursorShape,
    /// 光标是否闪烁（由配置或程序决定）。
    pub blink: bool,
    /// 闪烁时当前是否可见。
    pub visible: bool,
}

/// 光标：焦点在终端时按 [`CursorLook`] 的形状绘制实心的（方块里的字反色重绘），
/// 不在时绘制空心方块；各形状只占字体的上升部和下降部，不含行距。
///
/// `col` 与 `line` 是光标处的列与所在行，绘制方块光标时用来取被覆盖的字。
/// 整屏反色时光标用默认字色，光标色和反色后的底色可能相近。
#[allow(clippy::too_many_arguments)]
pub fn draw_cursor(
    ctx: &RenderCtx<'_>,
    frame: &mut Frame<'_>,
    colors: &Colors<'_>,
    look: CursorLook,
    col: usize,
    line: Option<&Line>,
    at: Rect,
    focused: bool,
    clip: Rect,
) {
    let (caret, ink) = if colors.reverse {
        (colors.default_fg(), colors.default_bg())
    } else {
        (ctx.palette.caret, ctx.palette.editor_bg)
    };
    let (ascent, descent) = (ctx.ascent, ctx.descent);
    let baseline = baseline_in(at, ascent, descent);
    let top = (baseline - ascent).round().clamp(at.y, at.bottom());
    let bottom = (baseline + descent).round().clamp(top, at.bottom());
    let body = Rect::new(at.x, top, at.w, bottom - top);
    if body.h == 0.0 {
        return;
    }
    if !focused {
        let mut edge = |r: Rect| frame.rect_clipped(r, 0.0, caret, clip);
        let thickness = body.h.min(1.0);
        edge(Rect::new(body.x, body.y, body.w, thickness));
        edge(Rect::new(body.x, bottom - thickness, body.w, thickness));
        edge(Rect::new(body.x, body.y, 1.0, body.h));
        edge(Rect::new(body.right() - 1.0, body.y, 1.0, body.h));
        return;
    }
    if !look.visible && look.blink {
        return;
    }
    match look.shape {
        CursorShape::Bar => {
            frame.rect_clipped(Rect::new(body.x, body.y, 2.0, body.h), 0.0, caret, clip);
        }
        CursorShape::Underline => {
            let thickness = body.h.min(2.0);
            frame.rect_clipped(
                Rect::new(body.x, bottom - thickness, body.w, thickness),
                0.0,
                caret,
                clip,
            );
        }
        CursorShape::Block => {
            frame.rect_clipped(body, 0.0, caret, clip);
            // 方块内的字用底色重绘，样式和组合字符与网格相同，被光标覆盖后仍然可见。
            if let Some(cluster) = line.and_then(|line| cluster_at(line, col)) {
                let ink_clip = clip.intersect(Rect::new(clip.x, body.y, clip.w, body.h));
                draw_cluster(ctx, frame, &cluster, at, ink, ink_clip);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winc_pty::Style;

    fn paint(bg: Option<Color>) -> Paint {
        Paint {
            fg: Color::hex(0xffffff),
            shape: Color::hex(0xffffff),
            bg,
        }
    }

    #[test]
    fn pua_icons_borrow_only_compatible_trailing_space() {
        let icon = '\u{f179}'; // Nerd Font Apple icon
        let style = Style::default();
        let seg = |start, end, text, style| Segment {
            start,
            end,
            text,
            style,
        };

        // 1. Same segment with trailing space -> borrows 1 cell.
        let parts = [seg(0, 2, "\u{f179} ", style)];
        let styles = [paint(None)];
        assert_eq!(
            spare_cell(icon, 1, 0, 0, " ", &parts, &styles, &[], 10.0, 100.0),
            1
        );

        // 2. Non-space next char -> does not borrow.
        let parts_tight = [seg(0, 2, "\u{f179}a", style)];
        assert_eq!(
            spare_cell(icon, 1, 0, 0, "a", &parts_tight, &styles, &[], 10.0, 100.0),
            0
        );

        // 3. Next segment starts with space & same bg -> borrows; different bg -> does not.
        let parts_split = [seg(0, 1, "\u{f179}", style), seg(1, 2, " ", style)];
        assert_eq!(
            spare_cell(
                icon,
                1,
                0,
                0,
                "",
                &parts_split,
                &[paint(None), paint(None)],
                &[],
                10.0,
                100.0,
            ),
            1
        );
        assert_eq!(
            spare_cell(
                icon,
                1,
                0,
                0,
                "",
                &parts_split,
                &[paint(None), paint(Some(Color::hex(0x222222)))],
                &[],
                10.0,
                100.0,
            ),
            0
        );

        // 4. Selection mark boundary between col 0 and col 1 -> does not borrow.
        let mark = [(1, 2, Color::hex(0x336699))];
        assert_eq!(
            spare_cell(icon, 1, 0, 0, " ", &parts, &styles, &mark, 10.0, 100.0),
            0
        );

        // 5. Powerline shape and last column of row -> do not borrow.
        assert_eq!(
            spare_cell('\u{e0b0}', 1, 0, 0, " ", &parts, &styles, &[], 10.0, 100.0),
            0
        );
        assert_eq!(
            spare_cell(icon, 1, 0, 0, " ", &parts, &styles, &[], 10.0, 10.0),
            0
        );
    }
}
