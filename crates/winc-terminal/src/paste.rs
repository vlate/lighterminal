//! 粘贴时路径的引号处理：让拖进终端或粘贴到终端的文件路径在 shell 中保持为一个词。
//!
//! Windows 本机按 Windows 命令行的规则加双引号，其余按 POSIX shell 的规则加单引号。终端、
//! 文件上传（远端存放目录中的文件名）和独立应用共用这套规则。

use std::path::Path;

/// 字符 `c` 在 shell 中是否不需要引号。
pub fn shell_safe(c: char) -> bool {
    c.is_alphanumeric()
        || matches!(
            c,
            '/' | '.' | '_' | '-' | '+' | ',' | ':' | '@' | '%' | '=' | '~'
        )
}

/// 给 Windows 命令行用的路径：只有字母、数字和 `\ / : . _ -` 时原样，否则用双引号包起来。
///
/// Windows 的文件名中不能有 `"`，引号内不需要转义。
pub fn windows_quote(path: &str) -> String {
    let safe = |c: char| c.is_alphanumeric() || matches!(c, '\\' | '/' | ':' | '.' | '_' | '-');
    if !path.is_empty() && path.chars().all(safe) {
        path.to_owned()
    } else {
        format!("\"{path}\"")
    }
}

/// 给 shell 用的路径：只有安全的字符（[`shell_safe`]）时原样，否则用单引号包起来（里面的
/// 单引号写成 `'\''`）。
pub fn shell_quote(path: &Path) -> String {
    let text = path.to_string_lossy();
    if !text.is_empty() && text.chars().all(shell_safe) {
        return text.into_owned();
    }
    let mut out = String::with_capacity(text.len() + 2);
    out.push('\'');
    for c in text.chars() {
        if c == '\'' {
            out.push_str(r"'\''");
        } else {
            out.push(c);
        }
    }
    out.push('\'');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_are_quoted_only_when_needed() {
        assert_eq!(shell_quote(Path::new("/a/b-c_d.rs")), "/a/b-c_d.rs");
        assert_eq!(shell_quote(Path::new("/a b/c")), "'/a b/c'");
        assert_eq!(shell_quote(Path::new("it's")), r"'it'\''s'");
        assert_eq!(shell_quote(Path::new("$HOME;rm")), "'$HOME;rm'");
        // Windows 的路径：反斜杠和盘符不需要引号，空格、括号、`&` 需要，用双引号。
        assert_eq!(windows_quote(r"C:\a\b-c_d.png"), r"C:\a\b-c_d.png");
        assert_eq!(
            windows_quote(r"C:\Users\A B\x.png"),
            r#""C:\Users\A B\x.png""#
        );
        assert_eq!(windows_quote(r"C:\a&b (1)\x"), r#""C:\a&b (1)\x""#);
        assert_eq!(windows_quote("截图.png"), "截图.png");
    }
}
