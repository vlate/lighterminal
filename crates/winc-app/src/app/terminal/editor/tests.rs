//! 编辑器与终端之间命令的测试：没有选中文字时发送的语句范围。

use super::*;

/// 没有选中文字时的一条语句（#1207）：Python 包括缩进的块、`else` 这类子句和装饰器下的定义，
/// 块中间的空行算在内、末尾的不算；其他语言到括号闭合为止。
#[test]
fn a_statement_spans_its_block_or_brackets() {
    let python = "@cache\ndef f(x):\n    if x:\n\n        return 1\n    else:\n        return 2\n\nprint(f(\n    1))\nprint(3)\n";
    let lines: Vec<&str> = python.lines().collect();
    let at = |n: usize| lines.get(n).map(|l| (*l).to_owned());
    assert_eq!(statement::statement(at, 0, true), 0..7);
    assert_eq!(statement::statement(at, 2, true), 2..7);
    assert_eq!(statement::statement(at, 8, true), 8..10);
    assert_eq!(statement::statement(at, 10, true), 10..11);
    assert_eq!(statement::next_code_line(at, 7), Some(8));

    let js = ["call(a, \"(\",", "  b);", "next();"];
    let at = |n: usize| js.get(n).map(|l| (*l).to_owned());
    assert_eq!(statement::statement(at, 0, false), 0..2);
}
