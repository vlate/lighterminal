//! 原 Winc 应用作为终端宿主：把共享层的 [`TerminalHost`] 接口接到 `App` 的对应方法上。
//!
//! 独立应用 `lighterminal` 有自己的最小宿主实现；共享层只通过这个接口请求重绘、焦点、提示
//! 和剪贴板操作。

use winc_terminal::host::{NoticeKind, TerminalHost};

use super::*;

impl TerminalHost for App {
    fn request_redraw(&mut self) {
        App::request_redraw(self);
    }

    fn focus_terminal(&mut self) {
        App::set_focus(self, Focus::Terminal);
    }

    fn notify(&mut self, kind: NoticeKind, message: String) {
        App::notify(self, kind, message);
    }

    fn flash(&mut self, message: String) {
        App::flash(self, message);
    }

    fn clipboard_text(&mut self) -> Option<String> {
        App::clipboard_text(self)
    }

    fn set_clipboard(&mut self, text: String, whole_line: bool) {
        App::set_clipboard(self, text, whole_line);
    }
}
