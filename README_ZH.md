# oxiview

[English](README.md) | **简体中文**

oxiview 是一个用 Rust 编写的自绘 UI 框架，专为 macOS、Windows 和 Linux 原生桌面平台设计。

官方控件和应用的窗口界面遵循 Linear Precision 设计风格，提供浅色和深色外观。运行 `cargo run -p widget-gallery`，可以体验两种外观、查看输入校验效果，并用键盘操作虚拟列表。[界面设计原则](docs/conventions/ui-design.md) · [控件示例集](examples/widget-gallery/README.md)

`crates/oxiview` 中的 `oxiview` 门面是应用接入框架的公开入口。`ManagedWindow` 为保留式视图处理视口缩放、输入和帧调度，`WindowHost` 提供自定义窗口逻辑所需的钩子。官方控件提供类型化的 `NodeSemantics`，既支持直接绑定 `Signal`，也支持在 `UiTree` 中显式更新状态。`ScrollArea` 自动测量内容尺寸并同步滚动条。窗口级 `Overlay` 平面在锚定浮层可能超出视口时翻转或平移浮层，并将键盘焦点限制在当前模态层内。[公开 API](docs/adr/0055-public-facade-and-managed-window-host.md) · [浮层](docs/adr/0056-window-overlay-plane-and-modal-focus-stack.md) · [响应式控件](docs/adr/0057-typed-semantics-reactive-controls-and-scroll-area.md)

M-1 至 M9（含 M3+1）均已完成。

- **M1** 实现了首个 macOS 原生窗口、确定性的无窗口后端、专用窗口线程上的按需调度，以及带圆角矩形 SDF 快速路径的 GPU 呈现。原生视觉验收、全新克隆验证和本机性能基线比较均已通过。[M1 执行记录](docs/plans/m1-first-window.md)
- **M2** 通过 Layout Lab 验证了保留式节点树、增量 Flex/Grid/Block 布局、层叠、圆角裁剪和指针捕获。示例通过了原生验收，八项节点树与布局基准测试也均通过了基线比较。[M2 执行记录](docs/plans/m2-node-tree-and-layout.md#execution-record)
- **M3** 引入了 `Signal`、函数组件，以及可在 Rust 源文件中使用的类 JSX `view!` 表达式。贪吃蛇通过了原生验收，四项响应式与组件基准测试也均通过了基线比较。[贪吃蛇](examples/snake/README.md) · [M3 验收记录](docs/plans/m3-reactivity-and-components.md#acceptance-record)
- **M4** 加入了文本渲染。小字号字形按显示缩放比例缓存，大字号字形轮廓由 Vello GPU 渲染。项目维护者在原生贪吃蛇窗口中确认了文字的清晰度。[M4 验收记录](docs/plans/m4-text-and-snake.md#acceptance-record)
- **M5** 加入了键盘焦点、通过分层 `Keymap` 绑定触发 `Action` 的机制，以及主题支持。贪吃蛇的 M5 版本通过了键盘导航、快捷键重新绑定及保存、即时切换外观的原生验收。三项焦点环快照和三项性能测试的基线均已验收。[M5 验收记录](docs/plans/m5-focus-keyboard-and-themes.md#acceptance-record)
- **M6** 加入了文本编辑和内联 IME 输入。Markdown 编辑器在原生 macOS 环境下通过了中文输入、候选窗口定位、撤销及文件打开与保存的验收。Release 构建的回放覆盖编辑和预览行为。[M6 验收记录](docs/plans/m6-text-editing-and-markdown.md#acceptance-record)
- **M7** 在 Oxiview Logs 中交付了控件和虚拟化滚动。[M7 验收记录](docs/plans/m7-widgets-and-scrolling.md#acceptance-record)
- **M8** 在 Motion Lab 中交付了可中断动画、时间轴以及保留式变换和不透明度更新。[M8 验收记录](docs/plans/m8-interruptible-animation.md#acceptance-record)
- **M9** 在桌面工作台中交付了多窗口支持，以及菜单、文件面板、剪贴板和拖放等桌面服务。[M9 验收记录](docs/plans/m9-multiple-windows-and-desktop-services.md#acceptance-record)

工具链固定为 Rust 1.100.1 稳定版，使用 2024 Edition。

## Motion Lab

拖动由弹簧动画驱动的圆盘，在它移动途中改变目标位置，或比较四种缓动曲线和三种时间轴编排方式。同一套保留式视图既可在 macOS 上交互运行，也可在无窗口回放中由虚拟时钟驱动。[Motion Lab 操作说明](examples/motion-lab/README.md) · [M8 验收记录](docs/plans/m8-interruptible-animation.md#acceptance-record)

```sh
cargo run --release -p motion-lab
cargo run --release -p motion-lab -- --headless
```

## 桌面工作台

打开两个原生项目窗口，添加附件、粘贴图片，或切换窗口材质。工作台可以为每个窗口分配独立线程，也可以让多个窗口共用一个窗口线程。无窗口回放覆盖这两种线程配置。[工作台操作说明](examples/desktop-workbench/README.md) · [M9 验收记录](docs/plans/m9-multiple-windows-and-desktop-services.md#acceptance-record)

```sh
cargo run --release -p desktop-workbench
cargo run --release -p desktop-workbench -- --headless
```

## 日志查看器

Oxiview Logs 随 M7 交付。可以打开本地日志，也可以浏览十万条示例记录。列表可在当前行展开消息。表格支持按列排序、调整列宽、在单元格之间移动，以及复制矩形选区。开启跟随后，查看器会让最新一条匹配记录保持可见，直到你向上滚动查看较早的记录。[日志查看器与键盘操作](examples/log-viewer-oxi/README.md) · [交付记录与滚动性能后续工作](docs/plans/m7-widgets-and-scrolling.md#acceptance-record)

```sh
cargo run --release -p log-viewer-oxi
cargo run --release -p log-viewer-oxi -- --headless --json
```

## Markdown 编辑器

在 macOS 上运行原生双栏编辑器，或通过 Release 构建的无窗口回放运行同一应用。

```sh
cargo run --release -p markdown-editor-oxi
cargo run --release -p markdown-editor-oxi -- --headless --json
```

打开 Markdown 文件，通过内联 IME 编辑多语言文本，并预览表格、本地图片、Mermaid 图表和 LaTeX 公式。[编辑器与键盘操作](examples/markdown-editor-oxi/README.md) · [M6 计划](docs/plans/m6-text-editing-and-markdown.md)

## 贪吃蛇

在 macOS 14 或更高版本上运行贪吃蛇，需要可见的桌面会话和支持 Metal 的 GPU。

```sh
cargo run --release -p snake
```

运行 `cargo run --release -p snake-oxi` 可体验同一款游戏。这个版本使用 Rust 编写游戏逻辑，搭配预编译的 `.oxi` 视图和样式。[.oxi 版贪吃蛇](examples/snake-oxi/README.md)

运行 `cargo run --release -p snake-m5-oxi` 可体验 M5 版本。按 Tab 将焦点移到界面内的 Settings，可切换外观或录入重启后仍会保留的游戏快捷键。游戏区域和设置面板分别在各自的焦点上下文中处理方向键。[贪吃蛇 M5 示例](examples/snake-m5-oxi/README.md)

Neovim 和 LazyVim 插件支持 `.oxi` 语法高亮、实时语法诊断，以及在视图和 Rust 代码之间跳转。[Neovim 和 LazyVim 插件](editors/oxi.nvim/README.md)

追加 `-- --debug-overlay` 可在右上角显示应用帧率、显示刷新节奏、CPU 耗时、场景与布局计数以及视口缩放比例。Classic 档起步时每 125 ms 移动一格，因此稳定行进时应用帧率约为 8 FPS。调试浮层默认关闭，进入空闲状态后再刷新一次便停止更新。

Enter 开始新局，空格暂停或继续，方向键或 WASD 控制转向。游戏也支持鼠标操作和速度选择，并显示得分、本次会话最高分和最近几局记录。准备、暂停和结束时均无周期性步进。窗口失去激活状态时游戏会暂停，返回后需要手动继续。

运行以下命令，可在不打开窗口的情况下生成采用真实字体渲染的图像，并进行确定性验收。

```sh
cargo run --release -p snake -- --headless --json
```

产物和验收结果清单写入 `target/xtask/snake/`。运行 `./examples/snake/package-macos.sh` 可在该目录生成能直接打开的 macOS 应用包。M3 验收记录涵盖响应式组件，M4 验收记录涵盖文本和渲染。[M3 验收记录](docs/plans/m3-reactivity-and-components.md#acceptance-record) · [M4 验收记录](docs/plans/m4-text-and-snake.md#acceptance-record)

## 性能

<!-- oxiview-perf:start -->

**测试环境** · Apple M2 Pro (Mac14,10) · 32 GiB · macOS 27.2 · Rust 1.97.0 · 120 Hz Retina (2×)

**M7 日志查看器 · 2026-11-23 `32f6c6d`\***

| 十万行原生滚动 | 上屏 / 预期时隙 | 测量结果 |
| --- | ---: | ---: |
| 无跟踪 1 | 1192 / 1200 | 119.2 FPS |
| 无跟踪 2 | 1160 / 1200 | 116.0 FPS |
| 无跟踪 3 | 1186 / 1200 | 118.6 FPS |
| Apple 跟踪 1 | 751 / 1200 | 0.83 ms/s（下限） |
| Apple 跟踪 2 | 1162 / 1200 | 0.83 ms/s（下限） |

### 窗口延迟、空闲 CPU 与离屏渲染

macOS 探针从投递每个合成 AppKit 指针事件前开始计时。每轮测量 120 个事件，延迟取三轮 P95 的中位数。提交延迟计至呈现器返回，显示延迟计至 Metal 记录的实际上屏时刻。1280 × 840 离屏测试计入场景编码、GPU 完成和 RGBA 回读。

| 指标 | 记录基线 `9078375`\* | M1 验收 `4c324e1`\* | 帧调度修复后完整复测 `82a8325`\* |
| --- | ---: | ---: | ---: |
| 窗口输入至提交，P95 | 4.573 ms | 4.620 ms | 4.3136 ms |
| 窗口输入至实际呈现，P95 | 30.262 ms | 27.304 ms | 27.1255 ms |
| 空闲进程 CPU（观测时长） | 0.02458% (5 s) | 0.00937% (30 s) | 0.00820% (30 s) |
| 空闲提交帧 / 呈现帧 / 显示链路事件 | 0 / 0 / 0 | 0 / 0 / 0 | 0 / 0 / 0 |
| 离屏 GPU，1 个稀疏圆角矩形 | 4.130 ms | 2.511 ms | 2.267 ms |
| 离屏 GPU，128 个稀疏圆角矩形 | 2.842 ms | 2.742 ms | 2.487 ms |
| 离屏 GPU，1,000 个稀疏圆角矩形 | 7.465 ms | 4.394 ms | 4.272 ms |

### 连续动画与输入延迟

Release 构建在 2× 缩放下绘制 128 个运动对象和统计面板，预热 1 秒。显示 FPS 只计入 Metal 确认呈现的帧，多轮结果取中位数。

| 测试记录 | 模式与物理像素 | 采样 | 显示 FPS | 帧间隔 P95 | 较长观测 |
| --- | --- | ---: | ---: | ---: | ---: |
| 帧调度修复前 `82a8325`\* | 窗口 · 1920 × 1200 | 1 × 5 s | 119.6 | 8.34 ms | — |
| 帧调度修复后完整复测 `82a8325`\* | 窗口 · 1920 × 1200 | 3 × 5 s | 119.6 | 8.34 ms | 119.35 FPS (1 × 20 s) |
| 帧调度修复前 `82a8325`\* | 全屏 FIFO · 3456 × 2168 | 1 × 5 s | 53.6 | 33.33 ms | — |
| 帧调度修复后完整复测 `82a8325`\* | 全屏 FIFO · 3456 × 2168 | 3 × 5 s | 119.6 | 8.34 ms | 119.95 FPS (1 × 20 s) |

帧调度修复前 `82a8325`\* 的独立全屏指针探针测得输入捕获至实际呈现 P95 为 50.2 ms 和 50.4 ms，上屏标记为 112/112 个。

帧调度修复后完整复测 `82a8325`\* 的独立全屏指针探针测得输入捕获至实际呈现 P95 为 40.0 ms 和 42.4 ms，上屏标记为 111/111 个。另一项持续输入测试测得输入至提交 P95 为 10.67 ms。

星号表示测量时工作树含本地改动，哈希为当时的 Git HEAD。对应改动后来落入的提交见历史归档。

<!-- oxiview-perf:end -->

[完整性能历史](docs/performance/history.md) · [测量与更新流程](docs/conventions/testing-performance.md)

### 复现动画测量

运行 `cargo run --release -p animation-fps` 可查看实时面板。要复现对比结果，请在同一台显示器上分别运行以下命令。

```sh
cargo run --release -p animation-fps -- --objects 128 --measure 5 --json
cargo run --release -p animation-fps -- --objects 128 --measure 5 --fullscreen --json
```

示例分别报告帧提交和实际上屏的情况。结合以物理像素计的尺寸，对比实际显示帧率 `displayed_fps` 和上屏帧间隔的 P95 `display_gap_p95_ms`。[测量说明](examples/animation-fps/README.md) · [原生帧调度实测](docs/adr/0036-fifo-drawable-readiness.md)

## Layout Lab

在 macOS 14 或更高版本上运行 M2 的 Layout Lab，需要可见的桌面会话和支持 Metal 的 GPU。

```sh
cargo run --release -p window -- --layout-demo
```

用 **ADD / REMOVE** 增删节点，**WRAP / RESIZE** 调整 Flex 布局，**LAYER** 改变层叠顺序，**RESET** 恢复位置和尺寸。将指针悬停在色块上，可观察悬停效果。点击普通流式布局中的色块可改变宽度，点击 Grid 中的色块可改变不透明度。将橙色色块拖出裁剪边界或窗口后松开。调整窗口大小可观察布局如何随之变化。这个较早的示例仍使用位图诊断文字，贪吃蛇则使用新的真实字体渲染路径。

运行以下命令可进行确定性交互检查，并生成由 CPU 渲染的预览图。

```sh
cargo run --release -p window -- --layout-demo --headless
```

检查涵盖节点创建与移除、旧 ID 失效、重排、Grid 定位、拖动时的指针捕获、层叠，以及输入不变时避免重绘。三张预览图写入 `target/xtask/m2-preview/{initial,interacted,resized}.png`。应用集成测试还会以 1×、1.5× 和 2× 的缩放比例渲染专用的 CPU 快照测试用例。Layout Lab 还可在原生指针捕获验收中记录指针事件的投递情况。[原生指针捕获验收](examples/window/README.md#native-capture-review)

## M1 窗口诊断

在 macOS 14 或更高版本上运行指针跟随示例，需要可见的桌面会话和支持 Metal 的 GPU。

```sh
cargo run --release -p window -- --debug-overlay
```

移动指针、调整窗口大小，或按 Ctrl+Cmd+F 切换全屏。调试浮层以一个刷新周期为参照，显示从绘制到提交、从该帧最早输入到提交的延迟。连续输入时，延迟条可能超过参照线。M1 基线使用一组覆盖不同刷新相位的独立负载。实际像素上屏延迟可超过一个刷新周期，验收以人工记录的基线为准。[M1 延迟验收标准](docs/adr/0026-m1-native-latency-gates.md)

运行以下命令，无需打开原生窗口即可生成由 CPU 渲染的示例图。

```sh
cargo run --release -p window -- --headless
```

图像写入 `target/xtask/window.png`。

## 本地验证

从仓库根目录运行常规检查。

```sh
cargo xtask verify
```

`doctor` 检查 `rustc` 1.100.1 稳定版、`rustlib` 中用于 Linux 和 Windows 交叉目标检查的标准库（`x86_64-unknown-linux-musl` 和 `x86_64-pc-windows-msvc`），以及 `cargo-deny`。缺少必需项时，它会打印安装命令，由开发者自行安装。

`doctor` 通过后，`verify` 会检查格式（`fmt --check`）、检查工作区风格（`style`）、运行宿主平台的 Clippy（`lint`）和面向 Linux 与 Windows 的交叉目标 Clippy（`targets`）、并行运行工作区测试（`test`，含像素快照），并检查依赖方向和安全公告（`deps`）、文档与双语 README 一致性（`docs`）。各项检查的失败结果会汇总报告。Windows 和 Linux 原生移植分别安排在 M14 和 M15。[ADR-0058](docs/adr/0058-local-cross-target-gates-and-parallel-verification.md) · [路线图](docs/roadmap.md)

可单独运行 `cargo xtask fmt [--check]`、`cargo xtask style`、`cargo xtask lint`、`cargo xtask targets`、`cargo xtask test`、`cargo xtask deps` 和 `cargo xtask doctor`。使用全局选项 `--json` 时，标准输出仅包含 JSON 报告。每次运行都会覆盖 `target/xtask/report.json`，子进程日志也保存在同一目录。各检查项报告 `name`、`status`（`pass`、`fail` 或 `error`）、`duration_ms`、`failure_summary` 和 `artifacts`（相对于仓库根目录的路径）。退出码 `0` 表示成功，`1` 表示检查失败，`2` 表示缺少必需项、参数无效或 xtask 发生错误。

`cargo xtask verify --full` 还会运行基准测试，测量原生窗口的延迟和空闲 CPU 占用，并与本机性能基线比较。运行时需要可见的 macOS 桌面会话，空闲测量期间请保持鼠标静止。缺少基线时检查会失败，记录基线前须经人工确认。[性能测试规范](docs/conventions/testing-performance.md)

框架术语见[术语表](GLOSSARY.md)。

采用 MIT 或 Apache-2.0 许可证。版权归 The oxiview Authors 所有。
