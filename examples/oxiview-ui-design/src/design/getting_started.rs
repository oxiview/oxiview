//! Step-by-step installation, Cargo setup, pure-Rust and `.oxi` starter guide.

use crate::{app::Studio, catalog::Page, highlight, i18n::Locale, ui::*};
use oxiview::{Icon, IconName, IconTone, View};

const CARGO_TOML: &str = r#"[package]
name = "my-desktop-app"
version = "0.1.0"
edition = "2024"
rust-version = "1.100.1"

[dependencies]
oxiview = { version = "0.0.1-alpha.2", features = [
    "extra",
    "gpu",
] }

# Optional: compile-time theme token registration for .oxi modules
[build-dependencies]
oxiview-macros = "0.0.1-alpha.2""#;

const MAIN_RS: &str = r#"use oxiview::style::linear::{LinearPalette, TypeRole};
use oxiview::style::{Edges, LayoutPatch, Length::Points, StylePatch};
use oxiview::text::linear_text_style;
use oxiview::{Button, Size, TextField, WindowAttributes, node, run_view, signal, text};
use std::time::Duration;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let attrs = WindowAttributes {
        title: "My Linear Precision App".into(),
        logical_size: Size::new(720.0, 480.0),
        resize_timeout: Duration::from_millis(250),
    };
    run_view(attrs, |_ctx, _tree| {
        let name = signal(String::from("studio")).map_err(oxiview::ui_error)?;
        let palette = LinearPalette::light();
        let body = linear_text_style(TypeRole::BodyMd, palette.text_primary);
        let label = linear_text_style(TypeRole::LabelLg, palette.text_primary);

        let input = TextField::new("studio")
            .with_placeholder("Workspace name")
            .bound_view("Workspace", body.clone(), name.clone());
        let greeting = text("", body).bind_text(move || Ok(format!("Hello, {}!", name.get()?)));
        let reset = Button::default().primary_view("Reset", label, move || {
            let _ = name.set("studio".into());
        });

        Ok(node()
            .style_patch(StylePatch::layout(
                LayoutPatch::column(Points(12.0)).padding(Edges::all(Points(24.0))),
            ))
            .children([input, greeting, reset]))
    })?;
    Ok(())
}"#;

const OXI_SETUP: &str = r#"// --- build.rs ---
fn main() -> Result<(), Box<dyn std::error::Error>> {
    oxiview_macros::prepare_oxi_theme!("src/theme.toml")?;
    Ok(())
}

// --- src/card.oxi ---
use crate::roles::ELEVATED;
use oxiview::View;
use oxiview::style::{Edges, LayoutPatch, Length::Points, StylePatch};

pub(crate) view workspace_card(header: View, actions: View) {
    <Node theme_type={ELEVATED} style_patch={card_patch()}>
        {header}
        {actions}
    </Node>
}

fn card_patch() -> StylePatch {
    StylePatch::layout(LayoutPatch::column(Points(12.0)).padding(Edges::all(Points(20.0))))
}

// --- src/main.rs ---
oxiview_macros::oxi_theme!("src/theme.toml");
oxiview::oxi_module!("src/card.oxi");"#;

const CLI_COMMANDS: &str = r#"# Launch your native macOS / Windows / Linux window
cargo run -p oxiview-ui-design

# Run deterministic window-free input & glyph verification
cargo run -p oxiview-ui-design -- --headless

# Export offscreen review screenshots without opening a desktop window
cargo run -p oxiview-ui-design -- --render target/ui-review"#;

pub(super) fn page(s: &Studio, l: Locale) -> Ui {
    let dark = s.appearance.get().map_err(err)? == 1;
    let intro = title(
        l.tr("Get Started", "快速上手"),
        l.tr(
            "Install oxiview, configure native Cargo features, and launch your first pure-Rust or .oxi desktop window.",
            "了解环境要求、Cargo 特性配置，在几分钟内启动第一个纯 Rust 或 .oxi 原生桌面窗口。",
        ),
    );
    let prereqs = panel()
        .child(
            row(8.)
                .child(Icon::new(IconName::Info).size(18.).tone(IconTone::Accent).view())
                .child(badge(l.tr("Step 1", "步骤 1")))
                .child(heading(l.tr("System Requirements & Cargo Setup", "环境要求与 Cargo 依赖配置"))),
        )
        .child(note(l.tr(
            "oxiview targets native macOS, Windows and Linux desktops directly via wgpu — no WebView, HTML/CSS or WASM runtime. Use Rust 1.100.1 stable and edition 2024, enabling only the widget features your binary needs.",
            "oxiview 基于 wgpu 自绘直出 macOS、Windows 与 Linux 原生桌面窗口，不依赖 WebView、HTML/CSS 或浏览器运行时。要求 Rust 1.100.1 stable（edition 2024），按需开启组件 Cargo feature。",
        )))
        .child(code_card(s, l, CARGO_TOML, "Cargo.toml", dark));

    let rust_step = panel()
        .child(
            row(8.)
                .child(Icon::new(IconName::Sparkles).size(18.).tone(IconTone::Accent).view())
                .child(badge(l.tr("Step 2", "步骤 2")))
                .child(heading(l.tr("Launch a Minimal Pure-Rust Window", "用纯 Rust 启动第一个响应式窗口"))),
        )
        .child(note(l.tr(
            "Pure Rust builders and reactive Signals are the primary API. Bind state directly to retained controls without virtual-DOM diffing.",
            "纯 Rust Builder 与细粒度响应式 Signal 是首选主 API。状态变更直接驱动保留态节点局部更新，无需全树重渲染。",
        )))
        .child(code_card(s, l, MAIN_RS, "src/main.rs", dark));

    let oxi_step = panel()
        .child(
            row(8.)
                .child(Icon::new(IconName::File).size(18.).tone(IconTone::Accent).view())
                .child(badge(l.tr("Step 3", "步骤 3")))
                .child(heading(l.tr("Optional: Author Static Topology with .oxi", "可选：使用 .oxi 声明静态布局与主题绑定"))),
        )
        .child(note(l.tr(
            "Pair stateful Rust control handles with compile-time checked .oxi layout files and typed theme tokens via oxiview-macros.",
            "通过 oxiview-macros 在编译期校验 theme.toml 与 .oxi 模板：由 Rust 构造带状态控件句柄，由 .oxi 清晰声明视图层级。",
        )))
        .child(code_card(s, l, OXI_SETUP, ".oxi setup", dark));

    let verify_step = verify_panel(s, l, dark);

    Ok(col(18.).children([intro, prereqs, rust_step, oxi_step, verify_step]))
}

fn verify_panel(s: &Studio, l: Locale, dark: bool) -> View {
    let to_components = s.clone();
    let to_patterns = s.clone();
    panel()
        .child(
            row(8.)
                .child(Icon::new(IconName::Command).size(18.).tone(IconTone::Accent).view())
                .child(badge(l.tr("Step 4", "步骤 4")))
                .child(heading(l.tr("Run & Headless Verification", "运行程序与无头确定性测试"))),
        )
        .child(note(l.tr(
            "Every oxiview window can also run deterministically on the CPU renderer for CI-free local snapshot, glyph and input verification.",
            "同一套窗口代码既可启动 GPU 原生窗口，也可在无窗口模式下执行确定性输入回放、字形完整性检查与离屏截图导出。",
        )))
        .child(code_card(s, l, CLI_COMMANDS, "CLI commands", dark))
        .child(
            row(10.)
                .child(primary(l.tr("Explore 24 Components", "浏览 24 个内置组件"), move || {
                    to_components.go(Page::Overview);
                }))
                .child(button(l.tr("Inspect Workflow Patterns", "查看桌面交互范式"), move || {
                    to_patterns.go(Page::Pattern(0));
                })),
        )
}

fn code_card(s: &Studio, l: Locale, source: &'static str, name: &'static str, dark: bool) -> View {
    let copy = s.clone();
    let copy_label = l.tr("Copy", "复制");
    let receipt = match l {
        Locale::En => format!("Copied {name}"),
        Locale::Zh => format!("已复制 {name}"),
    };
    col(8.)
        .child(
            row(8.)
                .child(badge(name))
                .child(oxiview::node().grow())
                .child(action(
                    row(6.)
                        .pad(4., 9.)
                        .border()
                        .theme_type("card")
                        .child(Icon::new(IconName::Copy).size(13.).view())
                        .child(label(copy_label, TypeRole::CaptionXs)),
                    &format!("Copy {name}"),
                    move || copy.copy(source, receipt.clone()),
                )),
        )
        .child(highlight::code_block(source, name, dark))
}
