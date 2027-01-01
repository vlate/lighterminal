//! 标签栏与输入框共用的界面绘制原语。
//!
//! 编辑区标签、终端标签、竖向终端列表和各类输入框共用本模块；函数只接受配色、几何与
//! [`UiCtx`]，不依赖宿主应用的状态。

use cpui_render::{Color, Frame, Rect};
use winc_theme::{RADIUS_ROW, RADIUS_TAB, TAB_HEIGHT};

use super::text::{UiCtx, ellipsize, truncate_end};

/// 标签右端留给关闭按钮和内边距的宽度（逻辑像素）。
pub const TAB_TAIL: f32 = 6.0 + 16.0 + 6.0;
/// 标签栏上一个标签的高度（逻辑像素），与编辑区标签相同。
pub const TAB_H: f32 = winc_theme::TAB_HEIGHT;
/// 标签左内边距（逻辑像素），与编辑区标签相同。
pub const TAB_PAD_X: f32 = 10.0;
/// 状态点的直径（逻辑像素），与编辑区标签的未保存圆点相同。
pub const TAB_DOT: f32 = 6.0;
/// 终端标签文字离左沿的距离（逻辑像素）：左内边距、状态点、间隔 6。状态点的位置总是留着，
/// 状态变化时标签宽度不变。
pub const TAB_TEXT_X: f32 = TAB_PAD_X + TAB_DOT + 6.0;

/// 名字宽 `text`、文字左起 `text_x`（逻辑像素）的标签需要的宽度：名字向上取整，使标签宽度
/// 和名字可用的宽度都是整数逻辑像素，小数缩放下名字也不会因为舍入少一点点而被省略。
pub fn tab_width(text: f32, text_x: f32) -> f32 {
    text.ceil() + text_x + TAB_TAIL
}

/// 返回 `fg` 叠在不透明的 `bg` 上得到的颜色，结果不透明。
///
/// 用于绘制与下层完全相同的底色，以遮盖其上的文本。
pub fn over(bg: Color, fg: Color) -> Color {
    let mix = |b: f32, f: f32| b + (f - b) * fg.a;
    Color {
        r: mix(bg.r, fg.r),
        g: mix(bg.g, fg.g),
        b: mix(bg.b, fg.b),
        a: 1.0,
    }
}

/// 标签的底（编辑区和终端面板的标签共用），都不带边：当前的是一块实底，颜色由主题定，带一点
/// 强调色；悬停只铺浅色。
///
/// 选中与悬停的区分依靠实底与浅色，而非两种相近的灰色。
pub fn draw_tab_fill(
    frame: &mut Frame<'_>,
    p: &winc_theme::Palette,
    tab: Rect,
    active: bool,
    hovered: bool,
    clip: Rect,
) {
    if active {
        frame.rect_clipped(tab, RADIUS_TAB, p.tab_fill, clip);
    } else if hovered {
        frame.rect_clipped(tab, RADIUS_TAB, p.hover, clip);
    }
}

/// 标签的关闭按钮：固定在标签右端，所有标签的关闭按钮位置一致。
pub fn tab_close(tab: Rect) -> Rect {
    let y = tab.y + (tab.h - 16.0) / 2.0;
    Rect::new(tab.right() - 6.0 - 16.0, y, 16.0, 16.0)
}

/// 绘制关闭按钮；`on` 为真（鼠标在按钮上）时垫一个圆底。
///
/// 按钮的圆形直径为 16 逻辑像素，比其他按钮小，与标签的胶囊形状协调。
pub fn draw_tab_close(
    frame: &mut Frame<'_>,
    p: &winc_theme::Palette,
    close: Rect,
    on: bool,
    clip: Rect,
) {
    if on {
        frame.rect_clipped(close, close.h / 2.0, p.hover, clip);
    }
    let color = if on { p.text_muted } else { p.text_dim };
    crate::icons::close(
        frame,
        (close.x + close.w / 2.0, close.y + close.h / 2.0),
        6.5,
        color,
        clip,
    );
}

/// 标签 `rect` 上的名字 `label`：路径截掉中间，其余截掉末尾；放不下时用省略号。
pub fn draw_tab_label(
    ctx: &UiCtx<'_>,
    frame: &mut Frame<'_>,
    rect: Rect,
    clip: Rect,
    label: &str,
    text_x: f32,
    color: Color,
) {
    let text_w = rect.w - text_x - TAB_TAIL;
    let text = Rect::new(rect.x + text_x, rect.y, text_w.max(0.0), TAB_HEIGHT);
    // 路径的两端都有用；命令和进程名从头读，开头足以辨认。
    let label = if label.contains(['/', '\\']) {
        ellipsize(frame, label, ctx.ui, text.w)
    } else {
        truncate_end(frame, label, ctx.ui, text.w)
    };
    let clip = text.intersect(clip);
    ctx.ui_text(frame, text.x, text, &label, color, clip);
}

/// 绘制输入框的外框：平时没有边框，只在底色 `base` 上铺一层略深的中性色。
///
/// 有焦点时改为编辑区底色并加一圈强调色外环，出错时外环为错误色。侧栏的搜索框、提交信息框和日志标签
/// 的筛选框共用该函数。外环宽度为整数个物理像素（缩放倍数四舍五入，至少为 1）：输入框四边先对齐到
/// 物理像素，再向外扩出外环，缩放倍数不是整数时四边的宽度才一致。
pub fn field_box(
    frame: &mut Frame<'_>,
    p: &winc_theme::Palette,
    rect: Rect,
    base: Color,
    focused: bool,
    error: bool,
) {
    let ring = if error {
        Some(p.error)
    } else if focused {
        Some(p.accent)
    } else {
        None
    };
    match ring {
        Some(color) => {
            let scale = frame.scale();
            let snap = |v: f32| (v * scale).round() / scale;
            let (x, y) = (snap(rect.x), snap(rect.y));
            let inner = Rect::new(x, y, snap(rect.right()) - x, snap(rect.bottom()) - y);
            let ring = scale.round().max(1.0) / scale;
            frame.rounded(inner.inset(-ring, -ring), RADIUS_ROW + ring, color);
            frame.rounded(inner, RADIUS_ROW, p.editor_bg);
        }
        None => frame.rounded(rect, RADIUS_ROW, over(base, p.hover)),
    }
}
