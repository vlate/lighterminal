//! 终端面板的停靠状态与分栏几何，与宿主应用的窗口和编辑器状态无关。
//!
//! 停靠面板、最大化过渡和分栏份额的计算由原 Winc 应用与独立终端应用共用。

use cpui_render::{Color, Rect};

use crate::animation::Clock;

/// 终端面板相对于默认位置的归属。
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Dock {
    /// 停靠在默认位置的面板。
    #[default]
    Primary,
    /// 停靠在默认位置另一侧的面板。
    Other,
}

impl Dock {
    /// 两个停靠面板，按默认面板在前的顺序排列。
    pub const ALL: [Self; 2] = [Self::Primary, Self::Other];

    /// 返回另一侧的停靠面板。
    pub fn opposite(self) -> Self {
        match self {
            Self::Primary => Self::Other,
            Self::Other => Self::Primary,
        }
    }
}

/// 面板出现、收起、换位置的动画。
///
/// 动画里面板一直是原来的大小，只是滑出、滑进窗口边上（下面的滑到状态栏后面，右边的滑出
/// 窗口），不改 shell 的尺寸。
#[derive(Clone, Copy)]
pub struct PanelMotion {
    /// 开始时露出的比例。
    pub from: f32,
    /// 换位置：前一半在原来的位置收起，后一半在新位置出来。
    pub moved: bool,
    /// 动画的时钟。
    pub clock: Clock,
}

/// 一个停靠面板的展开状态、最大化状态及其动画。
#[derive(Default)]
pub struct DockState {
    /// 面板开着。
    pub open: bool,
    /// 最大化（⌘⇧↩）：面板铺满编辑区一栏，编辑区和另一侧面板不占地方。随现场保存。
    pub maximized: bool,
    /// 出现、收起、换位置的动画。
    pub motion: Option<PanelMotion>,
    /// 最大化、还原的过渡：面板在平常的大小和整栏之间伸缩。
    pub grow: Option<Clock>,
    /// 上一帧该面板卡片的目标底色；变化时启动主题过渡。
    pub last_bg: Option<Color>,
    /// 终端独立配色与窗口主题切换时的底色过渡：`（起始色, 目标色, 时钟）`。
    pub theme_fade: Option<(Color, Color, Clock)>,
}

impl DockState {
    /// 终端面板铺满编辑区一栏的程度：0 是平常的大小，1 是铺满。最大化、还原时随时钟过渡。
    pub fn fill(&self) -> f32 {
        match self.grow {
            Some(clock) if self.maximized => clock.progress(),
            Some(clock) => 1.0 - clock.progress(),
            None if self.maximized => 1.0,
            None => 0.0,
        }
    }

    /// 返回当前帧卡片应使用的底色；正在过渡时按进度插值。
    pub fn current_bg(&self, target: Color) -> Color {
        let Some((from, to, clock)) = self.theme_fade else {
            return target;
        };
        let t = clock.progress();
        Color {
            r: from.r + (to.r - from.r) * t,
            g: from.g + (to.g - from.g) * t,
            b: from.b + (to.b - from.b) * t,
            a: from.a + (to.a - from.a) * t,
        }
    }

    /// 面板是否有出现、收起、换位置、最大化或底色过渡的动画在进行中。
    pub fn animating(&self) -> bool {
        self.motion.is_some() || self.grow.is_some() || self.theme_fade.is_some()
    }

    /// 启动出现、收起或换位置的动画：`from` 为开始时的露出比例，`clock` 为 `None` 时清除动画。
    pub fn set_motion(&mut self, from: f32, moved: bool, clock: Option<Clock>) {
        self.motion = clock.map(|clock| PanelMotion { from, moved, clock });
    }

    /// 更新卡片的目标底色并返回当前帧用于绘制的插值底色；`target` 为 `None` 表示面板不可见，
    /// 清除状态。目标底色变化时启动 `clock` 指定的平滑过渡。
    pub fn set_bg(&mut self, target: Option<Color>, clock: Option<Clock>) -> Option<Color> {
        let Some(target) = target else {
            self.last_bg = None;
            self.theme_fade = None;
            return None;
        };
        if let Some(prev) = self.last_bg.filter(|&prev| prev != target) {
            let from = self.current_bg(prev);
            self.theme_fade = clock.map(|clock| (from, target, clock));
        }
        self.last_bg = Some(target);
        Some(self.current_bg(target))
    }
}

/// 按份额 `shares` 把面板 `card` 分给各栏；`column` 为真时上下排，`divider` 为相邻栏的
/// 分隔线宽度。每一栏都是完整的一块，有自己的标签栏。
pub fn group_cards(card: Rect, shares: &[f32], column: bool, divider: f32) -> Vec<Rect> {
    let n = shares.len().max(1);
    let (start, length) = match column {
        false => (card.x, card.w),
        true => (card.y, card.h),
    };
    let room = (length - divider * (n - 1) as f32).max(0.0);
    let total: f32 = shares.iter().sum();
    let mut at = start;
    (0..n)
        .map(|i| {
            let size = if i + 1 == n {
                (start + length - at).max(0.0)
            } else if total > 0.0 {
                (room * shares[i] / total).floor()
            } else {
                (room / n as f32).floor()
            };
            let rect = match column {
                false => Rect::new(at, card.y, size, card.h),
                true => Rect::new(card.x, at, card.w, size),
            };
            at += size + divider;
            rect
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn group_cards_cover_the_card_without_overlap() {
        for column in [false, true] {
            let card = Rect::new(10.0, 20.0, 300.0, 200.0);
            for shares in [&[][..], &[1.0][..], &[1.0, 1.0][..], &[2.0, 1.0, 3.0][..]] {
                let cards = group_cards(card, shares, column, 1.0);
                let length = if column { card.h } else { card.w };
                let mut at = if column { card.y } else { card.x };
                let mut total = 0.0;
                for c in &cards {
                    let size = if column { c.h } else { c.w };
                    let start = if column { c.y } else { c.x };
                    assert_eq!(start, at);
                    total += size;
                    at = start + size + 1.0;
                }
                assert!((total + 1.0 * cards.len().saturating_sub(1) as f32 - length).abs() <= 1.0);
            }
        }
    }
}
