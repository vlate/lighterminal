//! 代码字体连字的范围：从某一列起的一段相邻符号或标签一起整形（编辑器与终端共用）。

/// 一段连字最多的字符数（字符）：更长的连续符号（如分隔线）分段整形，缓存的键不至过长。
///
/// 取自调参：编程字体中最长的连字（如 `<!--`、`|||>`）远短于此，整行分隔线通常不超过此长度。
const LIGATURE_RUN: usize = 128;

/// 标签连字方括号内最多的字符数：字体内置的标签（如 `[INFO]`、`[FIXME]`）都很短。
const LIGATURE_TAG: usize = 7;

/// 返回从 `col` 起的一段连字的末尾（不含）：标签到 `limit` 为止，符号连字到 `limit` 与
/// `symbol_limit` 中较小者为止，没有时返回 `None`。
pub fn ligature_at(
    chars: &[char],
    col: usize,
    (limit, symbol_limit): (usize, usize),
) -> Option<usize> {
    ligature_tag(chars, col, limit).or_else(|| ligature_run(chars, col, limit.min(symbol_limit)))
}

/// 返回从 `col` 起、在 `limit` 之前的一段相邻符号的末尾（不含）；不足两个字符时返回 `None`。
///
/// 只取 ASCII 标点：编程字体的连字基本由标点组成，字母、数字和其他文字逐字符绘制，不必整形。
/// 遇到标签的开括号时止于其前，使标签可以单独成段。
fn ligature_run(chars: &[char], col: usize, limit: usize) -> Option<usize> {
    let limit = limit.min(chars.len()).min(col + LIGATURE_RUN);
    let len = (col..limit)
        .take_while(|&i| {
            chars[i].is_ascii_punctuation() && (i == col || ligature_tag(chars, i, limit).is_none())
        })
        .count();
    (len >= 2).then_some(col + len)
}

/// 返回从 `col` 起、在 `limit` 之前的标签（如 `[NOTE]`）的末尾（不含），不是标签时返回 `None`。
///
/// 标签是方括号包围的 2 至 [`LIGATURE_TAG`] 个大写字母或数字，且以字母开头：普通单词和下标
/// 不送去整形。
fn ligature_tag(chars: &[char], col: usize, limit: usize) -> Option<usize> {
    if chars.get(col) != Some(&'[') {
        return None;
    }
    let limit = limit.min(chars.len()).min(col + LIGATURE_TAG + 2);
    let inner = chars.get(col + 1..limit)?;
    let len = inner
        .iter()
        .take_while(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
        .count();
    let closed = inner.get(len) == Some(&']');
    (closed && len >= 2 && inner[0].is_ascii_uppercase()).then_some(col + len + 2)
}
