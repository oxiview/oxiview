//! Copyable bilingual Rust excerpts for the five Developer Tools pages.
use crate::{catalog::DevTool, i18n::Locale};

pub(crate) fn source(page: DevTool, l: Locale) -> &'static str {
    macro_rules! excerpt {
        ($en:literal, $zh:literal, $code:literal) => {
            l.tr(
                concat!("// ", $en, "\n", $code),
                concat!("// ", $zh, "\n", $code),
            )
        };
    }
    match page {
        DevTool::Inspector => excerpt!(
            "Enable the in-process Inspector window and highlight any retained node.",
            "启用进程内检查器窗口，并按需高亮任意保留节点。",
            r#"let options = AppRunOptions::new()
    .with_devtools(DevtoolsOptions::new().open_on_start(false));
let snapshot = tree.inspect(InspectOptions::default());
tree.set_inspector_highlight(Some(
    InspectHighlight::new(target_id).with_label("card"),
));"#
        ),
        DevTool::SignalGraph => excerpt!(
            "Label signals, memos, and effects, then snapshot the graph and trigger trace.",
            "为信号、派生值与副作用设置标签，随后采样依赖图与触发追踪。",
            r#"let count = signal(3)?;
count.set_label("demo.count")?;
let doubled = memo(move || Ok(count.get()? * 2))?;
doubled.set_label("demo.doubled")?;
oxiview::reactive::set_trigger_trace(Some(64))?;
let graph = oxiview::reactive::graph_snapshot()?;
let trace = oxiview::reactive::take_trigger_trace()?;"#
        ),
        DevTool::Performance => excerpt!(
            "Record monotonic per-frame stages and export Chrome / Perfetto trace JSON.",
            "按单调时钟记录逐帧阶段耗时，并导出 Chrome / Perfetto 追踪 JSON。",
            r#"let options = AppRunOptions::new().with_frame_profiling(true);
oxiview::window::set_frame_profiling(Some(120));
let frames = oxiview::window::frame_profiles();
let triggers = oxiview::reactive::take_trigger_trace()?;
let json = oxiview::devtools::trace::chrome_trace_json(&frames, &triggers);"#
        ),
        DevTool::Recording => excerpt!(
            "Capture .oxirec.json events and replay them headlessly for SceneDigest parity.",
            "录制 .oxirec.json 事件流，并在无头环境中回放以校验场景摘要一致。",
            r#"let mut recorder = EventRecorder::started(id, size, 1.0, prefs);
recorder.observe(&event, now);
let json = recorder.stop().to_json()?;
let parsed = EventRecording::from_json(&json)?;
let report = oxiview::devtools::replay_headless(&parsed, |_| build_window())?;"#
        ),
        DevTool::HotPatching => excerpt!(
            "Preserve host-owned signals across view remounts; run with ~/.cargo/bin/dx serve --hotpatch.",
            "在视图热重载期间保留宿主信号状态；使用 ~/.cargo/bin/dx serve --hotpatch 运行。",
            r#"// Launch with Cargo-installed dx: ~/.cargo/bin/dx serve --hotpatch -p my-app --features hot-patch
let window = AppWindow::hot_hosted(attrs, |ctx, tree| {
    let state = AppState::new()?; // Host-owned signals survive view remounts.
    Ok((AppHost::new(state), move |host, _tree| {
        oxiview::hot::hot_call(|| build_view(host.state))
    }))
});"#
        ),
    }
}
