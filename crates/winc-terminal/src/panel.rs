//! 终端面板的停靠状态与分栏几何，与宿主应用的窗口和编辑器状态无关。
//!
//! 停靠面板、最大化过渡和分栏份额的计算由原 Winc 应用与独立终端应用共用。

use cpui_render::{Color, Rect};

use crate::animation::Clock;
use crate::animation::strip::Strip;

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
    /// 面板露出的比例和动画中所在的一侧；`right` 表示目标位置在右边。
    pub fn shown(&self, right: bool) -> (f32, bool) {
        let target = if self.open { 1.0 } else { 0.0 };
        let Some(motion) = self.motion else {
            return (target, right);
        };
        if !motion.moved {
            return (motion.clock.between(motion.from, target), right);
        }
        let t = motion.clock.linear() * 2.0;
        if t < 1.0 {
            (1.0 - crate::animation::ease_out(t), !right)
        } else {
            (crate::animation::ease_out(t - 1.0), right)
        }
    }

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

/// 终端分组及宿主维护的编辑器关联。
///
/// 分组持有终端标签和显示状态；`EditorId` 允许宿主关联编辑器文档，而不让共享终端 crate
/// 依赖该编辑器的数据模型。
pub struct GroupState<Tab, EditorId> {
    /// 分组中的标签。
    pub tabs: Vec<Tab>,
    /// 当前活动标签的索引。
    pub active: usize,
    /// 标签栏动画和拖动状态。
    pub strip: Strip,
    /// 分组占所属停靠栏可用空间的份额。
    pub share: f32,
    /// 分组所属的停靠面板。
    pub dock: Dock,
    /// 关联的宿主编辑器文档；没有关联时为 `None`。
    pub editor: Option<EditorId>,
    /// 包含此分组的编辑器标签当前是否可见。
    pub shown: bool,
}

impl<Tab, EditorId> Default for GroupState<Tab, EditorId> {
    fn default() -> Self {
        Self {
            tabs: Vec::new(),
            active: 0,
            strip: Strip::default(),
            share: 0.0,
            dock: Dock::default(),
            editor: None,
            shown: false,
        }
    }
}

impl<Tab, EditorId> GroupState<Tab, EditorId> {
    /// 创建默认份额的空分组。
    pub fn new() -> Self {
        Self::empty(1.0)
    }

    /// 创建指定份额的空分组。
    pub fn empty(share: f32) -> Self {
        Self {
            share,
            ..Self::default()
        }
    }
}

/// 交换两侧停靠面板状态和非编辑器分组的归属。
///
/// 编辑器关联分组保留原停靠值，因为它们位于编辑器窗格中；两侧正在播放的换位动画会清除。
pub fn swap_docks<Tab, EditorId>(
    primary: &mut DockState,
    other: &mut DockState,
    groups: &mut [GroupState<Tab, EditorId>],
) {
    std::mem::swap(primary, other);
    for group in groups.iter_mut().filter(|group| group.editor.is_none()) {
        group.dock = group.dock.opposite();
    }
    primary.motion = None;
    other.motion = None;
}

/// 终端标签拖放后的目标。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupDrop {
    /// 放进第 `group` 栏的第 `at` 个位置；`None` 表示放在末尾。
    Into {
        /// 目标栏序号。
        group: usize,
        /// 目标栏中的插入位置。
        at: Option<usize>,
    },
    /// 在指定位置新建一栏并放入标签。
    New(usize, Dock),
}

/// 计算分组拖放目标所需的卡片与布局状态。
#[derive(Debug, Clone, Copy)]
pub struct GroupDropLayout {
    /// 包含标签栏的完整卡片。
    pub card: Rect,
    /// 不含标签栏的可放置内容区域。
    pub content: Rect,
    /// 目标分组的排列索引。
    pub group: usize,
    /// 分组是否沿垂直方向排列。
    pub column: bool,
    /// 靠近边缘时拆分新栏的阈值。
    pub edge: f32,
    /// 目标分组所属的停靠面板。
    pub dock: Dock,
}

/// 根据栏内容区中的指针位置计算拖放目标。
///
/// 靠近排列方向两端时新建一栏，否则放入当前栏。若拖动源和目标是同一栏，栏中至少要有两个
/// 标签才允许拆分。
pub fn group_drop_at(
    layout: GroupDropLayout,
    position: (f32, f32),
    from: Option<usize>,
    tab_count: usize,
) -> Option<(GroupDrop, Rect)> {
    let focused = Some(layout.group) == from;
    let (from_start, length) = match layout.column {
        false => (position.0 - layout.content.x, layout.content.w),
        true => (position.1 - layout.content.y, layout.content.h),
    };
    if from_start.min(length - from_start) >= layout.edge {
        return (!focused).then_some((
            GroupDrop::Into {
                group: layout.group,
                at: None,
            },
            layout.card,
        ));
    }
    if focused && tab_count < 2 {
        return None;
    }
    let before = from_start / length.max(1.0) < 0.5;
    let half = |n: f32| (n / 2.0).round();
    let area = match (layout.column, before) {
        (false, true) => Rect::new(
            layout.card.x,
            layout.card.y,
            half(layout.card.w),
            layout.card.h,
        ),
        (false, false) => Rect::new(
            layout.card.right() - half(layout.card.w),
            layout.card.y,
            half(layout.card.w),
            layout.card.h,
        ),
        (true, true) => Rect::new(
            layout.card.x,
            layout.card.y,
            layout.card.w,
            half(layout.card.h),
        ),
        (true, false) => Rect::new(
            layout.card.x,
            layout.card.bottom() - half(layout.card.h),
            layout.card.w,
            half(layout.card.h),
        ),
    };
    let at = if before {
        layout.group
    } else {
        layout.group + 1
    };
    Some((GroupDrop::New(at, layout.dock), area))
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
    use std::time::Duration;

    #[test]
    fn dock_shown_tracks_open_and_move_animations() {
        let mut state = DockState {
            open: true,
            ..DockState::default()
        };
        assert_eq!(state.shown(true), (1.0, true));

        state.set_motion(
            0.0,
            false,
            Some(Clock::frozen(
                Duration::from_millis(50),
                Duration::from_millis(100),
            )),
        );
        assert_eq!(state.shown(false), (0.875, false));

        state.set_motion(
            1.0,
            true,
            Some(Clock::frozen(
                Duration::from_millis(25),
                Duration::from_millis(100),
            )),
        );
        assert_eq!(state.shown(true), (0.125, false));

        state.set_motion(
            1.0,
            true,
            Some(Clock::frozen(
                Duration::from_millis(75),
                Duration::from_millis(100),
            )),
        );
        assert_eq!(state.shown(true), (0.875, true));
    }

    #[test]
    fn swapping_docks_preserves_editor_groups_and_clears_motion() {
        let clock = Clock::frozen(Duration::ZERO, Duration::from_millis(100));
        let motion = PanelMotion {
            from: 0.5,
            moved: true,
            clock,
        };
        let mut primary = DockState {
            open: true,
            maximized: true,
            motion: Some(motion),
            ..DockState::default()
        };
        let mut other = DockState {
            motion: Some(motion),
            ..DockState::default()
        };
        let mut groups = [
            GroupState::<(), u8> {
                dock: Dock::Primary,
                ..GroupState::default()
            },
            GroupState::<(), u8> {
                dock: Dock::Primary,
                editor: Some(1),
                ..GroupState::default()
            },
            GroupState::<(), u8> {
                dock: Dock::Other,
                ..GroupState::default()
            },
        ];

        swap_docks(&mut primary, &mut other, &mut groups);

        assert!(!primary.open);
        assert!(other.open);
        assert!(other.maximized);
        assert!(primary.motion.is_none());
        assert!(other.motion.is_none());
        assert_eq!(groups[0].dock, Dock::Other);
        assert_eq!(groups[1].dock, Dock::Primary);
        assert_eq!(groups[2].dock, Dock::Primary);
    }

    #[test]
    fn group_drop_splits_at_edges_and_rejects_emptying_the_source() {
        let card = Rect::new(0.0, 0.0, 300.0, 100.0);
        let content = Rect::new(0.0, 20.0, 300.0, 80.0);
        let layout = GroupDropLayout {
            card,
            content,
            group: 1,
            column: false,
            edge: 75.0,
            dock: Dock::Other,
        };
        let (target, area) = group_drop_at(layout, (20.0, 50.0), None, 1).unwrap();
        assert_eq!(target, GroupDrop::New(1, Dock::Other));
        assert_eq!(area, Rect::new(0.0, 0.0, 150.0, 100.0));

        assert_eq!(group_drop_at(layout, (20.0, 50.0), Some(1), 1), None);
    }

    #[test]
    fn group_drop_places_in_the_middle_or_splits_vertically() {
        let card = Rect::new(0.0, 0.0, 200.0, 200.0);
        let content = Rect::new(0.0, 30.0, 200.0, 170.0);
        let layout = GroupDropLayout {
            card,
            content,
            group: 2,
            column: true,
            edge: 56.0,
            dock: Dock::Primary,
        };
        assert_eq!(
            group_drop_at(layout, (100.0, 100.0), None, 1),
            Some((GroupDrop::Into { group: 2, at: None }, card))
        );

        assert_eq!(
            group_drop_at(layout, (100.0, 40.0), None, 1),
            Some((
                GroupDrop::New(2, Dock::Primary),
                Rect::new(0.0, 0.0, 200.0, 100.0)
            ))
        );
    }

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
