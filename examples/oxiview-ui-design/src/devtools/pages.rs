//! Bilingual retained controls and interactive panels for the five Developer Tools pages.
use super::{Action, DemoState, Session, snippets};
use crate::{app::Studio, catalog::DevTool, highlight, ui::*};
use oxiview::{
    View,
    style::{Alignment, LayoutPatch},
};

pub(super) fn document(s: &Studio, route: DevTool, session: &Session) -> Ui {
    let l = session.locale;
    let subtitle = match route {
        DevTool::Inspector => l.tr(
            "Inspect committed retained nodes, box-model geometry, and top-most highlight overlays.",
            "以只读方式检查保留节点树、盒模型几何尺寸与顶层高亮遮罩。",
        ),
        DevTool::SignalGraph => l.tr(
            "Label signals, memos, and effects to inspect live dependencies and trigger traces.",
            "为信号、派生值与副作用标注名称，实时观测依赖关系与触发轨迹。",
        ),
        DevTool::Performance => l.tr(
            "Measure ordered per-frame stages on the monotonic clock and preview Chrome Trace JSON.",
            "基于单调时钟统计每帧各阶段耗时，并即时预览 Chrome 追踪 JSON。",
        ),
        DevTool::Recording => l.tr(
            "Capture versioned .oxirec.json events and verify deterministic headless replay digests.",
            "录制带版本号的 .oxirec.json 事件流，并验证无头确定性回放的场景摘要。",
        ),
        DevTool::HotPatching => l.tr(
            "Compare state-preserving child-scope remounts against full window recovery rebuilds.",
            "对比保留宿主状态的子作用域热重载与构建失败时的窗口重建恢复契约。",
        ),
    };
    let body = match &session.demo {
        DemoState::Inspector(state) => inspector_panel(session, state),
        DemoState::SignalGraph(_) => signal_graph_panel(session),
        DemoState::Performance(_) => performance_panel(session),
        DemoState::Recording(_) => recording_panel(session),
        DemoState::HotPatching(_) => hot_patch_panel(session),
    };
    let heading = title(route.title(l), subtitle);
    let code = highlight::example(s, l, "Rust", snippets::source(route, l));
    Ok(col(16.).child(heading).child(body).child(code))
}

impl Session {
    fn button(&self, title: &str, action: Action) -> View {
        let pending = self.action.clone();
        button(title, move || pending.set(Some(action)))
    }

    fn primary(&self, title: &str, action: Action) -> View {
        let pending = self.action.clone();
        primary(title, move || pending.set(Some(action)))
    }

    fn readout(&self) -> View {
        let slot = self.readout.clone();
        label("", TypeRole::TabularSm)
            .theme_type("secondary")
            .on_mount(move |id| slot.set(Some(id)))
    }

    fn detail(&self) -> View {
        let slot = self.detail.clone();
        label("", TypeRole::CodeMd)
            .theme_type("ink")
            .on_mount(move |id| slot.set(Some(id)))
    }
}

fn inspector_panel(session: &Session, state: &super::InspectorDemo) -> View {
    let l = session.locale;
    let target = state.target.clone();
    let sample_card = col(6.)
        .pad(14., 18.)
        .border()
        .theme_type("card")
        .debug_name("inspector-sample-card")
        .on_mount(move |id| target.set(Some(id)))
        .child(
            row(8.)
                .child(heading(l.tr("Target Card", "示例目标卡片")))
                .child(badge("inspector-sample-card")),
        )
        .child(note(l.tr(
            "Padding 14 / 18 pt, 1 pt border, committed bounds read via UiTree::inspect.",
            "内边距 14 / 18 pt、1 pt 边框，通过 UiTree::inspect 读取已提交几何尺寸。",
        )));
    panel()
        .child(sample_card)
        .child(
            wall(8.)
                .child(session.primary(l.tr("Inspect Tree", "检查节点树"), Action::InspectTree))
                .child(session.button(
                    l.tr("Toggle Highlight", "切换高亮遮罩"),
                    Action::ToggleHighlight,
                )),
        )
        .child(session.readout())
        .child(session.detail())
}

fn signal_graph_panel(session: &Session) -> View {
    let l = session.locale;
    panel()
        .child(
            row(8.)
                .child(heading(l.tr("Reactive DAG Sandbox", "响应式依赖图沙盒")))
                .child(badge("demo.count -> demo.product -> demo.observer")),
        )
        .child(note(l.tr(
            "Enable trigger tracing, then bump the labeled signal to observe memo and effect edges.",
            "开启触发追踪后递增带标签的信号，即可查看派生值与副作用的因果链。",
        )))
        .child(
            wall(8.)
                .child(session.button(
                    l.tr("Trace On / Off", "开启 / 关闭追踪"),
                    Action::ToggleTriggerTrace,
                ))
                .child(session.primary(l.tr("Bump Count", "递增计数"), Action::BumpSignal))
                .child(session.button(
                    l.tr("Snapshot Graph", "采样依赖图"),
                    Action::SnapshotGraph,
                )),
        )
        .child(session.readout())
        .child(session.detail())
}

fn performance_panel(session: &Session) -> View {
    let l = session.locale;
    panel()
        .child(
            row(8.)
                .child(heading(l.tr("Frame Stage Profiler", "逐帧阶段剖析器")))
                .child(badge("events / reactive / layout / paint / submit")),
        )
        .child(note(l.tr(
            "Toggle profiling to capture monotonic stage timings, then export Chrome Trace Event JSON.",
            "开启剖析以记录单调时钟下的逐帧阶段耗时，随后生成 Chrome 追踪事件 JSON。",
        )))
        .child(
            wall(8.)
                .child(session.button(
                    l.tr("Toggle Profiling", "开启 / 关闭剖析"),
                    Action::ToggleProfiling,
                ))
                .child(session.primary(
                    l.tr("Capture Sample Frame", "采集示例帧"),
                    Action::CaptureFrame,
                ))
                .child(session.button(
                    l.tr("Export Chrome Trace", "生成 Chrome 追踪"),
                    Action::ExportTrace,
                )),
        )
        .child(session.readout())
        .child(session.detail())
}

fn recording_panel(session: &Session) -> View {
    let l = session.locale;
    panel()
        .child(
            row(8.)
                .child(heading(l.tr("Deterministic Event Recorder", "确定性事件录制器")))
                .child(badge("format_version = 1 / .oxirec.json")),
        )
        .child(note(l.tr(
            "Start recording, trigger a sample interaction, and run replay_headless to verify the digest.",
            "开启录制并触发示例交互，随后运行 replay_headless 校验无头回放场景摘要。",
        )))
        .child(
            wall(8.)
                .child(session.button(
                    l.tr("Start / Stop Recording", "开始 / 停止录制"),
                    Action::ToggleRecording,
                ))
                .child(session.button(
                    l.tr("Record Sample Action", "触发示例交互"),
                    Action::RecordSampleClick,
                ))
                .child(session.primary(
                    l.tr("Verify Headless Replay", "验证无头回放"),
                    Action::VerifyReplay,
                )),
        )
        .child(session.readout())
        .child(session.detail())
}

fn hot_patch_panel(session: &Session) -> View {
    let l = session.locale;
    let preserved = col(4.)
        .grow()
        .pad(12., 14.)
        .border()
        .theme_type("card")
        .child(heading(l.tr("View Remount", "视图热重载")))
        .child(note(l.tr(
            "Replaces only the child view scope. Host-owned signals keep their live values.",
            "仅替换子视图作用域，宿主拥有的信号保持当前值不变。",
        )));
    let rebuild = col(4.)
        .grow()
        .pad(12., 14.)
        .border()
        .theme_type("card")
        .child(heading(l.tr("Window Rebuild", "窗口重建恢复")))
        .child(note(l.tr(
            "If a patched builder fails or panics, the runner rebuilds cleanly with hot_patch.window_rebuilt.",
            "若补丁后的视图构建失败或发生 panic，运行器会通过 hot_patch.window_rebuilt 干净重建。",
        )));
    panel()
        .child(
            row(12.)
                .style_patch(patch(LayoutPatch {
                    align_items: Some(Alignment::Stretch),
                    ..Default::default()
                }))
                .child(preserved)
                .child(rebuild),
        )
        .child(
            wall(8.)
                .child(session.button(l.tr("Mutate State", "修改应用状态"), Action::HotMutate))
                .child(session.primary(
                    l.tr("Simulate View Remount", "模拟视图重载"),
                    Action::HotRemount,
                ))
                .child(session.button(
                    l.tr("Simulate Window Rebuild", "模拟窗口重建"),
                    Action::HotRebuild,
                )),
        )
        .child(session.readout())
        .child(session.detail())
}
