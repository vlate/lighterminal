//! 界面过渡动画共用的时钟与显示状态，与宿主应用的具体界面无关。
//!
//! [`Clock`] 按三次缓出曲线计算进度；[`Presence`] 记录一个界面元素在出现、消失途中的显示比例
//! 与不透明度；[`strip`] 承载标签栏的滚动、拖动和动画状态。
//! 终端标签栏的滑动、新建、关闭动画与独立终端应用的界面共用本模块。

use std::time::{Duration, Instant};

pub mod strip;

/// 标签滑动的动画时长（取自调参）：用于为拖动中的标签让位，以及松开后标签移到目标位置。
pub const TAB_SLIDE: Duration = Duration::from_millis(150);
/// 元素消失时内容淡出的时长。
///
/// 取自调参：内容先在原宽度内淡出，之后宽度收起，收起途中不显示被部分裁去的文字或图标。
pub const EXIT_FADE: Duration = Duration::from_millis(70);
/// 模块里的界面元素出现、消失的时长：与侧栏开关相近，略长于标签滑动，挪开的距离大于标签。
pub const MODULE_FADE: Duration = Duration::from_millis(180);
/// 元素出现时内容开始淡入的显示比例（0 到 1）。
///
/// 取自调参：宽度按缓出曲线展开，达到该比例时约经过三分之一的时长，此后被裁去的内容很少。
const REVEAL_FROM: f32 = 0.7;

/// 返回 `t` 在 `start` 到 `end` 区间内的平滑过渡值，0 到 1。
///
/// `t` 不大于 `start` 时为 0，不小于 `end` 时为 1，区间两端的变化率为 0。
pub fn stage(t: f32, start: f32, end: f32) -> f32 {
    let x = ((t - start) / (end - start)).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// 把未加缓动的进度 `t`（0 到 1）换算为三次缓出（先快后慢）的进度。
pub fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

/// 返回显示比例为 `share` 的元素中内容的不透明度，0 到 1。
///
/// 比例小于 [`REVEAL_FROM`] 时内容不显示，此后平滑淡入，展开途中内容不与相邻元素重叠。
pub fn reveal(share: f32) -> f32 {
    stage(share, REVEAL_FROM, 1.0)
}

/// 一段动画的时钟：从开始起经过 `duration` 结束，进度按三次缓出（先快后慢）计算。
#[derive(Debug, Clone, Copy)]
pub struct Clock {
    start: Instant,
    duration: Duration,
    /// 固定的已用时间，使测试和截图中的进度不随实际时间变化。
    frozen: Option<Duration>,
}

impl Clock {
    /// 创建从当前时刻开始、时长为 `duration` 的时钟。
    pub fn new(duration: Duration) -> Clock {
        Clock {
            start: Instant::now(),
            duration,
            frozen: None,
        }
    }

    /// 创建已用时间固定为 `at` 的时钟，测试中的进度不随实际时间变化。
    pub fn frozen(at: Duration, duration: Duration) -> Clock {
        Clock {
            start: Instant::now(),
            duration,
            frozen: Some(at),
        }
    }

    /// 返回已用时间固定为 `at` 的时钟（参数顺序为时长、已用时间）。
    pub fn stopped(duration: Duration, at: Duration) -> Clock {
        Clock::frozen(at, duration)
    }

    fn elapsed(&self) -> Duration {
        if let Some(at) = self.frozen {
            return at;
        }
        self.start.elapsed()
    }

    /// 返回应用缓出曲线之后的进度：0 表示刚开始，1 表示已结束。
    pub fn progress(&self) -> f32 {
        ease_out(self.linear())
    }

    /// 返回未加缓动的进度（经过的时间占时长的比例）：0 表示刚开始，1 表示已结束。
    ///
    /// 需要其他曲线时（例如消失时先慢后快）由调用方在此基础上计算。
    pub fn linear(&self) -> f32 {
        (self.elapsed().as_secs_f32() / self.duration.as_secs_f32()).min(1.0)
    }

    /// 返回从 `from` 过渡到 `to` 的动画在当前进度下的值。
    pub fn between(&self, from: f32, to: f32) -> f32 {
        from + (to - from) * self.progress()
    }

    /// 返回滚动位置（显示行）从 `from` 过渡到 `to` 在当前进度下的值。
    pub fn between_rows(&self, from: f64, to: f64) -> f64 {
        from + (to - from) * f64::from(self.progress())
    }

    /// 返回淡出途中的不透明度：按未加缓动的进度从 1 平滑降到 0。
    pub fn fade_out(&self) -> f32 {
        1.0 - stage(self.linear(), 0.0, 1.0)
    }

    /// 返回先淡入、停留、再淡出途中的不透明度，淡入和淡出各用 `edge`。
    pub fn pulse(&self, edge: Duration) -> f32 {
        let edge = (edge.as_secs_f32() / self.duration.as_secs_f32()).min(0.5);
        let t = self.linear();
        stage(t, 0.0, edge) * (1.0 - stage(t, 1.0 - edge, 1.0))
    }

    /// 创建与 `self` 同时开始、时长为 `duration` 的时钟。
    pub fn lasting(self, duration: Duration) -> Clock {
        Clock { duration, ..self }
    }

    /// 创建在 `self` 结束时开始、时长为 `duration` 的时钟；开始之前进度为 0。
    pub fn then(self, duration: Duration) -> Clock {
        Clock {
            start: self.start + self.duration,
            duration,
            frozen: self.frozen.map(|at| at.saturating_sub(self.duration)),
        }
    }

    /// 返回往回走的时钟：时长不变，从此刻继续当前的位置反向过渡，新时钟的进度等于 1 减去
    /// 当前的进度，动画不会跳变。
    pub fn reversed(&self) -> Clock {
        let back = 1.0 - self.progress();
        // 缓出曲线的反函数：进度为 `back` 时经过的时间比例。
        let linear = 1.0 - (1.0 - back).cbrt();
        let elapsed = self.duration.mul_f32(linear);
        Clock {
            start: Instant::now()
                .checked_sub(elapsed)
                .unwrap_or_else(Instant::now),
            duration: self.duration,
            frozen: self.frozen.map(|_| elapsed),
        }
    }

    /// 返回时长。
    pub fn duration(&self) -> Duration {
        self.duration
    }

    /// 是否已经过 `duration`，即动画已结束。
    pub fn done(&self) -> bool {
        self.elapsed() >= self.duration
    }
}

/// 界面元素的显示状态及其出现、消失动画。
///
/// 出现时宽度先展开，内容随后淡入（[`reveal`]）；消失时内容先在原宽度内淡出（[`EXIT_FADE`]），
/// 宽度随后收起。
#[derive(Debug, Default)]
pub struct Presence {
    /// 上一帧是否显示。
    shown: bool,
    /// 动画开始时的显示比例与宽度的时钟；不在动画中时为 `None`。
    ///
    /// 中途反向时从当时的比例继续。
    motion: Option<(f32, Clock)>,
    /// 消失时内容淡出的时钟；出现途中与不在动画中时为 `None`。
    fade: Option<Clock>,
}

impl Presence {
    /// 返回宽度的显示比例：0 表示不显示，1 表示完全显示。
    ///
    /// 不在动画中时取 `present`，即本帧是否应显示；启动后第一帧、测试中尚未与上一帧比较时
    /// 同样得到正确的比例。
    pub fn share(&self, present: bool) -> f32 {
        match self.motion {
            Some((from, clock)) => clock.between(from, if self.shown { 1.0 } else { 0.0 }),
            None => f32::from(u8::from(present)),
        }
    }

    /// 返回内容的不透明度，0 到 1；`present` 的含义同 [`Presence::share`]。
    pub fn opacity(&self, present: bool) -> f32 {
        reveal(self.share(present)) * self.fade.map_or(1.0, |c| c.fade_out())
    }

    /// 本帧的显示状态 `present` 是否与上一帧不同。
    pub fn changed(&self, present: bool) -> bool {
        self.shown != present
    }

    /// 上一帧是否显示。
    pub fn shown(&self) -> bool {
        self.shown
    }

    /// 是否正在出现或消失。
    pub fn moving(&self) -> bool {
        self.motion.is_some()
    }

    /// 与上一帧比较显示状态，变化时从当前的显示比例开始向另一端过渡。
    ///
    /// `clock` 为 `None`（没有窗口、动态效果关闭、启动后第一帧）时直接到终态。
    pub fn track(&mut self, present: bool, clock: Option<Clock>) {
        if self.motion.is_some_and(|(_, c)| c.done()) {
            self.motion = None;
            self.fade = None;
        }
        if self.shown == present {
            return;
        }
        let from = self.share(self.shown);
        self.shown = present;
        self.fade = clock.filter(|_| !present).map(|c| c.lasting(EXIT_FADE));
        self.motion = clock.map(|c| match self.fade {
            Some(fade) => (from, fade.then(c.duration())),
            None => (from, c),
        });
    }
}
