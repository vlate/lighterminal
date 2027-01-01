//! 终端按键编码：把与窗口库无关的按键和修饰键状态编码成写给终端的字节。
//!
//! 终端与程序之间只有字节流，按键要按 xterm 的规则变成控制字符或转义序列（具体序列由
//! `winc-pty` 的 `input::encode` 生成）。本模块负责宿主应用共有的那部分判断：⌥ 何时当 Meta
//! 用、主屏上行编辑的快捷键（⌥←、⌥→、⌥⌫ 和 macOS 的 ⌘←、⌘→、⌘⌫）、⇧ 与键上字符的对应。
//! 窗口库的按键事件由宿主应用先转换成 [`KeyInput`] 和 [`Modifiers`]。

use winc_pty::input::{self, Key as TermKey, Mods};
use winc_pty::protocol::Modes;

/// ⌥（Option）作为 Meta 使用的一侧。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OptionAsMeta {
    /// 左边的 ⌥。
    #[default]
    Left,
    /// 右边的 ⌥。
    Right,
    /// 两边都是。
    Both,
    /// 两边都不当 Meta 用。
    None,
}

/// 按键时的修饰键状态，尚未按平台规则换算。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Modifiers {
    /// ⇧。
    pub shift: bool,
    /// ⌃。
    pub ctrl: bool,
    /// ⌥（Alt）。是否视为 Meta 由 [`mods`] 按平台和配置决定。
    pub alt: bool,
    /// ⌘（Super）。
    pub super_: bool,
    /// 左、右 ⌥ 键是否按下；winit 只在 macOS 上报告左右 ⌥ 的状态。
    pub option_side: (bool, bool),
}

/// 终端里有意义的具名按键。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Named {
    /// 回车。
    Enter,
    /// 制表键。
    Tab,
    /// 退格。
    Backspace,
    /// Esc。
    Escape,
    /// ↑。
    Up,
    /// ↓。
    Down,
    /// ←。
    Left,
    /// →。
    Right,
    /// Home。
    Home,
    /// End。
    End,
    /// Page Up。
    PageUp,
    /// Page Down。
    PageDown,
    /// Insert。
    Insert,
    /// 向前删除（⌦）。
    Delete,
    /// 空格。
    Space,
    /// 功能键 F1–F12。
    F(u8),
}

/// 一次按键，与窗口库无关。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyInput<'a> {
    /// 具名按键。
    Named(Named),
    /// 与 ⌃ 或 Meta 一起按下的字符键：键上的字符（已按键盘布局换算为美式字符，未加 ⇧）。
    Char(char),
    /// 直接键入的文字。
    Text(&'a str),
}

/// 返回按平台规则换算后的终端修饰键。
///
/// Alt 是否视为 Meta 按平台区分：
/// - macOS：⌥ 参与输入字符（如 ⌥e 输入重音符），视为 Meta 的一侧由 `option_meta` 指定。
/// - 其他平台：Alt 不参与输入字符，一律视为 Meta；winit 在这些平台上不报告左右 Alt 的状态。
///   `AltGr` 不计入 Alt，按其输入的字符发送。
pub fn mods(raw: Modifiers, option_meta: OptionAsMeta, macos: bool) -> Mods {
    let meta = raw.alt
        && (!macos
            || match option_meta {
                OptionAsMeta::Left => raw.option_side.0,
                OptionAsMeta::Right => raw.option_side.1,
                OptionAsMeta::Both => true,
                OptionAsMeta::None => false,
            });
    Mods {
        shift: raw.shift,
        alt: meta,
        ctrl: raw.ctrl,
    }
}

/// ⇧ 加上键上的字符（美式键盘的排法）：Meta 组合要发 `ESC !` 这样的字符时用。
pub fn shifted(c: char) -> char {
    const PAIRS: [(char, char); 21] = [
        ('1', '!'),
        ('2', '@'),
        ('3', '#'),
        ('4', '$'),
        ('5', '%'),
        ('6', '^'),
        ('7', '&'),
        ('8', '*'),
        ('9', '('),
        ('0', ')'),
        ('-', '_'),
        ('=', '+'),
        ('[', '{'),
        (']', '}'),
        ('\\', '|'),
        (';', ':'),
        ('\'', '"'),
        (',', '<'),
        ('.', '>'),
        ('/', '?'),
        ('`', '~'),
    ];
    if c.is_ascii_lowercase() {
        return c.to_ascii_uppercase();
    }
    PAIRS
        .iter()
        .find(|&&(from, _)| from == c)
        .map_or(c, |&(_, to)| to)
}

/// 编码一次按键，把字节追加到 `out` 末尾；这个键在终端里没有意义时返回 `false`，不追加任何
/// 字节。
///
/// `modes` 是终端当前的模式，`keyboard` 是程序打开的 Kitty 键盘协议标志位，`macos` 表示
/// 运行在 macOS（⌘ 组合按 macOS 的规则处理）。
///
/// 主屏上的行编辑按文本框的约定发送：⌥←、⌥→ 按词移动，⌥⌫ 删掉前一个词，macOS 上 ⌘←、⌘→
/// 到行首行尾，⌘⌫ 删到行首。备用屏上的程序和启用了键盘协议的程序自行解释这些键，按修饰键
/// 原样编码；其余带 ⌘ 的组合不发。
pub fn encode_key(
    key: KeyInput<'_>,
    raw: Modifiers,
    option_meta: OptionAsMeta,
    modes: Modes,
    keyboard: u8,
    macos: bool,
    out: &mut Vec<u8>,
) -> bool {
    let mods = mods(raw, option_meta, macos);
    // 文本框的按键约定只用于主屏上的行编辑。
    let editing = !modes.has(Modes::ALT_SCREEN) && keyboard == 0;
    if macos && raw.super_ {
        let bytes: &[u8] = match key {
            KeyInput::Named(Named::Left) if editing => &[0x01],
            KeyInput::Named(Named::Right) if editing => &[0x05],
            KeyInput::Named(Named::Backspace) if editing => &[0x15],
            _ => return false,
        };
        out.extend_from_slice(bytes);
        return true;
    }
    if raw.alt && !mods.ctrl && editing {
        let bytes: Option<&[u8]> = match key {
            KeyInput::Named(Named::Left) => Some(b"\x1bb"),
            KeyInput::Named(Named::Right) => Some(b"\x1bf"),
            KeyInput::Named(Named::Backspace) => Some(b"\x1b\x7f"),
            _ => None,
        };
        if let Some(bytes) = bytes {
            out.extend_from_slice(bytes);
            return true;
        }
    }
    match key {
        KeyInput::Named(named) => {
            let term = match named {
                Named::Enter => TermKey::Enter,
                Named::Tab => TermKey::Tab,
                Named::Backspace => TermKey::Backspace,
                Named::Escape => TermKey::Escape,
                Named::Up => TermKey::Up,
                Named::Down => TermKey::Down,
                Named::Left => TermKey::Left,
                Named::Right => TermKey::Right,
                Named::Home => TermKey::Home,
                Named::End => TermKey::End,
                Named::PageUp => TermKey::PageUp,
                Named::PageDown => TermKey::PageDown,
                Named::Insert => TermKey::Insert,
                Named::Delete => TermKey::Delete,
                Named::Space if mods.ctrl || mods.alt => TermKey::Char(' '),
                Named::Space => TermKey::Text(" "),
                Named::F(n) if (1..=12).contains(&n) => TermKey::F(n),
                Named::F(_) => return false,
            };
            input::encode(term, mods, modes, keyboard, out)
        }
        KeyInput::Char(base) => {
            // 键盘协议要求发送未加 ⇧ 的键码，⇧ 记在修饰位里。
            let c = if mods.shift && keyboard == 0 {
                shifted(base)
            } else {
                base
            };
            input::encode(TermKey::Char(c), mods, modes, keyboard, out)
        }
        KeyInput::Text(text) => {
            if text.chars().any(char::is_control) {
                return false;
            }
            input::encode(TermKey::Text(text), mods, modes, keyboard, out)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(ctrl: bool, alt: bool, shift: bool, super_: bool) -> Modifiers {
        Modifiers {
            shift,
            ctrl,
            alt,
            super_,
            option_side: (true, true),
        }
    }

    fn encode(key: KeyInput<'_>, raw: Modifiers, modes: Modes) -> Option<Vec<u8>> {
        let mut out = Vec::new();
        encode_key(key, raw, OptionAsMeta::Left, modes, 0, false, &mut out).then_some(out)
    }

    #[test]
    fn option_is_meta_only_on_the_selected_side_on_macos() {
        let left = Modifiers {
            alt: true,
            option_side: (true, false),
            ..Modifiers::default()
        };
        let right = Modifiers {
            alt: true,
            option_side: (false, true),
            ..Modifiers::default()
        };
        assert!(mods(left, OptionAsMeta::Left, true).alt);
        assert!(!mods(left, OptionAsMeta::Right, true).alt);
        assert!(!mods(left, OptionAsMeta::None, true).alt);
        assert!(mods(left, OptionAsMeta::Both, true).alt);
        assert!(mods(right, OptionAsMeta::Right, true).alt);
        // 其他平台上 Alt 一律视为 Meta。
        assert!(mods(left, OptionAsMeta::None, false).alt);
        // 没有按 Alt 时不算。
        assert!(!mods(Modifiers::default(), OptionAsMeta::Both, false).alt);
    }

    #[test]
    fn shift_maps_us_keyboard_characters() {
        assert_eq!(shifted('a'), 'A');
        assert_eq!(shifted('1'), '!');
        assert_eq!(shifted('`'), '~');
        assert_eq!(shifted('中'), '中');
    }

    #[test]
    fn encoding_named_and_control_keys_matches_xterm() {
        let modes = Modes::default();
        assert_eq!(
            encode(
                KeyInput::Named(Named::Enter),
                raw(false, false, false, false),
                modes
            ),
            Some(b"\r".to_vec())
        );
        assert_eq!(
            encode(KeyInput::Text("hi"), raw(false, false, false, false), modes),
            Some(b"hi".to_vec())
        );
        // ⌃C 是控制字符，⇧ 不计入字符本身。
        assert_eq!(
            encode(KeyInput::Char('c'), raw(true, false, true, false), modes),
            Some(vec![0x03])
        );
        // Meta 加字符在普通文本前加 ESC。
        assert_eq!(
            encode(KeyInput::Text("b"), raw(false, true, false, false), modes),
            Some(b"\x1bb".to_vec())
        );
        // 带控制字符的文字不发。
        assert_eq!(
            encode(
                KeyInput::Text("a\nb"),
                raw(false, false, false, false),
                modes
            ),
            None
        );
    }

    #[test]
    fn editing_shortcuts_apply_only_on_the_main_screen() {
        let main = Modes::default();
        let alt = raw(false, true, false, false);
        assert_eq!(
            encode(KeyInput::Named(Named::Left), alt, main),
            Some(b"\x1bb".to_vec())
        );
        assert_eq!(
            encode(KeyInput::Named(Named::Backspace), alt, main),
            Some(b"\x1b\x7f".to_vec())
        );
        // ⌃⌥← 不按行编辑处理，按原样编码。
        let ctrl_alt = raw(true, true, false, false);
        assert_eq!(
            encode(KeyInput::Named(Named::Left), ctrl_alt, main),
            Some(b"\x1b[1;7D".to_vec())
        );
        // 备用屏上 ⌥← 交给程序，按修饰键编码。
        let mut alt_screen = Modes::default();
        alt_screen.set(Modes::ALT_SCREEN, true);
        assert_eq!(
            encode(KeyInput::Named(Named::Left), alt, alt_screen),
            Some(b"\x1b[1;3D".to_vec())
        );
        // 未映射的功能键不发。
        assert_eq!(encode(KeyInput::Named(Named::F(13)), alt, main), None);
    }

    #[test]
    fn super_shortcuts_are_macos_only() {
        let modes = Modes::default();
        let super_ = raw(false, false, false, true);
        let mut out = Vec::new();
        assert!(encode_key(
            KeyInput::Named(Named::Left),
            super_,
            OptionAsMeta::Left,
            modes,
            0,
            true,
            &mut out
        ));
        assert_eq!(out, vec![0x01]);
        // 其他平台上不按 ⌘ 规则拦截，方向键照常编码。
        assert_eq!(
            encode(KeyInput::Named(Named::Left), super_, modes),
            Some(b"\x1b[D".to_vec())
        );
    }
}
