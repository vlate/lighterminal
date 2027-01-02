# `lighterminal` 独立 Terminal 应用提取计划（实施方案）

跟踪 issue：[#2](https://github.com/vlate/lighterminal/issues/2)

> 最新进度与已确定执行路线见 [`terminal-app-progress.zh-CN.md`](terminal-app-progress.zh-CN.md)
> 与 [`terminal-boundary-analysis.zh-CN.md`](terminal-boundary-analysis.zh-CN.md)。

## 目标

在保留原应用完整功能的同时，提取一个独立的 Terminal 应用。两者沿用现有窗口、
渲染、主题和 Terminal 交互体验；原应用可将 Terminal 设为启动页面并放在主编辑区，
独立应用启动后则直接在主工作区显示 Terminal。独立应用不提供与 Terminal 无关的
编辑器、文件树、全局搜索、Git、LSP、预览等功能。

独立应用使用 `lighterminal` crate 和可执行文件名，并以独立应用标识保存配置与状态。
Windows 便携包暂时复用 Winc 图标；安装包标识、签名/更新通道及配置迁移策略仍待通过
issue 确认。

独立应用的产品范围不包含 SSH 和 WSL；远程 Terminal 能力继续只保留在原应用中。
独立应用只实现本机 Terminal、现有窗口和主题交互，以及与本机 PTY 辅助进程相关的
会话恢复能力。

## 项目现状

- 当前工作区版本为 `0.3.1030`。提交 `7e52eca27` 的说明是升级到 `v0.2.991`，其直接
  父提交 `bb9a7fbd2a934a4cc9f38af069121bca86749493` 中的 `VERSION` 为 `0.2.719`。
  因此不要假定仓库里存在可直接 checkout 的 `0.2.990` 基线；若确定从
  `0.2.991` 之前开始，应将上述父提交作为明确的代码锚点，并在新分支上工作。
- 当前配置已支持 `editor.startupView = "terminal"`；没有工作区或文件标签时会在启动后
  创建一个编辑区 Terminal。当前代码也支持将运行中的 Terminal 标签移入主编辑区。
  这两项能力不在上述旧基线中，回退后必须先恢复或重新实现，不能认为它们会随旧代码保留。
- Terminal 的 VT/PTY 辅助进程、协议和屏幕状态主要在
  [`crates/winc-pty`](../crates/winc-pty/)；Terminal UI、输入、标签、分栏、会话恢复和
  与窗口事件的集成主要在 [`crates/winc-app/src/app/terminal`](../crates/winc-app/src/app/terminal/)、
  [`crates/winc-app/src/view/terminal.rs`](../crates/winc-app/src/view/terminal.rs) 及
  `winc-app` 的输入、生命周期和工作区代码中。
- [`crates/winc-app/Cargo.toml`](../crates/winc-app/Cargo.toml) 同时依赖编辑器、LSP、
  预览、语法等非 Terminal crate；[`crates/winc/Cargo.toml`](../crates/winc/Cargo.toml)
  只是启动 `winc-app` 的薄入口。仅增加第二个入口 crate，不能自动去掉这些模块或依赖。
- Terminal 会话和终端标签在 [`crates/winc-config/src/state/terminal.rs`](../crates/winc-config/src/state/terminal.rs)
  中有持久化模型；终端启动目录和辅助进程还会经过 `winc-backend`。原应用的远程主机、
  SSH 和 WSL 能力继续经过 `winc-server` 和 `winc-watch`；独立应用不接入这些能力，
  因而不应为了兼容远程功能而引入相应模块。
- Terminal 独立应用由 issue [#2](https://github.com/vlate/lighterminal/issues/2) 跟踪；
  产品身份、安装包和数据迁移等尚未确认的决策仍需在该 issue 中讨论。

## 当前进展

截至 2027-01-02，已完成 Terminal-only 实验入口和共享终端层的多阶段增量抽取，当前在
`feat/terminal-only-app` 分支进行 B3 面板状态机迁移。详细提交和验证记录见
[`terminal-app-progress.zh-CN.md`](terminal-app-progress.zh-CN.md)。

### 已完成

- `lighterminal` 实验入口、独立配置/状态目录、Terminal-only 运行时隔离及本机终端现场恢复；
  入口目前仍通过 `winc_app::run_terminal()` 启动。
- C、A1–A3、B1、B2 已完成：纯终端计算、查找匹配器、图片解码、按键编码、剪贴板规则、
  `TerminalHost` 基础接口，以及网格绘制、通用界面原语、标签栏排版和滚动计算已逐步下沉到
  `winc-terminal`；原 Winc 应用继续委托共享实现。
- B3 已将 `Dock`、`DockState`、`PanelMotion`、停靠动画状态和分栏几何下沉至共享层。
- B3 又将分组状态抽为泛型 `GroupState<Tab, EditorId>`，并迁移 `GroupDrop` 和纯拖放目标计算；
  Winc 仍在宿主侧处理编辑器 ID、命中测试和实际移动；面板显隐/换位动画插值由共享
  `DockState::shown` 计算。
- 最新验证在 `262efa347`：`cargo fmt --all --check`、`winc-terminal` 25 项测试、
  `winc-app` Terminal 76 项测试和单线程 clippy 均通过，命令详见进度记录。

### 尚未完成

- B3 仍在进行：分组状态已迁入泛型 `winc_terminal::panel::GroupState<Tab, EditorId>`；
  Winc 通过适配类型别名绑定 `TermTab` 和 `winc_editor::DocumentId`，共享 crate 不依赖编辑器模型。
  `GroupDrop` 及分栏内容区的纯拖放目标计算也已迁入共享层。`TerminalPanel`、焦点/辅助标签
  集成、会话停靠逻辑和标签/列表遍历绘制仍在 `winc-app`，下一步需继续拆分这些宿主行为。
- C1 尚未开始：抽取本机 helper 启动和 Python 运行配置，同时将 WSL/远程分支留在原应用适配层。
- C2、C3 尚未开始：`crates/lighterminal/Cargo.toml` 仍直接依赖 `winc-app`，没有最小窗口宿主；
  编辑器、Git、LSP、预览等依赖和代码仍在构建图中。
- 便携包曾缺少 `winc-pty.exe`，因此终端无法启动；重新验证打包时必须包含同目标 helper。
- macOS、Windows 真机、其他 Windows 架构、正式安装包、CI 发布和配置迁移仍未验证或完成。

下一步按详细进度记录继续 B3，优先明确共享面板状态与宿主边界，再迁移可独立于 `App` 的状态；
每个阶段先保证原 Winc 继续使用共享实现并通过聚焦验证，之后再进入 C1–C3。当前不能声称
`lighterminal` 已从编辑器依赖或代码中裁剪。

## 建议实施步骤

### 1. 固定基线并列清保留范围

1. 从 `bb9a7fbd2a934a4cc9f38af069121bca86749493` 创建专用分支；记录实际构建版本和
   `git rev-parse HEAD`，不要改写现有 `dev` 工作区。
2. 以当前 Terminal 能力为验收清单，逐项核对旧基线：PTY 与 shell、输入/粘贴、回滚、
   标签和分栏、搜索、主题、键鼠交互、重启与会话恢复和脚本/运行配置。
   SSH/WSL 和编辑项目中的远程功能继续作为原应用能力，不纳入 `lighterminal`。
   将依赖编辑器选区或项目视图的操作（如把选中代码发送到 Terminal）标记为仅原应用支持。
3. 确认独立应用的配置目录、快捷键和安装包标识；检查旧版本配置、
   Terminal 会话文件和用户数据的兼容策略。

### 2. 先恢复原应用的目标体验

1. 在旧基线上为原应用恢复 `editor.startupView` 的 Terminal 选项；无恢复会话和启动参数
   覆盖时，启动一个主编辑区 Terminal，而不是先显示开始页或打开底部面板。
2. 恢复 Terminal 标签进入主编辑区的布局、焦点、关闭、拖动、窗口缩放、状态保存和重新
   打开行为。原应用选择其他启动页或禁用 Terminal 时，保持既有行为。
3. 用 focused 测试保护启动页选择、会话恢复不重复创建 Terminal、Terminal 标签位置恢复
   等状态边界；完成后再抽取共享代码，避免把尚未恢复的体验复制到新应用。

### 3. 建立可复用的 Terminal 边界

1. 不重写现有绘制与交互。先把 Terminal UI 与 `App` 的直接耦合逐步隔离：将 Terminal
   使用的主机能力显式化，例如窗口/渲染上下文、主题、焦点与输入、Terminal 配置、本机文件
   操作和生命周期通知。
2. 将两应用真正共享的 Terminal 状态机、绘制、输入和终端会话管理移入一个共享 crate
   （建议暂名 `winc-terminal`）；保留 `winc-pty` 负责伪终端、VT 协议和 helper 进程。
   迁移时维持现有 API 行为和 UI，不把编辑器、文件树或 Git 状态反向带入共享层。
3. 先由原应用改用共享边界并通过现有 Terminal 测试，再由新应用接入。若发现某功能依赖
   编辑器或插件框架，应明确放在原应用适配层，不要在独立应用里复制一套伪实现。

### 4. 增加 Terminal-only 应用（部分完成）

1. 已新增独立入口并设置隔离的配置/状态目录；当前仍调用完整的 `winc-app`，尚未实现
   最小窗口宿主或独立共享 Terminal UI。
2. **未完成。** 新应用仍会编译编辑器、Git、LSP、预览等依赖。需先完成共享边界，再将
   `lighterminal` 改为只连接本机 Terminal 所需 crate。
3. 已设置独立应用标识和终端-only 默认启动；配置迁移策略尚未确认，不共享或覆盖 Winc
   的现场数据。

### 5. 更新构建、发布和文档（部分完成）

1. 已增加 workspace crate 和本地运行命令，并手动交叉构建 Windows x64 便携 ZIP；
   CI、正式打包和两应用独立测试流程未完成。
2. 已设置可执行文件名，并在 Windows GNU 可执行文件中嵌入图标；应用元数据、独立安装包、
   签名/更新通道及 macOS/Linux 打包路径仍待实施。
3. README 已说明实验状态；两应用功能差异、数据迁移和完整用户文档仍待补齐。

## 验收标准

- 原应用可设置 Terminal 启动页；启动时主编辑区显示 Terminal，并且现有编辑器、项目和
  Terminal 功能未回归。显式打开文件/目录、恢复已有会话或禁用 Terminal 时，启动优先级
  与旧设计一致。
- Terminal-only 应用启动后中央工作区即为可交互 Terminal；窗口打开、焦点、大小变化、
  多标签/分栏、输入、滚动、主题和退出恢复可用，不显示非 Terminal 功能。
- 两个应用的 Terminal 界面和交互来自同一套共享实现；Terminal-only 应用的依赖/二进制
  不再包含仅编辑器、Git、LSP、预览等功能所需的模块。
- 默认状态目录彼此隔离，Terminal 会话恢复和 helper 启动失败均提供明确
  错误，不丢失已有会话数据。
- 至少完成两个应用的格式检查、clippy、测试和文档构建；在 macOS、Linux、Windows 验证
  平台特有 PTY、打包和启动路径。影响启动时间或二进制体积时，记录两应用的基准对比。

## 主要风险与控制

| 风险 | 控制方式 |
| --- | --- |
| Terminal 深度依赖 `winc-app::App`，抽取变成跨模块大改 | 先明确 host/context 边界；分小步迁移并让原应用持续使用共享实现 |
| 回退基线没有当前启动页和编辑区 Terminal 能力 | 先在原应用恢复并测试，再进行共享化 |
| 为减少新应用功能而误删原应用能力 | 新入口隔离依赖和产品配置；原入口行为作为回归基准 |
| SSH、WSL、脚本和插件运行逻辑带入大量非 Terminal 框架 | 独立应用明确排除 SSH、WSL 和插件运行逻辑；脚本能力按本机依赖拆分，依赖项目上下文的部分仅保留在原应用 |
| 两应用意外共享或破坏用户数据 | 独立应用标识和配置目录；迁移/共享策略需显式确认 |
| 大型拆分一次提交难以验证 | 分阶段合并：旧基线恢复、共享层、独立入口、跨平台发布 |
