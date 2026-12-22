//! `lighterminal` 独立 Terminal 应用入口。

// 不加时 Windows 每次启动 lighterminal 都会另开一个控制台窗口。
#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() {
    winc_app::run_terminal();
}
