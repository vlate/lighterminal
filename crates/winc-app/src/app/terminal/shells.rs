//! 新建终端时可选的 shell：「+」右侧的下拉菜单，列出终端所在主机上存在的 shell，默认 shell
//! 排在最前。打开的目录在远端主机上时列出那台主机的 shell（[`remote_shells`]），否则是本机的。
//!
//! 纯解析和候选规则在共享层 [`winc_terminal::shells`]；本模块只做本机环境探测与菜单交互。

#![allow(
    clippy::disallowed_methods,
    reason = "只访问本机：列出本机安装的 shell；远端的由连接上的命令列出"
)]

use super::HeaderHit;
use crate::app::input::context_menu::{MenuButton, MenuTarget, menu_below};
use crate::app::{App, UserEvent};

pub(crate) use winc_terminal::shells::{
    REMOTE_DETECT, ShellChoice, command_words, program_path, remote_candidates, remote_shells,
    remote_windows_candidates, remote_windows_shells, still_usable,
};
#[cfg(not(windows))]
use winc_terminal::shells::unix_shells;
#[cfg(windows)]
use winc_terminal::shells::{git_bash, msys2_shells, windows_shells};

/// 检测本机的 shell。
#[cfg(not(windows))]
fn detect() -> Vec<ShellChoice> {
    let list = std::fs::read_to_string("/etc/shells").unwrap_or_default();
    let login = std::env::var("SHELL").ok();
    let exists = |path: &str| std::path::Path::new(path).is_file();
    unix_shells(&list, login.as_deref(), exists)
}

/// 检测本机的 shell。
#[cfg(windows)]
fn detect() -> Vec<ShellChoice> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let dirs: Vec<_> = std::env::split_paths(&path).collect();
    let has = |name: &str| dirs.iter().any(|dir| dir.join(name).is_file());
    let dirs: Vec<String> = dirs
        .iter()
        .map(|dir| dir.to_string_lossy().into_owned())
        .collect();
    let exists = |path: &str| std::path::Path::new(path).is_file();
    let git_bash = git_bash(
        &dirs,
        |key| std::env::var(key).ok(),
        crate::system::git_for_windows_installs(),
        exists,
    );
    let msys2 = msys2_shells(|key| std::env::var(key).ok(), exists);
    let distros = crate::system::read_wsl_distributions();
    windows_shells(has, git_bash.as_deref(), msys2, &distros)
}

impl App {
    /// 第一次启动终端或打开设置时在后台检测本机的 shell，结果由事件
    /// [`UserEvent::TerminalShells`] 送回。
    pub(in crate::app) fn detect_terminal_shells(&mut self) {
        if std::mem::replace(&mut self.terminal.shells_detected, true) {
            return;
        }
        let Some(proxy) = self.link.proxy.clone() else {
            return;
        };
        std::thread::spawn(move || {
            let _ = proxy.send_event(UserEvent::TerminalShells(detect()));
        });
    }

    /// 返回配置的 `terminal.shell`，未设置时返回 `None`。
    ///
    /// 命令与检测到的某个 shell 相同时沿用其名称（如「Git Bash」）。
    pub(crate) fn configured_shell(&self) -> Option<ShellChoice> {
        let command = self.config.terminal_shell.as_deref()?;
        let command = command.trim();
        if command.is_empty() {
            return None;
        }
        let known = self
            .terminal
            .shells
            .iter()
            .find(|shell| shell.command == command);
        Some(ShellChoice {
            name: known.map_or_else(
                || winc_terminal::shells::shell_name(command),
                |shell| shell.name.clone(),
            ),
            command: command.to_owned(),
        })
    }

    /// 菜单里的 shell：设置了 `terminal.shell` 时它是默认的，排在最前面。
    ///
    /// 打开的目录在远端主机上时列出那台主机的 shell，登录 shell 排在最前；`terminal.shell` 是
    /// 本机的命令，对远端不适用。检测完成之前为空。
    pub(crate) fn terminal_shell_list(&self) -> Vec<ShellChoice> {
        if let Some(at) = self.editor.root().and_then(winc_backend::locate) {
            return crate::app::remote::shells(&at.target);
        }
        let first = self.configured_shell();
        let name = first.as_ref().map(|shell| shell.name.clone());
        let others = (self.terminal.shells.iter())
            .filter(|shell| Some(&shell.name) != name.as_ref())
            .cloned();
        first.into_iter().chain(others).collect()
    }

    /// 正在看的终端在远端主机上、而打开的目录不在那台主机时，返回这个终端的当前目录。
    fn foreign_terminal_cwd(&self) -> Option<&[u8]> {
        let cwd = &self.terminal.tab()?.cwd;
        let at = winc_backend::locate(&super::helper::bytes_path(cwd))?;
        let own = self.editor.root().and_then(winc_backend::locate);
        (own.map(|own| own.target) != Some(at.target)).then_some(cwd.as_slice())
    }

    /// 终端面板「+」菜单列出的 shell：正在看的终端在别的主机上时是那台主机的 shell，其余同
    /// [`App::terminal_shell_list`]。
    pub(crate) fn terminal_menu_shells(&self) -> Vec<ShellChoice> {
        let at = self.foreign_terminal_cwd();
        match at.and_then(|cwd| winc_backend::locate(&super::helper::bytes_path(cwd))) {
            Some(at) => crate::app::remote::shells(&at.target),
            None => self.terminal_shell_list(),
        }
    }

    /// 「+」右边的菜单是否显示：能选的 shell 不止一个，或远程模块开着（菜单里有「在 SSH 主机上
    /// 新建终端」）。
    pub(crate) fn terminal_menu_shown(&self) -> bool {
        self.terminal_menu_shells().len() > 1 || self.remote_enabled()
    }

    /// 打开「+」右边的 shell 菜单。
    pub(in crate::app) fn open_terminal_shell_menu(&mut self) {
        let menu = (self.hits.terminal.iter()).find(|(_, hit)| *hit == HeaderHit::ShellMenu);
        let Some(&(menu, _)) = menu else {
            return;
        };
        let at = menu_below(menu);
        self.open_button_menu(MenuButton::TerminalShells, MenuTarget::TerminalShells, at);
    }

    /// 用菜单里第 `index` 个 shell 新建一个终端标签。菜单列的是别的主机的 shell 时，新终端在
    /// 那台主机上，从正在看的终端的当前目录启动。
    pub(in crate::app) fn new_terminal_with_shell(&mut self, index: usize) {
        if let Some(shell) = self.terminal_menu_shells().into_iter().nth(index) {
            let cwd = self.foreign_terminal_cwd().map(<[u8]>::to_vec);
            self.new_terminal_tab_with(cwd.unwrap_or_default(), Some(shell.command));
        }
    }
}
