# Terminal 边界耦合分析与迁移清单

本文件是 [`terminal-app-extraction-plan.zh-CN.md`](terminal-app-extraction-plan.zh-CN.md) 第 3 步
「建立可复用的 Terminal 边界」的施工依据：逐模块列出 `winc-app` 终端代码对 `App` 与
非终端 crate 的耦合点，给出共享层的迁移顺序、每步的宿主接口需求和验证命令。

数据来源：提交 `cd6263415`（`feat/terminal-only-app` 分支）。统计口径为
`crates/winc-app/src/app/terminal*`（逻辑层）与 `crates/winc-app/src/view/terminal*`（绘制层）。

## 现状指标

- 逻辑层与绘制层合计约 **20 100 行**；共享 crate `winc-terminal` 现有
  `layout`、`selection`、`text`、`viewport` 约 790 行，只覆盖纯计算。
- 逻辑层共调用 **408 个** `self.*` 方法，其中 **94 个**定义在终端模块之外（即 `App` 的
  其他功能模块）；绘制层另有 **40 个** `app.*` 方法调用在终端模块之外。
- 终端代码直接读写的 `App` 字段共 **33 个**：`clipboard`、`closing`、`config`、`debug`、
  `editor`、`focus`、`fonts`、`format`、`frame`、`history`、`hits`、`ime`、`layout`、`link`、
  `lsp`、`metrics`、`opening`、`overlays`、`panes`、`plugin_runtime`、`pointer`、`remote`、
  `run`、`scroll`、`state`、`status`、`store`、`tabs`、`terminal`、`window`。
- 跨 crate 引用集中在少数模块：`winc_editor`（约 20 处）、`winc_preview::image`（5 处）、
  `winc_lsp::Severity`（1 处）；`winc_vim` 零引用。

## `winc_editor` API 的使用位置

| API | 使用处 | 独立应用的处理 |
| --- | --- | --- |
| `DocumentId` | `area.rs`、`groups.rs` | 终端标签停靠在编辑器窗格的归属记录；独立应用没有编辑器，模型改为固定单窗格或删除该字段 |
| `wsl::locate`、`wsl::from_terminal`、`wsl::locate_here`、`wsl::same_system` | `helper/launch.rs`、`paste.rs` | WSL 不在独立应用范围内；抽成可选回调或 cfg 隔离，原应用注入 |
| `file_name`、`display_name`、`display_path` | `run/plugin/variables.rs`、`python/picker.rs` | 纯路径格式化，应下沉到 `winc-backend` 或 `winc-terminal` |
| `shell::Shell`、`shell::Feed`、`shell::capture_background` | `run/plugin.rs` | 运行配置依赖 shell 工具发现；独立应用保留本机部分时需要把这组 API 移出 `winc-editor` |
| `background::spawn_blocking` | `local_paste.rs`、`run/plugin.rs` | 线程池工具，应下沉到共享 crate（如 `winc-backend` 本机部分） |
| `TextSearch`、`FIRST_SEARCH_SLICE`、`SEARCH_SLICE` | `find.rs` | 终端内查找的文本搜索核心，应下沉为共享的文字搜索工具 |
| `goto` | `link.rs` | 跳转到编辑器文档；仅原应用支持 |
| `format::ToolPlace` | `run/plugin.rs` | 保存时格式化；仅原应用支持 |
| `paste::encode_png` | `local_paste/tests.rs` | 仅测试 |
| `Editor`、`Document`、`Workspace::open` | 各 `tests.rs` | 仅测试 |

`winc_preview::image`（`decode_bytes`、`inflate_zlib`、`resize`、`Pixels`、`size_label`）
只被 `images.rs` 使用（OSC 52 类终端图片协议）：图片解码应随终端模块一起移入共享层，
或下沉到 `winc-pty` 的屏幕模型旁边。

## `App` 外部方法的分类（94 个）

按迁移去向分组；括号内为方法名。

1. **窗口与界面基础（宿主必须提供，约 20 个）**：`request_redraw`、`relayout`、
   `set_focus`、`show_window`、`raise`、`update_cursor_icon`、`clock`、`animations_on`、
   `reset_blink`、`flash`、`drag_scroll_lines`、`spawn_then`、`spawn_blocking_then`、
   `when_loaded`、`current_session`、`key_context`、`click_count`、`text_width_changing`、
   `update_state`、`save_config`。
2. **通知、菜单与浮层（宿主必须提供，约 14 个）**：`notify`、`show_alert`、`show_confirm`、
   `close_picker`、`update_config_notice`、`open_button_menu`、`overlay_covers`、
   `picker_refresh`、`picker_reveal`、`on_key_field`、`finish_name_input`、`clipboard_text`、
   `set_clipboard`、`flash`。
3. **标签停靠与编辑区集成（模型可改简，约 20 个）**：`activate_tab`、`cycle_tab`、
   `focus_pane`、`focus_tab_number`、`tab_slot_at`、`drop_area`、`drop_tabs`、
   `drop_empty_pane`、`pane_drop_at`、`editor_card`、`ensure_caret_visible`、
   `aux_tab_group`、`aux_tabs_in`、`aux_tab_dock`、`aux_tab_right`、`aux_tab_shown_in_group`、
   `shown_aux_tab_in`、`show_aux_tab`、`hide_aux_tab`、`has_aux_tabs_in`、
   `restore_aux_session`、`restoring_tabs`、`forget_closed_panes`。
   独立应用没有编辑器窗格：这组大多可退化为「终端标签永远在唯一主区域」的简化实现，
   由共享层保留扩展点。
4. **编辑器与文档（仅原应用，约 12 个）**：`document_file_target`、`write_document`、
   `jump_to`、`is_folder`、`may_be_file`、`relative_path`、`reveal_path`、`open_folder`、
   `open_path`、`open_path_or_new`、`note_opened_file`、`known_folder`、`extra_folders`、
   `outline_docked`、`focus_in_docked_search`。
5. **插件与运行配置（仅原应用或待拆分，约 14 个）**：`begin_plugin_problems`、
   `confirm_plugin_command`、`plugin_command`、`plugin_command_installed`、
   `plugin_confirm_pending`、`plugin_requires`、`plugin_run_available`、
   `open_plugin_input_run_with_overrides`、`run_with_plugin_secrets`、
   `schedule_plugin_save_run`、`refresh_plugin_runs`、`start_plugin_log`、
   `try_remembered_command_inputs`。
6. **LSP、远程与调试面板（仅原应用，约 15 个）**：`lsp_enabled`、`recheck_lsp_install`、
   `reconfigure_lsp_settings`、`open_remote_url`、`remote_enabled`、`problems*`、
   `debug_*`（视图层 19 个）、`refresh_problems`、`problem_rows`、`problems_content` 等。

绘制层同样依赖 `app.fonts`、`app.metrics`、`app.palette`、`app.pointer`、`app.hits`、
`app.layout`、`app.ime` 这组通用界面状态；这组应进入共享的 `RenderCtx`/`Host`。

## 宿主接口草案

共享 crate 增加 `host` 模块，定义两个 trait，由 `winc-app::App` 与独立应用的最小宿主
分别实现：

```rust
/// 终端绘制所需的界面状态；一次绘制开始时由宿主构造。
pub trait RenderCtx {
    fn palette(&self) -> &Palette;          // 终端配色
    fn fonts(&self) -> &ViewFonts;          // 界面/等宽字体
    fn metrics(&self) -> &TextMetrics;      // 行高、字格宽
    fn record_hit(&mut self, area: HitArea, rect: Rect);
    fn pointer(&self) -> &Pointer;
}

/// 终端面板与宿主应用的交互面；从上表第 1、2 组方法收敛而来。
pub trait TerminalHost: RenderCtx {
    fn request_redraw(&mut self);
    fn relayout(&mut self);
    fn set_focus(&mut self, focus: Focus);
    fn notify(&mut self, notice: Notice);
    fn clipboard_text(&self) -> Option<Cow<'_, str>>;
    fn set_clipboard(&mut self, text: &str);
    fn spawn_then(&mut self, done: TerminalEvent, job: impl FnOnce() + Send + 'static);
    fn config(&self) -> &Config;
    // ……第 1、2 组的其余方法
}
```

第 3 组（停靠集成）先以 `AuxArea` 选项对象进入共享层；第 4–6 组不进入共享层，
保留在 `winc-app` 的适配代码里（trait 的默认实现返回 `None`/空），独立应用的宿主
不实现它们。

## 迁移阶段与验证

每阶段完成后在云端（Codespace `musical-barnacle-rrxxp6wqq9wfwxvr`）执行：

```bash
cargo fmt --all --check
cargo clippy --locked -p winc-terminal -p winc-app --all-targets -- -D warnings
cargo test --locked -p winc-terminal
cargo test --locked -p winc-app --lib terminal
```

| 阶段 | 内容 | 迁出模块 | 宿主需求 |
| --- | --- | --- | --- |
| A1 | 纯几何与状态机 | `tab.rs` 余下计算、`strip.rs`、`blocks.rs`、`locate.rs`、`output.rs`、`list_edge.rs`、`cursor.rs`、`split.rs`、`shells.rs`、`start.rs` | 无（纯函数/自有状态） |
| A2 | 文字搜索下沉 | `find.rs` 的 `TextSearch` 使用 → 共享搜索工具 | 无 |
| A3 | 图片解码下沉 | `images.rs` → `winc-terminal::images`（含 `winc_preview::image` 依赖转移） | 无 |
| B1 | 输入与剪贴板 | `keys.rs`、`pointer.rs`、`paste.rs`、`local_paste.rs` | `TerminalHost`（剪贴板、焦点、IME、重绘） |
| B2 | 绘制层 | `view/terminal/grid.rs`、`list.rs`、`tabs.rs`、`powerline.rs` → `winc-terminal::render` | `RenderCtx` |
| B3 | 面板状态机 | `terminal.rs`（`TerminalPanel`）、`groups.rs`、`docks.rs`、`area.rs`、`session.rs` | `TerminalHost` + 简化的停靠模型 |
| C1 | helper 启动 | `helper.rs`（剥离 WSL 分支为注入回调）、`python.rs` | 本机文件操作 |
| C2 | 独立应用接入 | `crates/lighterminal` 改为最小宿主：窗口、事件循环、主题/字体加载、配置目录 | 全部 `TerminalHost` |
| C3 | 构建裁剪 | `lighterminal` 依赖仅剩 `winc-terminal`、`winc-pty`、`winc-theme`、`winc-config`、`winc-i18n`、`winc-keymap`、`winc-layout`、`winc-version`、`cpui-render`、`cpui-icons`、`winit` | — |

注意事项：

- `winc-config` 目前依赖 `winc-backend` 与 `winc-syntax`，`winc-theme` 依赖
  `winc-config`、`winc-core`、`winc-syntax`；C3 阶段需要核对这条链是否带进编辑器代码，
  必要时把配置的主题/状态读取拆薄。
- 便携包必须同时包含同目标的 `winc-pty.exe`（见计划的「尚未完成」一节）。
- 原应用每阶段都要先行接入共享层并通过现有 79 项终端测试，再进入下一阶段。

## 云端基线（2027-01-01，Codespace 2 核）

- `cargo fmt --all --check`：`winc-terminal/src/text.rs`、`selection.rs` 有一处违规，
  已在云端修复并以 `style: format shared terminal text module`（`cd6263415`）提交。
- `cargo test -p winc-terminal`：7 项通过。
- `cargo test --locked -p winc-layout terminal_only_tests`：2 项通过。
- `cargo test --locked -p winc-app --lib terminal`：79 项通过。
- 云端 `git push` 因 Codespace 的 `gh` 未登录而失败；提交统一由本地推送，
  云端 `git pull` 同步。
