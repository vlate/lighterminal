//! 终端共享逻辑与宿主应用之间的接口。
//!
//! 共享层不直接操作窗口、剪贴板和提示：需要的操作都通过 [`TerminalHost`] 请求，由宿主实现。
//! 原 Winc 应用在 `winc-app` 中实现 [`TerminalHost`]，独立应用 `lighterminal` 用自己的最小宿主
//! 实现；后续迁入的输入、剪贴板和面板逻辑都以这个接口为边界。

/// 提示的种类，决定提示条左侧的图标和颜色。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NoticeKind {
    /// 说明情况，不需要处理。
    Info,
    /// 操作完成。
    Done,
    /// 需要用户注意或处理，但操作没有失败。
    #[default]
    Warning,
    /// 操作失败。
    Error,
}

/// 终端输入与剪贴板操作向宿主应用请求的接口。
///
/// 原 Winc 应用由 `App` 实现；独立应用只实现宿主确实需要的那部分界面操作。
pub trait TerminalHost {
    /// 请求在下一帧重绘窗口。
    fn request_redraw(&mut self);

    /// 把键盘焦点移到终端。
    fn focus_terminal(&mut self);

    /// 在界面一角显示一条提示，种类见 [`NoticeKind`]。
    fn notify(&mut self, kind: NoticeKind, message: String);

    /// 在状态栏显示一条短暂的提示，用于操作结果。
    fn flash(&mut self, message: String);

    /// 返回剪贴板中的文字；没有时返回 `None`。
    fn clipboard_text(&mut self) -> Option<String>;

    /// 把文字写入剪贴板；`whole_line` 为真表示复制的是整行。
    fn set_clipboard(&mut self, text: String, whole_line: bool);
}
