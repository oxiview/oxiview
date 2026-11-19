# oxiview

[English](https://crates.io/crates/oxiview/0.0.0-pre-alpha-9bb5043) | **简体中文**

oxiview 是用 Rust 编写的原生桌面自绘 UI 框架。这个实验版本提供保留式节点、类型化样式、响应式组件、字体渲染和可选的预编译 `.oxi` 源文件。原生窗口后端运行于支持 Metal 的 macOS 14 及以上版本，也提供无窗口后端和 CPU 渲染。

```toml
[dependencies]
oxiview = { version = "=0.0.0-pre-alpha-9bb5043", features = ["unstable-desktop"] }
```

```rust
use oxiview::{core::View, style::Style, view};

fn panel() -> View {
    view! { <Node style={Style::default()} /> }
}
```

启用 `unstable-desktop` 即可使用实验 API。`oxiview::oxi_module!("src/ui.oxi");` 导入具名模块，`oxiview::oxi_view!("src/panel.oxi")` 嵌入视图片段。两者都在编译期生成 Rust Builder 调用。配套语言服务器可用 `cargo install --locked oxiview-lsp --version 0.0.0-pre-alpha-2fa768d` 安装。

框架组件基于源码提交 `2fa768d`，本次 README 更新对应仓库提交 `9bb5043`。

## 性能

<!-- oxiview-perf:start -->

**测试环境** · Apple M2 Pro (Mac14,10) · 32 GiB · macOS 27.2 · Rust 1.97.0 · 120 Hz Retina (2×)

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

[完整性能历史与原始样本](https://docs.rs/crate/oxiview/0.0.0-pre-alpha-9bb5043/source/docs/performance/history.md) · [测量协议](https://docs.rs/crate/oxiview/0.0.0-pre-alpha-9bb5043/source/docs/conventions/testing-performance.md)
