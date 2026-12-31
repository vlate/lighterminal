//! 终端输出的位置识别：解析规则在共享层 [`winc_terminal::locate`]，本模块只做宿主路径换算。
//!
//! 认这几种写法：`路径:行:列`、`路径:行`（`rustc` 的 `--> src/x.rs:3:5`，`gcc`、`grep` 的
//! `文件:行:列`）、`路径(行,列)`（`tsc`、`msbuild`）、`File "路径", line 行`（Python 调用栈）。
//! Windows 的盘符路径（`D:\work\a.rs:3`）连同盘符一起认。带行号的路径里至少要有一个 `/`、`\`
//! 或 `.`，避免把时间（`12:30:45`）、`localhost:8080` 当成文件；文件是否存在由调用方按命令运行
//! 时的目录查，链接还认不带行号的路径，其中的词不必带分隔符（目录、没有扩展名的文件）。

use std::path::{Path, PathBuf};

use super::helper::{bytes_path, reported_path};

pub(crate) use winc_terminal::locate::{Location, locations, position, url_across};

/// 命令块的工作目录由 shell 报告，没有报告时沿用终端所在目录。
pub(super) fn block_cwd(root: Option<&Path>, cwd: &[u8]) -> Option<PathBuf> {
    if cwd.is_empty() {
        root.map(PathBuf::from)
    } else {
        reported_path(root, bytes_path(cwd))
    }
}

/// 报错中的绝对路径属于终端所在主机，相对路径按命令的工作目录解析。
pub(in crate::app) fn resolve_location(
    location: &Location,
    root: Option<&Path>,
    cwd: Option<&Path>,
) -> Option<PathBuf> {
    winc_terminal::locate::resolve_location(location, root, cwd, reported_path, winc_backend::join)
}
