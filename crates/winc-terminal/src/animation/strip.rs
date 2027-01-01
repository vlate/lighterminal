//! 标签栏沿排列方向的滚动与拖动排序用的状态，以及横向标签的新建、关闭和换位动画。
//!
//! 动画参数与编辑区的标签栏相同。本模块只保存宿主无关的状态与计算；宿主根据窗口、配置和
//! 标签模型驱动 [`Strip`] 的各类通知方法。

use super::{Clock, Presence};
use crate::layout::{LIST_GAP, TAB_GAP, fit_named_tabs};

/// 拖动起始距离（逻辑像素），与编辑区标签的拖动阈值相同。
pub const THRESHOLD: f32 = 4.0;
/// 鼠标离开标签栏那一行超过该距离才算拖出了标签栏（逻辑像素），与编辑区标签相同。
pub const OUTSIDE: f32 = 8.0;

/// 刚关闭的标签：内容在原位淡出，之后宽度收起。
#[derive(Debug, Clone)]
pub struct Ghost {
    /// 画在第几个标签前面（关掉前它的位置）。
    pub at: usize,
    /// 标签上的文字。
    pub label: String,
    /// 收起前沿排列方向的长度（逻辑像素）。
    pub size: f32,
    /// 关掉时是否是正在看的标签。
    pub active: bool,
    /// 内容淡出的时钟。
    pub fade: Clock,
    /// 宽度收起的时钟，在 `fade` 结束时开始。
    pub clock: Clock,
}

/// 按住的标签。
#[derive(Debug, Clone, Copy)]
pub struct Drag {
    /// 标签编号。
    pub id: u16,
    /// 按下点到标签起点的距离（沿排列方向，逻辑像素）。
    pub grab: f32,
    /// 按下时沿排列方向的位置（窗口坐标，逻辑像素）。
    pub pressed: f32,
    /// 是否已经开始拖动（沿排列方向移动超过 [`THRESHOLD`]）。
    pub moving: bool,
}

/// 标签栏的动画和拖动。
#[derive(Debug, Default)]
pub struct Strip {
    /// 上一帧各标签沿排列方向的长度，横向为宽度，竖向为高度（逻辑像素）。
    pub sizes: Vec<f32>,
    /// 横向排列时各标签的名字需要的宽度（含内边距，逻辑像素）：每帧重新量，缓冲区复用。
    pub wanted: Vec<f32>,
    /// 上一帧第一个标签沿排列方向的起点（窗口坐标，逻辑像素）。
    pub start: f32,
    /// 是否沿竖向排列，用于将鼠标坐标换算为排列方向上的位置。
    pub vertical: bool,
    /// 标签栏沿排列方向的滚动量（逻辑像素）。
    pub scroll: f32,
    /// 上一帧的最大滚动量（逻辑像素）；放得下时为 0。
    pub max_scroll: f32,
    /// 上一帧正在看的标签、标签数和可视长度：变化时显示当前标签。
    pub revealed: Option<(u16, usize, f32)>,
    /// 上一帧见过的标签，和这一帧比认出新建的。
    pub known: Option<Vec<u16>>,
    /// 正在长出来的标签：（标签编号，进度时钟）。
    pub opening: Vec<(u16, Clock)>,
    /// 刚关掉、还在原位收窄淡出的标签。
    pub closing: Vec<Ghost>,
    /// 离开原位的标签：（标签号，起点相对新位置的偏移，时钟）。
    pub slides: Vec<(u16, f32, Clock)>,
    /// 按住的标签；没按住时为 `None`。
    pub drag: Option<Drag>,
    /// 上一帧是否有停止按钮；尚未绘制时为 `None`。
    pub stop_shown: Option<bool>,
    /// 停止按钮正在出现或消失的时钟。
    pub stop_motion: Option<Clock>,
    /// 右侧标签列表的展开、收起；与其他侧栏元素共用显示比例和淡入、淡出曲线。
    pub position: Presence,
    /// 测试里没有窗口、没有时钟：设置后动画都停在这一时刻。
    pub frozen: Option<std::time::Duration>,
}

impl Strip {
    /// 设置排列方向；方向变化时结束旧方向上的动画和拖动。
    pub fn orient(&mut self, vertical: bool) {
        if self.vertical == vertical {
            return;
        }
        self.vertical = vertical;
        self.sizes.clear();
        self.scroll = 0.0;
        self.max_scroll = 0.0;
        self.revealed = None;
        self.known = None;
        self.opening.clear();
        self.closing.clear();
        self.slides.clear();
        self.drag = None;
    }

    /// 窗口坐标沿标签排列方向的位置（逻辑像素）。
    pub fn along(&self, (x, y): (f32, f32)) -> f32 {
        if self.vertical { y } else { x }
    }

    /// 按滚轮位移 `delta`（逻辑像素）沿排列方向滚动标签栏。
    pub fn wheel(&mut self, delta: f32) {
        self.scroll = (self.scroll - delta).clamp(0.0, self.max_scroll);
    }

    /// 第 `index` 个标签起点相对第一个标签起点的距离（逻辑像素）。
    pub fn slot(&self, index: usize) -> f32 {
        self.sizes[..index].iter().map(|w| w + self.gap()).sum()
    }

    /// 当前排列方向上标签之间的间距（逻辑像素）。
    pub fn gap(&self) -> f32 {
        if self.vertical { LIST_GAP } else { TAB_GAP }
    }

    /// 标签 `id` 长出来的程度（0 到 1）。
    pub fn grow(&self, id: u16) -> f32 {
        self.opening
            .iter()
            .find(|(o, _)| *o == id)
            .map_or(1.0, |(_, c)| c.progress())
    }

    /// 标签 `id` 当前相对它的位置的偏移。
    pub fn slide(&self, id: u16) -> f32 {
        self.slides
            .iter()
            .find(|s| s.0 == id)
            .map_or(0.0, |s| s.2.between(s.1, 0.0))
    }

    /// 停止按钮的显示比例（0 到 1）：`running` 表示配置是否在运行，决定动画结束时按钮是否保留。
    pub fn stop_share(&self, running: bool) -> f32 {
        match (&self.stop_motion, running) {
            (Some(clock), true) => clock.progress(),
            (Some(clock), false) => clock.fade_out(),
            (None, true) => 1.0,
            (None, false) => 0.0,
        }
    }

    /// 是否有出现、消失或滑动的动画还没结束。
    pub fn animating(&self) -> bool {
        !self.opening.is_empty()
            || !self.closing.is_empty()
            || !self.slides.is_empty()
            || self.stop_motion.is_some()
            || self.position.moving()
    }

    /// 横向标签栏的排版与滚动：按 `wanted` 计算 `sizes`，在当前标签变化时把它滚进视野，
    /// 返回第一个标签的起点（窗口坐标，逻辑像素）。
    ///
    /// `current` 为正在看的标签编号、标签数和可视长度；`left` 为标签栏的左沿。
    pub fn layout_horizontal(
        &mut self,
        room: f32,
        left: f32,
        active: usize,
        current: Option<(u16, usize, f32)>,
    ) -> f32 {
        fit_named_tabs(&self.wanted, room, &mut self.sizes);
        let widths = &self.sizes;
        let span = |n: usize| {
            let n = n.min(widths.len());
            widths[..n].iter().sum::<f32>() + TAB_GAP * n.saturating_sub(1) as f32
        };
        let max_scroll = (span(widths.len()) - room).max(0.0);
        let mut scroll = self.scroll;
        if self.revealed != current {
            self.revealed = current;
            let start = (span(active + 1) - widths.get(active).copied().unwrap_or(0.0)).max(0.0);
            scroll = scroll.min(start).max(span(active + 1) - room);
        }
        self.scroll = scroll.clamp(0.0, max_scroll);
        self.max_scroll = max_scroll;
        self.start = left - self.scroll;
        self.start
    }

    /// 竖向列表的滚动排版：`sizes` 为各条目的高度，返回每个条目相对内容起点的纵坐标
    /// （含末尾哨兵）。当前条目变化时把它滚进视野；`focused_row` 是拆分组里正在用的那一行。
    ///
    /// `current` 为正在看的标签编号、条目数和可视高度；调用方据此设置 `start`。
    pub fn layout_vertical(
        &mut self,
        sizes: &[f32],
        view_h: f32,
        active: usize,
        focused_row: usize,
        row_h: f32,
        current: Option<(u16, usize, f32)>,
    ) -> Vec<f32> {
        let offsets: Vec<f32> = std::iter::once(0.0)
            .chain(sizes.iter().scan(0.0, |y, h| {
                *y += *h + LIST_GAP;
                Some(*y)
            }))
            .collect();
        let total = (offsets[sizes.len()] - LIST_GAP).max(0.0);
        self.max_scroll = (total - view_h).max(0.0);
        let mut scroll = self.scroll;
        if self.revealed != current {
            self.revealed = current;
            let top = offsets.get(active).copied().unwrap_or(0.0) + focused_row as f32 * row_h;
            scroll = scroll.min(top).max(top + row_h - view_h);
        }
        self.scroll = scroll.clamp(0.0, self.max_scroll);
        self.sizes.clear();
        self.sizes.extend_from_slice(sizes);
        offsets
    }

    /// 去掉结束了的动画。
    pub fn settle(&mut self) {
        self.opening.retain(|(_, c)| !c.done());
        self.closing.retain(|g| !g.clock.done());
        self.slides.retain(|s| !s.2.done());
        self.stop_motion = self.stop_motion.take().filter(|clock| !clock.done());
    }
}
