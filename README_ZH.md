# oxiview

[English](README.md) | **简体中文**

**oxiview 是面向原生桌面应用的 Rust 自绘 UI 框架，支持 GPU 加速。**

桌面应用直接绘制界面，无需 WebView。网站的组件与示例目录（`website/`）、Widget Gallery 和 Luminous Precision 也可构建为 WebGPU 版本。

> **1.0 的目标**是用同一套 Rust 代码构建 **macOS、Windows 和 Linux** 原生应用。`M10` 及此前的里程碑均已完成，涵盖 macOS 与无窗口后端、GPU 和 CPU 渲染、响应式视图、控件、动效、多窗口服务及图层合成。Windows x64 后端正在进行原生验证（`M14`）。根据[路线图](docs/roadmap.md)，Linux 原生窗口支持计划在 `M15` 实现。

![oxiview Linear Precision 界面展示](docs/assets/ui-showcase.png)

运行 **Linear Precision** 设计与组件工坊，体验 24 个交互式组件示例。工坊支持中英文（`EN` / `中文`）和浅色、深色主题切换，并提供可直接复制的 Rust 与 `.oxi` 代码片段。

```sh
cargo run --release -p oxiview-ui-design
cargo run --release -p oxiview-ui-design -- --headless
```

[Linear Precision 设计规范](docs/conventions/ui-design.md) · [设计与组件工坊](examples/oxiview-ui-design/README.md) · [架构与上下文映射](docs/architecture.md) · [里程碑路线图](docs/roadmap.md)

## 为什么选择 oxiview？

- **100% 纯 Rust 自绘原生像素**：仅向操作系统申请原生窗口表面，从字形排版、贝塞尔路径、渐变、模糊滤镜到控件与浮层均通过统一的 `Scene` 协议由 Rust 自绘完成——不依赖浏览器内核、DOM 或系统原生控件封装。
- **接近零的空闲 CPU 与真实 120 Hz 帧调度**：严格的**按需渲染**策略仅在状态失效、输入到达或动画运行时生成帧——静置时进程 CPU 仅 **0.008%**（`0` 提交帧、`0` 显示链路唤醒），120 Hz Retina 屏幕下连续动画稳定在 **119.6 FPS**，窗口输入至提交延迟 P95 仅 **4.31 ms**。
- **保留式节点树 + 细粒度 Signal 响应式**：组件函数仅在挂载时执行一次；`Signal`、`Memo` 与 `effect` 绑定直接向 Arena 存储的 `UiTree` 节点推送局部样式、文本、变换与结构协调更新，无需虚拟 DOM diff 或整树重复执行。
- **纯 Rust 优先，可选 `.oxi` 声明式语法糖**：既可使用纯 Rust Builder 编写全部视图，也可按需选用行内 `view!` 或预编译 `.oxi` 模块，配合编译期 `@role` 主题令牌校验、专用格式化工具、独立 `oxiview-lsp` 语言服务器及 [Neovim / LazyVim 插件](editors/oxi.nvim/README.md)。
- **无窗口确定性验证体系**：所有窗口、键盘快捷键、中文内联输入法预编辑（Preedit）及弹簧动画均可在虚拟时钟驱动下运行于 `HeadlessPlatform` + `vello_cpu` 后端——无需弹窗即可完成像素快照回归、CPU/GPU 一致性验证，以及自动化 WCAG/APCA 对比度与缺字审计。

## 当前核心能力

### 图形渲染、桌面排版与物理动效

- **GPU + CPU 双后端 Scene 引擎**：基于 `wgpu` + `vello_gpu` 呈现，内置针对圆角矩形、细边框与阴影的解析式 **SDF 快速路径**；支持线性、径向与扫描渐变、图层混合模式、虚线与弧长裁剪路径描边、离屏 `LayerBlur` 与圆角背景毛玻璃 `BackdropBlur`，以及 `ImageFit` 图像裁剪缩放、圆角遮罩与 Alpha 着色——并配备确定性的 `vello_cpu` 软件光栅化后端。（[渲染器与字形图集](docs/adr/0038-vello-gpu-and-glyph-atlas.md)）
- **混合式桌面级文本排版**：基于 `parley` + `harfrust` + `skrifa` + `swash` 构建，兼顾按显示缩放比例栅格化的小字号字形图集（Glyph atlas）与大字号 GPU 矢量轮廓渲染；支持笔画加黑补偿、OpenType `tnum` 等宽数字、COLRv1 彩色字形、中日韩与双向混排、引擎级省略号截断与多行限高、行内嵌入子视图（`rich_text_inlines`），以及支持拖选复制的只读 `Text` / `RichText`。
- **可中断物理动效与 FLIP 布局过渡**：支持飞行途中改向并完整保留当前速度的物理弹簧、三次贝塞尔缓动、并行/串行/错峰编排的 `Timeline` 时间轴、声明式主题状态过渡、基于共享 `layout_id` 的自动 **FLIP** 布局动画、无需重排的保留式变换与不透明度更新，并自动遵循系统「减弱动态效果」偏好。（[保留树动效采样](docs/adr/0050-sample-motion-in-the-retained-tree.md)）

### Linear Precision 设计体系与 20+ 官方控件

- **默认设计语言与主题引擎**：内置浅色与深色 `LinearPalette`（27 个通过对比度审计的语义色角色、基于 4 pt 栅格的 12 档光学字阶、26 个内置矢量图标与 SVG 路径解析器）、正交状态变体（悬停、按下、独立键盘焦点环、选中、禁用、忙碌及分组状态传播），并支持开发期 `theme.toml` 热重载。
- **通用与数据展示**：`Button`（主按钮、次按钮、危险操作及加载态旋转指示器）、`Icon`、`FilterChip`、`keycap`、`Progress`、`ImageView`，以及可选择复制的 `Text` / `RichText`。
- **数据录入与内联输入法（IME）**：基于经模糊测试锤炼的 Unicode 编辑核心构建的 `TextField`（字素簇光标、中文内联预编辑与候选窗精确定位、撤销/重做）、`Toggle`（开关与复选框）、`Select` 下拉选择与 `Slider` 滑动条。（[文本提交与预编辑](docs/adr/0042-publish-committed-editor-text.md)）
- **布局、滚动区域与十万行虚拟集合**：增量 Taffy `Flex` / `Grid` / `Block` 布局、支持指针捕获拖拽与键盘微调的 `SplitPane` 分割面板、自管理尺寸同步的 `ScrollArea` 与 `Scrollbar`、带平滑滑块的 `Segmented` 与 `Tabs`，以及在 **100,000+ 行**规模下仍保持约 119 FPS（Apple 卡顿率仅 `0.83 ms/s`）的 `VirtualList` 与 `VirtualTable`（支持行内展开、列排序/调宽与矩形选区 TSV 复制）。（[响应式控件与滚动区域](docs/adr/0057-typed-semantics-reactive-controls-and-scroll-area.md)）
- **窗口级浮层与效率套件**：`CommandPalette` 命令面板（`⌘K` / `Ctrl+K`）、`Dialog` 模态对话框（遮罩与模态焦点栈锁定）、`DropdownMenu`、`ContextMenu`、`Tooltip`（同帧视口碰撞自动翻转与平移）及 `ToastHost` / `ToastQueue` 消息通知。（[窗口浮层平面与模态焦点栈](docs/adr/0056-window-overlay-plane-and-modal-focus-stack.md)）

### 多窗口桌面运行时与架构护栏

- **多窗口与原生桌面能力**：应用统一通过 `oxiview` 公开门面（`ManagedWindow` 与 `WindowHost`）接入，支持每窗口独立窗口线程（默认）或共享窗口线程模式（直接共享 `Rc` 状态）；提供每窗口原生菜单、打开/保存文件面板与表单页（Sheet）、跨窗口与跨应用的文本/PNG 剪贴板、文件与文本拖放、自定义标题栏、原生窗口材质，以及按焦点上下文分层的 `Keymap` + `Action` 派发机制。（[公开门面设计](docs/adr/0055-public-facade-and-managed-window-host.md)）
- **严格的整洁架构与零 Panic 边界**：[`xtask/layers.toml`](xtask/layers.toml) 强制校验同心圆依赖环（[ADR-0060](docs/adr/0060-clean-architecture-invariants-and-pure-domain-gates.md)），确保纯领域包（`base`、`reactive`、`scene`、`layout`、`style`、`core`、`widgets`）在生产路径中绝不触碰环境时钟、文件系统、网络或线程创建；库代码全面禁止 `unwrap`、`expect` 与 `panic!`，并将 `unsafe` 严格隔离在平台与 GPU 适配器边界内（[安全与错误处理规范](docs/conventions/unsafe-panic-errors.md)）。

## 快速上手

通过 `oxiview` 门面即可用纯 Rust 启动响应式原生桌面窗口——将 `Signal<String>` 直接绑定到 `TextField`、动态 `Text` 与 `Button`，状态变更时无需重新运行组件闭包：

```rust
use std::time::Duration;
use oxiview::style::linear::{LinearPalette, TypeRole};
use oxiview::style::{Edges, LayoutPatch, Length::Points, StylePatch};
use oxiview::text::linear_text_style;
use oxiview::{Button, Size, TextField, WindowAttributes, node, run_view, signal, text};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let attrs = WindowAttributes {
        title: "Hello oxiview".into(),
        logical_size: Size::new(480.0, 260.0),
        resize_timeout: Duration::from_millis(250),
    };

    run_view(attrs, |_ctx, _tree| {
        let name = signal(String::from("Rustacean"))
            .map_err(|error| oxiview::window::Error::Application(error.to_string()))?;
        let palette = LinearPalette::light();
        let body = linear_text_style(TypeRole::BodyMd, palette.text_primary);
        let label = linear_text_style(TypeRole::LabelLg, palette.text_primary);

        let input = TextField::new("Rustacean")
            .with_placeholder("Workspace name")
            .bound_view("Workspace", body.clone(), name.clone());
        let greeting = text("", body)
            .bind_text(move || Ok(format!("Hello, {}!", name.get()?)));
        let reset = Button::default().primary_view("Reset", label, move || {
            let _ = name.set("Rustacean".into());
        });

        Ok(node()
            .style_patch(StylePatch::layout(
                LayoutPatch::column(Points(12.0)).padding(Edges::all(Points(24.0))),
            ))
            .children([input, greeting, reset]))
    })?;
    Ok(())
}
```

当视图层级较深时，也可选用 `view!`、`oxi_view!` 或 `.oxi` 模块声明静态结构，编译期会直接展开为完全相同的零额外开销 Rust Builder（[`.oxi` 风格指南](docs/conventions/oxi-style-guide.md)）：

```rust
use oxiview::{Signal, View, show, view};

pub fn inspector_card(header: View, expanded: Signal<bool>, details: fn() -> View) -> View {
    view! {
        <Node theme_type="elevated">
            {header}
            {show(move || expanded.get(), move || Ok(details()))}
        </Node>
    }
}
```

## 交互式示例应用

所有示例既可在 macOS（Metal GPU）上启动原生交互窗口，也可通过 `--headless` 在任意环境中执行确定性 CPU 渲染与事件回放：

| 示例包 | 核心演示内容 | 说明文档 |
| --- | --- | --- |
| `oxiview-ui-design` | Linear Precision 设计与组件工坊，支持中英文和浅色、深色主题，提供 24 个交互式组件示例、桌面工作流示例及 Rust 与 `.oxi` 代码片段 | [说明](examples/oxiview-ui-design/README.md) |
| `desktop-workbench` | 多窗口项目工作台（独立窗口线程 vs. 共享窗口线程）、原生菜单、文件选择面板、文本/PNG 剪贴板、拖放、标题栏与窗口材质 | [说明](examples/desktop-workbench/README.md) · [M9](docs/plans/m9-multiple-windows-and-desktop-services.md#acceptance-record) |
| `log-viewer-oxi` | **Oxiview Logs** —— 100,000 行虚拟列表与可排序/调宽表格、行内展开、矩形选区 TSV 复制、中文 IME 筛选及实时文件追踪（`Follow`） | [说明](examples/log-viewer-oxi/README.md) · [M7](docs/plans/m7-widgets-and-scrolling.md#acceptance-record) |
| `markdown-editor-oxi` | 双栏多语言 Markdown 编辑器，支持中文内联 IME、撤销/重做、查找替换，以及纯自绘表格、图片、Mermaid 图表与 LaTeX 公式实时预览 | [说明](examples/markdown-editor-oxi/README.md) · [M6](docs/plans/m6-text-editing-and-markdown.md#acceptance-record) |
| `motion-lab` | 可中断物理弹簧拖拽、飞行途中重设目标与速度衔接、缓动曲线对比、多轨时间轴、保留式变换与减弱动效验证 | [说明](examples/motion-lab/README.md) · [M8](docs/plans/m8-interruptible-animation.md#acceptance-record) |
| `widget-gallery` | 紧凑型 Linear Precision 基础控件参考：响应式表单校验、忙碌状态、浅色/深色切换与纯键盘操作虚拟列表 | [说明](examples/widget-gallery/README.md) |
| `snake` / `snake-oxi` / `snake-m5-oxi` | 分别以纯 Rust Builder 与预编译 `.oxi` 模块实现的贪吃蛇，演示分层 `Keymap` 焦点上下文、持久化快捷键录制及 `--debug-overlay` 帧诊断浮层 | [贪吃蛇](examples/snake/README.md) · [.oxi 版](examples/snake-oxi/README.md) · [M5 版](examples/snake-m5-oxi/README.md) · [M3](docs/plans/m3-reactivity-and-components.md#acceptance-record) · [M4](docs/plans/m4-text-and-snake.md#acceptance-record) · [M5 记录](docs/plans/m5-focus-keyboard-and-themes.md#acceptance-record) |
| `animation-fps` / `window` | 120 Hz Metal 实际上屏帧率与 FIFO 帧节奏探针、指针输入至显示延迟测量，以及增量 Flex/Grid 布局与指针捕获实验室 | [帧率探针](examples/animation-fps/README.md) · [窗口实验室](examples/window/README.md) · [M1](docs/plans/m1-first-window.md) · [M2](docs/plans/m2-node-tree-and-layout.md#execution-record) |

```sh
# 启动交互式原生桌面应用（需 macOS 14+ 与 Metal GPU）
cargo run --release -p oxiview-ui-design
cargo run --release -p desktop-workbench
cargo run --release -p log-viewer-oxi
cargo run --release -p markdown-editor-oxi
cargo run --release -p motion-lab

# 无窗口确定性回放与验证（无需桌面会话）
cargo run --release -p oxiview-ui-design -- --headless
cargo run --release -p desktop-workbench -- --headless
cargo run --release -p log-viewer-oxi -- --headless --json
cargo run --release -p markdown-editor-oxi -- --headless --json
```

## 实测性能表现

### Metal 自适应玻璃性能

在 Apple M2 Pro 上以 1920 × 1200 渲染，**单层耗时 0.567 ms，双层耗时 0.750 ms**。每层玻璃大小为 480 × 240 pt，按 2× 缩放，模糊参数 σ = 16 pt。每层都对运动背景和下方已绘制的玻璃再次模糊。

| 重叠层数 | oxiview 自适应高斯 P50 | Skia Ganesh P50 | 相比 Skia 耗时降低 |
| ---: | ---: | ---: | ---: |
| 1 | 0.567 ms | 0.691 ms | 18.0% |
| 2 | 0.750 ms | 0.920 ms | 18.5% |
| 4 | 0.972 ms | 1.493 ms | 34.9% |
| 8 | 1.488 ms | 2.550 ms | 41.6% |
| 16 | 3.260 ms | 6.065 ms | 46.3% |

离屏耗时包含等待 GPU 完成的时间，不含屏幕呈现。每项均在同一台机器上运行六轮，每轮 80 帧，取各轮 P50 的中位数。自适应模式使用近似滤波，对符合条件的纯色背景采用解析抗锯齿。默认仍为严格高斯模式。[完整报告、P95 与画质对比](docs/performance/glass.md)

### 历次桌面性能测试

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

[完整性能历史](docs/performance/history.md) · [性能测量与更新规范](docs/conventions/testing-performance.md) · [FIFO 帧就绪调度](docs/adr/0036-fifo-drawable-readiness.md) · [M1 原生延迟验收门禁](docs/adr/0026-m1-native-latency-gates.md)

在同一台显示器上复现 120 Hz 连续动画测量：

```sh
cargo run --release -p animation-fps -- --objects 128 --measure 5 --json
cargo run --release -p animation-fps -- --objects 128 --measure 5 --fullscreen --json
```

## 跨端支持状态与 1.0 路线图

`oxiview` 的 **1.0 正式版目标**是成为覆盖 **macOS、Windows、Linux 三大原生桌面平台**的完整自绘 **Rust 原生 UI 框架**——上层共享同一套纯领域核心、官方控件集、主题系统与 `wgpu` / `vello` 渲染管线，底层直接对接各操作系统的原生窗口、输入法、无障碍与 GPU 呈现接口。

| 平台 / 后端 | 当前状态 | 原生技术栈与覆盖范围 |
| --- | --- | --- |
| **macOS**（`14+`） | **已完成至 `M10`** | AppKit + Metal（`wgpu`）、120 Hz 显示同步、多窗口、内联输入法、原生菜单、文件面板与窗口附属对话框（Sheet）、剪贴板、拖放、窗口材质、合成图层、外部 GPU 纹理及原生子视图 |
| **无窗口后端**（macOS / Windows / Linux） | **已完成至 `M10`** | `HeadlessPlatform` + `vello_cpu`、虚拟时钟、确定性输入与输入法回放、像素快照、对比度与字形检查、图层合成回放 |
| **Windows x64** | **验证中（`M14`）** | Win32 后端优先使用 DX12 呈现，支持 CPU 回退、Per-Monitor V2 和 IMM32。在 Windows 10 或 11 上运行 `cargo run -p window-lab`。设置 `OXIVIEW_FORCE_CPU=1` 可测试 GDI 呈现。原生验证仍在进行，TSF 和无障碍支持尚未完成。 |
| **Linux** | **规划中（`M15`）** | Wayland 优先 + X11 兼容、Vulkan（`wgpu`）、输入法、无障碍；打包分发见 `M13`（当前每次验证均强制执行 `x86_64-unknown-linux-musl` Clippy 检查） |

通往 **1.0 正式版**的后续里程碑（详见[完整路线图](docs/roadmap.md)）：

- **M11 —— 开发者工具**：实时节点检查器（Inspector）、响应式 `Signal` 依赖图、代码热补丁与事件录制/回放。
- **M12 —— 无障碍支持**：基于官方控件已发布的强类型 `NodeSemantics` 契约，通过 AccessKit 接入系统级屏幕阅读器与辅助功能。
- **设计系统收尾**：在 M12 之后完成 Linear Precision 设计指南剩余页面及标准、扩展组件的剩余交付波次，验收包含 macOS 屏幕阅读器检查。（[交付计划](docs/plans/native-design-system-and-component-libraries.md)）
- **M7 原生滚动后续工作**：在 M14 之前，让原生 10 万行列表达到稳定 120 FPS，并将 Apple 平均卡顿时间降至 ≤ 1.2 ms/s。（[后续工作](docs/plans/m7-widgets-and-scrolling.md#native-scrolling-follow-up)）
- **M14 —— Windows 原生后端**：Win32 + Direct3D 12 后端，含完整无障碍支持。（[本地交叉目标门禁](docs/adr/0058-local-cross-target-gates-and-parallel-verification.md)）
- **M15 —— Linux 原生后端**：Wayland 优先的后端，含完整无障碍支持与全平台矩阵。
- **M13 —— 打包与分发**：两个移植完成后，统一为 macOS、Windows、Linux 提供原生应用打包、代码签名、自动更新与完整应用生命周期管理。（[移植后再分发](docs/adr/0069-distribution-after-native-ports.md)）

## 开发与本地验证

工作区工具链固定为 **Rust `1.100.1` 稳定版**（2024 Edition）。在仓库根目录运行全套本地工程门禁：

```sh
cargo xtask verify
```

`doctor` 会检查 `rustc 1.100.1`、Linux（`x86_64-unknown-linux-musl`）与 Windows（`x86_64-pc-windows-msvc`）交叉目标标准库及 `cargo-deny`（缺失时仅打印安装命令，绝不自动修改本机环境）。通过后，`verify` 依次执行格式检查（`fmt --check`）、整洁架构与 `.oxi` 风格门禁（`style`）、宿主 Clippy（`lint`）、Linux 与 Windows 交叉目标 Clippy（`targets`）、并行测试与像素快照/对比度/缺字审计（`test`）、依赖方向与安全公告审计（`deps`），以及文档相对链接与中英双语 README 对齐检查（`docs`）。运行 `cargo xtask verify --full` 还会额外执行原生窗口延迟与空闲 CPU 基线对比。

[术语表](GLOSSARY.md) · [ADR 索引](docs/adr/README.md) · [Rust 风格指南](docs/conventions/style-guide.md)

采用 MIT 或 Apache-2.0 双许可证授权。版权归 The oxiview Authors 所有。
