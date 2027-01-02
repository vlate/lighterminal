# `lighterminal` 独立 Terminal 应用：工作进度与已确定计划

记录日期：2027-01-02
工作分支：`feat/terminal-only-app`（`dev` 为原基线，未被改写）
暂停位置：**B3 面板状态机进行中**（已完成 A1–A3、B1、B2；B3 已下沉停靠、分组和显隐动画状态）

## 已确定的执行路线与环境

- 路线：**C → A 组合**。先完成边界耦合分析与云端绿色基线（C），再按阶段把终端逻辑
  增量下沉到 `winc-terminal`，每阶段让原 Winc 应用先行接入共享层并通过测试（A）。
  不采用「另写一套简化独立终端 UI」的路线，避免与原终端不同源。
- 目标平台：**Windows x64 便携包**，构建命令需同时指定 `-p lighterminal -p winc-pty`，
  便携包必须包含同目标的 `winc-pty.exe`。
- 云端验证环境：GitHub Codespace `musical-barnacle-rrxxp6wqq9wfwxvr`
  （`vlate/lighterminal`），Rust 1.99.1 在 `~/.cargo/bin`。
- 协作流程：本地编辑代码 → 提交并推送 GitHub → 云端 `git fetch origin` 后
  `git reset --hard origin/feat/terminal-only-app` → 云端执行构建/测试/clippy。
  **所有测试、构建与 clippy 只在 Codespace 云端执行**，本地不做编译验证；通过
  `gh codespace ssh -c musical-barnacle-rrxxp6wqq9wfwxvr -- "cd /workspaces/lighterminal && ..."`
  连接并同步。云端内存约 7.8 GiB 且无 swap，`winc-app --all-targets` 的 clippy 在默认并行度下
  可能被 SIGTERM；使用 `CARGO_INCREMENTAL=0 cargo clippy --locked -j 1 ...` 可稳定通过。
  Codespace 内的 `gh` 未登录、不能直接 push；云端 `git reset` 前必须先 `git fetch`，
  否则会回退到旧的远端跟踪引用。
- 本地 Git 身份：`vlate <37984211+vlate@users.noreply.github.com>`；`.workbuddy/` 已加入
  `.gitignore`，不纳入版本库。

## 关联文档

- [`terminal-app-extraction-plan.zh-CN.md`](terminal-app-extraction-plan.zh-CN.md)：总体目标、
  现状、验收标准与风险（issue #2 的实施方案）。
- [`terminal-boundary-analysis.zh-CN.md`](terminal-boundary-analysis.zh-CN.md)：C 阶段产出的
  耦合清单（约 2.01 万行终端代码、33 个 `App` 字段、94+40 个外部方法）、`RenderCtx` /
  `TerminalHost` 草案与 A1→C3 迁移阶段表。

## 已完成进度

### C 阶段：边界分析与云端基线（已完成）

- GitHub 设备流授权恢复（`repo` + `codespace` scope），连接 Codespace 并确认 Rust 1.99.1。
- 云端基线：`winc-terminal` 7 项、`winc-layout terminal_only_tests` 2 项、
  `winc-app --lib terminal` 79 项通过；修复 `winc-terminal/src/text.rs`、
  `selection.rs` 格式违规（`cd6263415`）。
- 新增 `proposals/terminal-boundary-analysis.zh-CN.md`（`94d369d1d`）。

### A1 阶段：纯逻辑下沉 `winc-terminal`（已完成）

新增共享模块（`crates/winc-terminal/src/`）：

- `blocks.rs`：`format_duration`、`rerun_bytes`（含单元测试）。
- `cursor.rs`：`CursorPreference` 与 `resolve`。
- `locate.rs` + `locate/tests.rs`：`Location`、`locations`、`url_across`、`position`、
  `resolve_location`（路径换算以回调注入，宿主仍负责 `reported_path` 与 WSL）。
- `shells.rs`：`ShellChoice`、`command_words`、Unix/Windows 本机与远端 shell 候选发现；
  本机环境探测（`detect()`）与菜单交互留在 `winc-app`。
- `layout.rs`：新增 `Metrics`（宿主主题几何参数）、`pane_cards`、`list_width`、
  `fit_tabs`、`fit_named_tabs`、`tabs_narrowed` 与共享尺寸常量（含单元测试）。
- `lib.rs`、`Cargo.toml`：公开新模块，增加 `cpui-render` 依赖并更新 `Cargo.lock`。

`winc-app` 对应模块（`app/terminal/` 下 `blocks.rs`、`cursor.rs`、`locate.rs`、
`shells.rs`、`split.rs`、`strip.rs`、`list_edge.rs`、`problems.rs`、`terminal.rs`）
改为委托共享层；保留 `App` 宿主路径换算、本机环境探测与 UI 交互。

云端验证（提交 `c5647f211`）：

```bash
cargo fmt --all --check                                              # 通过
cargo test --locked -p winc-terminal --lib                          # 11 项通过
cargo test --locked -p winc-app --lib terminal                      # 78 项通过
cargo clippy --locked -p winc-terminal -p winc-app --all-targets -- -D warnings  # 通过
```

### A2 阶段：查找匹配器下沉（已完成）

- `TextSearch` 与 `FIRST_SLICE`、`SLICE` 时间片从 `winc-editor` 移入 `winc-search`
  （`src/text_search.rs`），`winc-editor` 保留同名重导出，外部 API 不变。
- `winc-terminal::find` 重导出这组共享查找接口；`winc-app/src/app/terminal/find.rs`
  不再依赖 `winc_editor`。

### A3 阶段：终端图片解码解耦（已完成）

- 新增 `crates/winc-image`：从 `winc-preview/src/image.rs` 拆出 `Pixels`、PNG/JPEG/GIF/
  WebP/BMP/ICO 解码、`inflate_zlib`、`resize`、`size_label`、`resample.rs` 与 macOS
  `imageio.rs`（约 1030 行）。
- `winc-preview::image` 改为委托并重导出 `winc-image`，移除 `png`/`zune-jpeg`/
  `image-webp` 直接依赖；原有图片预览与测试保持一致。
- `winc-terminal::images` 重导出共享接口；`winc-app/src/app/terminal/images.rs`
  不再依赖 `winc_preview`。

A2/A3 云端验证（提交 `cc09bd38c`）：

```bash
cargo fmt --all --check
cargo test --locked -p winc-image                     # 通过
cargo test --locked -p winc-terminal --lib            # 11 项通过
cargo test --locked -p winc-preview image::tests      # 4 项通过
cargo test --locked -p winc-app --lib terminal        # 78 项通过
cargo clippy --locked -p winc-image -p winc-preview -p winc-terminal \
  -p winc-search -p winc-editor -p winc-app --all-targets -- -D warnings  # 通过
```

云端磁盘维护：Codespace `target/debug/incremental` 曾涨至 11 GB 导致磁盘写满，
已清理该增量缓存（不影响源码与功能），空间恢复到 11 GB 可用。

### B1 阶段：输入与剪贴板（已完成可下沉部分）

- `winc-terminal::input`：与窗口库无关的按键编码。
  - `OptionAsMeta`、`Modifiers`、`Named`、`KeyInput`，`mods` 按平台与配置决定 ⌥ 是否视为
    Meta，`shifted` 处理 ⇧ 与美式键盘字符对应。
  - `encode_key` 统一处理主屏行编辑快捷键（⌥←/⌥→/⌥⌫ 与 macOS 的 ⌘←/⌘→/⌘⌫）、备用屏与
    键盘协议下的原样编码，以及具名键、字符键、文字输入的编码；附 5 项单元测试。
  - `winc-app` 的 `terminal/keys.rs` 改为只做 winit 事件到 `KeyInput` 的转换与修饰键采集，
    `terminal_mods` 委托共享的 `mods`。
- `winc-terminal::paste`：`shell_safe`、`shell_quote`、`windows_quote`（含原有测试），
  `winc-app` 的 `terminal/editor.rs` 重导出，拖放与上传文件名共用同一套规则。
- `winc-terminal::host`：`TerminalHost` 宿主接口（重绘、焦点、提示、闪现、读剪贴板、写剪贴板）
  与 `NoticeKind`；`winc-app` 新增 `terminal/host.rs` 为 `App` 实现该接口，并把
  `lifecycle/notice.rs` 的 `NoticeKind` 改为重导出。
- 仍留在 `winc-app` 的部分（需要面板状态机或文件系统，随 B3/C 阶段迁出）：
  `pointer.rs`（选字与鼠标上报依赖 `TerminalPanel` 和视图几何）、`paste.rs` 的目标位置判断
  （`Destination` 依赖远端/WSL 探测）、`local_paste.rs` 的 PNG 落盘与旧文件清理（依赖文件系统
  抽象与缓存目录）。

B1 云端验证（提交 `300da9b0f`）：

```bash
cargo fmt --all --check
cargo test --locked -p winc-terminal --lib            # 17 项通过（原 11 项 + input 5 项 + paste 1 项）
cargo test --locked -p winc-app --lib terminal        # 77 项通过（1 项路径引号测试迁至共享层）
cargo clippy --locked -p winc-terminal -p winc-app --all-targets -- -D warnings  # 通过
```

### B2 阶段：网格绘制下沉 `winc-terminal::render`（网格部分已完成）

新增共享模块 `crates/winc-terminal/src/render/`：

- `RenderCtx`：绘制所需的界面状态快照（配色 `Palette`、字格宽、字号、`x_height`、
  上升/下降部、是否启用连字），宿主每次绘制开始时构造；`RenderCtx::colors` 按整屏反色、
  最低对比度、粗体亮色构造 `Colors`。
- `paint.rs`：`Paint`、`Colors`（终端颜色到界面颜色的换算、反色/淡色/隐藏/对比度保护）、
  `is_shape`。
- `line.rs`：`Segment` / `segments`、`draw_line`（底色、选区与匹配、ASCII 批量绘制、连字、
  整形、emoji 序列、方块元素、Powerline、下划线、删除线）、`Cluster` / `cluster_at`、
  `width_at`、`draw_underline`、`draw_curly_underline`（自 `view.rs` 迁入）。
- `block.rs`：`block_parts`、`draw_block_element`。
- `powerline.rs`：Powerline 分隔符绘制（整文件自 `view/terminal/powerline.rs` 迁入）。
- `ligature.rs`：`ligature_at` 及连字范围计算（自 `view/editor/glyphs.rs` 迁入）。
- `shaped.rs`：`SHAPED_RUN`、`joins`、`draw_shaped_run`（自 `view/shaped.rs` 迁入）。

`winc-app` 接入：

- `view/terminal/grid.rs` 只保留依赖宿主状态的 `draw_preedit`、`preedit_x`、`draw_images`，
  并中转导出共享的 `Colors`、`CursorLook`、`RenderCtx`、`draw_line`、`draw_cursor`、`width_at`。
- `view/terminal.rs` 构造 `RenderCtx` 传给 `draw_line`、`draw_cursor` 与 `draw_sticky`；
  光标形状/闪烁由原应用解析为 `CursorLook`。
- `view/shaped.rs`、`view/editor/glyphs.rs`、`view.rs` 改为重导出共享实现。
- 新增依赖：`winc-terminal` 依赖 `winc-core`（整形判断）、`winc-emoji`（emoji 序列）、
  `winc-theme`（配色与可读性计算）；`Cargo.lock` 已更新。

### B2 续：共享界面原语下沉（已完成）

为迁出标签栏/列表绘制，先把它们依赖的通用界面工具移入 `winc-terminal`：

- 新增 `winc-terminal::field`：原 `winc-app/src/field.rs`（`TextField`、`FieldView`、`Unit`
  与单元测试）整体移入；`winc-app` 以 `pub(crate) use winc_terminal::field` 保留原路径。
- 新增 `winc-terminal::icons`：原 `winc-app/src/icons.rs` 及 `icons/*.rs`（约 2 000 行图标描边
  绘制，只依赖 `cpui-render`、`cpui-icons`、`winc-theme`）整体移入；`winc-app` 重导出。
  补齐 `WritingGlyph` 各变体的文档以满足库 crate 的 `missing_docs`。
- 新增 `winc-terminal::animation`：`Clock`、`Presence`、`stage`、`ease_out`、`reveal` 及
  `TAB_SLIDE`、`EXIT_FADE`、`MODULE_FADE` 常量移入；`Clock` 的固定时钟构造（`frozen`、
  `stopped`）改为始终编译，测试跨 crate 仍可冻结进度；`Presence` 增加 `shown()` 读取上一帧
  状态。`winc-app` 的 `app/animation.rs` 保留卡片、模块动画等应用层部分并重导出共享项。
- 新增 `winc-terminal::render::text`：`UiCtx`（配色、界面字号、小字号、`x_height`、
  `cap_height`）及 `baseline`、`icon_center_y`、`label`、`ui_text`、`ui_text_small`、
  `truncate_end`、`ellipsize`、`fit`、`fit_with`；`winc-app` 的 `view.rs` 改为薄包装，
  `App` 侧通过 `view::ui_ctx(app)` 构造 `UiCtx`。
- 依赖：`winc-terminal` 增加 `cpui-icons`、`unicode-segmentation`（`Cargo.lock` 已同步）。

B2 续云端验证（提交 `fefc1757c`、`862c6e3fb` 及两个修复提交）：

```bash
cargo fmt --all --check
cargo test --locked -p winc-terminal --lib            # 21 项通过（原 18 项 + 迁入的 field 3 项）
cargo test --locked -p winc-app --lib terminal        # 76 项通过
cargo clippy --locked -p winc-terminal -p winc-app --all-targets -- -D warnings  # 通过
```

### B2 续 2：标签绘制原语与 `Strip` 动画状态下沉（已完成）

- 新增 `winc-terminal::render::chrome`：`TAB_TAIL`、`over`、`draw_tab_fill`、`tab_close`、
  `draw_tab_close`、`draw_tab_label`（接收 `UiCtx`）、`field_box`；`winc-app` 的
  `view/workspace/top_bar.rs`、`view/workspace/panel.rs`、`view.rs`、`view/terminal.rs`
  改为重导出或薄委托。
- 新增 `winc-terminal::animation::strip`：将 `Strip`、`Ghost`、`Drag` 及纯动画/滚动/拖动
  计算、`THRESHOLD`/`OUTSIDE` 从 `winc-app/src/app/terminal/strip.rs` 整体移入；宿主侧仅保留
  `impl App` 的面板状态机方法。`frozen` 字段始终编译，供宿主测试冻结时钟。
- 云端验证（提交 `e3f856919` 及修复 `a582b25c1`、`5c50d3ac8`）：`cargo fmt --all --check`、
  `cargo test --locked -p winc-terminal --lib`（21 项）、
  `cargo test --locked -p winc-app --lib terminal`、
  `cargo clippy --locked -p winc-terminal -p winc-app --all-targets -- -D warnings`。

### B2 续 3：单行输入框与标签栏排版下沉（已完成）

- 新增 `winc-terminal::field::draw`：`FieldCtx`（界面文字度量、`preedit`、组字光标位置、
  闪烁可见性）、`draw_single_line`、`draw_field_caret`、`draw_mask`、`grapheme_widths` 与
  相关宽度常量；`winc-app` 的 `draw_bar_field`、`draw_form_field` 改为薄委托，闪烁矩形登记
  以回调传入，输入框绘制不再依赖 `App`。
- `winc-terminal::render::chrome` 增加 `TAB_H`、`TAB_PAD_X`、`TAB_DOT`、`TAB_TEXT_X`
  与 `tab_width`；`winc-app/src/view/terminal.rs` 改为重导出。
- `Strip` 增加 `layout_horizontal`（标签宽度、滚动与当前标签显形）与 `layout_vertical`
  （条目高度、滚动与当前行显形）；`view/terminal/tabs.rs`、`list.rs` 改为调用共享计算，
  不再自带滚动排版代码。
- 云端验证（提交 `c1467f826`、`a73dcb70b`、`d5afd32aa`、`318d4fa4a`、
  `bad61ccd7`、`3cc52688c`）：`cargo fmt --all --check`、
  `cargo test --locked -p winc-terminal --lib`（21 项）、
  `cargo test --locked -p winc-app --lib terminal`（76 项）、
  `cargo clippy --locked -p winc-terminal -p winc-app --all-targets -- -D warnings` 全通过。

仍留在 `winc-app` 的绘制层：

- `view/terminal/tabs.rs`、`list.rs`、`view/terminal.rs` 的标签栏/列表绘制遍历：依赖应用层
  命中区 `Hits`、悬停状态 `Hover`/`HeaderHit`、焦点、`ime`、辅助标签与 `TermTab` 等面板模型；
  这些类型将随 B3 的面板状态机一起下沉，再由共享绘制层使用。

B2 云端验证（提交 `175aa6639`）：

```bash
cargo fmt --all --check
cargo test --locked -p winc-terminal --lib            # 18 项通过（原 17 项 + 迁入的 spare_cell 测试）
cargo test --locked -p winc-app --lib terminal        # 76 项通过（1 项 spare_cell 测试迁至共享层）
cargo clippy --locked -p winc-terminal -p winc-app --all-targets -- -D warnings  # 通过
```

### B3 阶段：面板状态机（进行中）

- 新增 `winc-terminal::panel`：`Dock`、`PanelMotion`、`DockState`（展开/最大化/底色过渡）与
  `group_cards`（按份额分栏，含覆盖完整卡片的单元测试）；`winc-app` 的 `app/terminal.rs`、
  `app/terminal/docks.rs`、`app/terminal/groups.rs` 改为重导出或薄委托。
- `DockState` 进一步封装动画状态机：`animating`、`set_motion`、`set_bg`；`docks.rs` 的
  出现/收起、换位置、显隐插值与底色过渡改为调用共享方法，`app/animation.rs` 与
  `app/editor/editing.rs` 的动画判定改为 `DockState::animating()`。
- `TermGroup` 的数据结构已迁入共享层 `GroupState<Tab, EditorId>`；Winc 通过类型别名绑定
  `TermTab` 与 `winc_editor::DocumentId`，共享 crate 不直接依赖编辑器类型。`TerminalPanel`
  和依赖 `App` 的分组操作仍留在 `winc-app`。
- 拖放目标 `GroupDrop`、布局输入 `GroupDropLayout` 和分栏内容区的边缘拆分/目标矩形计算已迁入
  `winc-terminal::panel`；Winc 仍负责命中测试、标签栏插入位置、焦点/浮层过滤和实际移动操作。
  新增共享层测试覆盖中部放入、水平/垂直边缘拆分及避免拖空源栏。
- 云端验证（提交 `d7d144c26`、`5ca7fc0a3`）：`cargo fmt --all --check`、
  `cargo test --locked -j 2 -p winc-terminal --lib`（22 项）、
  `cargo test --locked -j 2 -p winc-app --lib terminal`（76 项）、
  `CARGO_INCREMENTAL=0 cargo clippy --locked -j 1 -p winc-terminal -p winc-app --all-targets -- -D warnings`
  全通过。
- 云端验证（提交 `3239660ed`）全部通过：

  ```bash
  cargo fmt --all --check
  cargo test --locked -j 2 -p winc-terminal --lib       # 24 项通过
  cargo test --locked -j 2 -p winc-app --lib terminal   # 76 项通过
  CARGO_INCREMENTAL=0 cargo clippy --locked -j 1 -p winc-terminal -p winc-app --all-targets -- -D warnings
  ```
- 云端验证（提交 `262efa347`）全部通过：`cargo fmt --all --check`、
  `cargo test --locked -j 2 -p winc-terminal --lib`（25 项）、
  `cargo test --locked -j 2 -p winc-app --lib terminal`（76 项）和单线程 clippy。
- 下一难点：`TerminalPanel` 与 `App` 的停靠、焦点、辅助标签、IME 深度交织；需将这些宿主
  行为与共享面板状态分开，再逐步迁移标签/列表遍历绘制。

## 已确定的工作计划（待执行）

每阶段完成后统一在云端执行上述 4 条验证命令，并确保原应用终端功能不回归。

| 阶段 | 状态 | 内容 |
| --- | --- | --- |
| C | 已完成 | 边界耦合清单、宿主接口草案、云端绿色基线 |
| A1 | 已完成 | 标签/分栏/列表几何、位置识别、shell 解析、时长/重跑/光标纯逻辑下沉 |
| A2 | 已完成 | `find.rs` 的 `winc_editor::TextSearch` 与查找时间片下沉到 `winc-search` / `winc-terminal::find` |
| A3 | 已完成 | `images.rs` 的 OSC 52 图片解码拆到 `winc-image`，由 `winc-terminal::images` 重导出 |
| B1 | 已完成 | `keys.rs` 按键编码、`paste` 路径引号下沉到 `winc-terminal::input` / `paste`；新增 `TerminalHost` 与 `NoticeKind` 并为 `App` 实现 |
| B2 | 已完成 | 绘制层：网格与 `RenderCtx`、`field`（含单行输入绘制）、`icons`、`animation`（含 `Strip`）、`render::text`、`render::chrome` 与标签栏滚动排版已下沉；`tabs.rs`/`list.rs` 的遍历绘制随 B3 面板模型迁出 |
| B3 | 进行中 | 面板状态：停靠/分组状态与纯拖放几何已下沉；`TerminalPanel`/宿主行为与绘制遍历待继续 |
| C1 | 待开始 | `helper.rs` 启动流程（WSL 分支改为注入回调）、`python.rs` |
| C2 | 待开始 | `crates/lighterminal` 改为最小宿主：窗口、事件循环、主题/字体、隔离配置 |
| C3 | 待开始 | 依赖裁剪并验证二进制不再含编辑器/Git/LSP/预览代码；Windows x64 便携包含 `winc-pty.exe` |

B2 已完成并推送；B3 已下沉停靠状态、分栏几何与停靠动画状态机，并将分组数据和纯拖放目标
计算及显隐动画插值迁入共享层。当前云端与本地同步在 `262efa347`，B3 聚焦验证全通过。
下一步继续拆分 `TerminalPanel` 的宿主行为，再迁移 `tabs.rs`/`list.rs` 的遍历绘制。
