//! 网格绘制中依赖宿主应用状态的部分：输入法组字与内联图片；颜色换算与逐行绘制见
//! `winc_terminal::render`。

use super::*;

pub(super) use winc_terminal::render::{
    Colors, CursorLook, RenderCtx, draw_cursor, draw_line, width_at,
};

/// 返回组字文字的左边：从光标处 `x` 写到 `right` 外时整段左移。
///
/// 超过可用宽度时左端移出可见范围，保留正在输入的结尾。
pub(super) fn preedit_x(x: f32, text: &str, cell: f32, right: f32) -> f32 {
    let chars: Vec<char> = text.chars().collect();
    let cells = crate::view::editor::loose_cells(&chars, 1);
    x.min(right - cells.iter().sum::<usize>() as f32 * cell)
}

/// 输入法组字中的文字：绘制在 [`preedit_x`] 处，带强调色的下划线，遮住下面的格子；其中有
/// 输入法的光标时一并绘制，返回光标的横坐标。
pub(super) fn draw_preedit(
    app: &App,
    frame: &mut Frame<'_>,
    (x, y): (f32, f32),
    baseline: f32,
    clip: Rect,
) -> Option<f32> {
    let p = &*app.palette;
    let cell = app.metrics.terminal_cell;
    let preedit = app.preedit_at(Focus::Terminal);
    let chars: Vec<char> = preedit.chars().collect();
    let cells = crate::view::editor::loose_cells(&chars, 1);
    let width = cells.iter().sum::<usize>() as f32 * cell;
    frame.surface_clipped(
        Rect::new(x, y, width, app.fonts.terminal_line_height),
        0.0,
        p.editor_bg,
        clip,
    );
    let mut px = x;
    let font = (Font::new(TERMINAL_FONT, app.fonts.terminal), cell);
    // emoji 序列随首字符整体绘制；`joined` 之前的字符已经绘制。
    let mut joined = 0;
    for (col, &width) in cells.iter().enumerate() {
        if col >= joined {
            let at = (px, baseline);
            let drawn = crate::view::editor::draw_grid_char;
            joined = col
                + drawn(
                    frame,
                    (font.0, cell, width as f32 * cell),
                    at,
                    (&chars, col),
                    p.text,
                    clip,
                );
        }
        px += width as f32 * cell;
    }
    frame.rect_clipped(
        Rect::new(x, baseline + 3.0, width, 1.0),
        0.0,
        p.accent,
        clip,
    );
    let at = crate::view::editor::preedit_cursor_x(app, preedit, &cells, x, cell)?;
    if app.blink.visible {
        let lh = app.fonts.terminal_line_height;
        let bar = Rect::new(at.round(), y + 1.0, 2.0, lh - 2.0);
        frame.rect_clipped(bar, 1.0, p.caret, clip);
    }
    Some(at)
}

/// 绘制终端内联图片（Kitty 图形协议）。
///
/// `below_text` 为真时只画 `z < 0` 的图片（位于文字下方），为假时只画 `z >= 0` 的图片（位于文字上方）。
pub(super) fn draw_images(
    frame: &mut Frame<'_>,
    tab: &TermTab,
    grid: Rect,
    clip: Rect,
    (cell, lh): (f32, f32),
    (first, origin): (u64, f32),
    below_text: bool,
) {
    let alt = tab.modes.has(Modes::ALT_SCREEN);
    let scale = frame.scale().max(1.0);
    for (placement, img) in tab.images.iter_visible(alt, below_text) {
        let anchor = if placement.alt {
            tab.history.1 + placement.line
        } else {
            placement.line
        };
        let display_row = tab.display_of(anchor);
        if matches!(tab.row_at(display_row), Some(ViewRow::Fold(..))) {
            continue;
        }
        let x = grid.x + f32::from(placement.col) * cell + f32::from(placement.cell_x) / scale;
        let y = origin
            + (display_row as i64 - first as i64) as f32 * lh
            + f32::from(placement.cell_y) / scale;
        let box_w = f32::from(placement.cols.max(1)) * cell;
        let box_h = f32::from(placement.rows.max(1)) * lh;

        let (orig_w, orig_h) = img.original;
        let sx = placement.src_x.min(orig_w);
        let sy = placement.src_y.min(orig_h);
        let sw = if placement.src_w > 0 {
            placement.src_w.min(orig_w.saturating_sub(sx))
        } else {
            orig_w.saturating_sub(sx)
        };
        let sh = if placement.src_h > 0 {
            placement.src_h.min(orig_h.saturating_sub(sy))
        } else {
            orig_h.saturating_sub(sy)
        };
        if sw == 0 || sh == 0 {
            continue;
        }

        // 显式指定了 `c`/`r` 时在占格矩形内等比缩放；未指定时按 1:1 物理像素绘制（不放大模糊小图）。
        let (draw_w, draw_h) = if placement.fit_cells {
            let aspect = sw as f32 / sh as f32;
            if box_w / box_h > aspect {
                (box_h * aspect, box_h)
            } else {
                (box_w, box_w / aspect)
            }
        } else {
            let nat_w = sw as f32 / scale;
            let nat_h = sh as f32 / scale;
            if nat_w <= box_w && nat_h <= box_h {
                (nat_w, nat_h)
            } else {
                let s = (box_w / nat_w).min(box_h / nat_h);
                (nat_w * s, nat_h * s)
            }
        };
        let rect = Rect::new(x, y, draw_w, draw_h);
        let visible = rect.intersect(clip);
        if visible.w <= 0.0 || visible.h <= 0.0 {
            continue;
        }

        let px = &img.pixels;
        let full_source = sx == 0 && sy == 0 && sw == orig_w && sh == orig_h;
        if full_source {
            let phys_w = (rect.w * scale).round().max(1.0) as u32;
            let phys_h = (rect.h * scale).round().max(1.0) as u32;
            img.blit_scaled(phys_w, phys_h, |src| {
                if phys_w == src.width && phys_h == src.height {
                    frame.pixels((rect.x, rect.y), src.width, src.height, &src.rgba, clip);
                } else {
                    frame.pixels_scaled(rect, src.width, src.height, &src.rgba, clip);
                }
            });
        } else {
            let map = |v: u32, orig: u32, cur: u32| -> u32 {
                if orig == 0 {
                    0
                } else {
                    ((u64::from(v) * u64::from(cur)) / u64::from(orig)) as u32
                }
            };
            let cx = map(sx, orig_w, px.width).min(px.width.saturating_sub(1));
            let cy = map(sy, orig_h, px.height).min(px.height.saturating_sub(1));
            let cw = map(sw, orig_w, px.width)
                .max(1)
                .min(px.width.saturating_sub(cx));
            let ch = map(sh, orig_h, px.height)
                .max(1)
                .min(px.height.saturating_sub(cy));
            let stride = px.width as usize * 4;
            let mut crop = Vec::with_capacity(cw as usize * ch as usize * 4);
            for row_i in cy..cy + ch {
                let start = row_i as usize * stride + cx as usize * 4;
                crop.extend_from_slice(&px.rgba[start..start + cw as usize * 4]);
            }
            frame.pixels_scaled(rect, cw, ch, &crop, clip);
        }
    }
}
