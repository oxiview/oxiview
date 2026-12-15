//! Window-thread interactive state and clean-exit lifecycle for the Developer Tools portal.
mod pages;
pub(crate) mod snippets;

use crate::{
    Result,
    app::Studio,
    catalog::DevTool,
    i18n::Locale,
    ui::{Ui, err},
};
use oxiview::{
    ManagedWindow, Memo, NodeId, Signal, Size, UiTree, WindowHost,
    desktop::{PhysicalSize, SystemPreferences, WindowEvent, WindowId},
    devtools::{
        recording::{EventRecorder, EventRecording},
        replay_headless,
        trace::chrome_trace_json,
    },
    input::{InspectHighlight, InspectOptions},
    reactive::{
        EffectHandle, TriggerEvent, TriggerKind, graph_snapshot, set_trigger_trace,
        take_trigger_trace,
    },
    window::{
        FrameKind, FrameProfile, FrameStage, StageTiming, frame_profiles, set_frame_profiling,
    },
};
use std::{cell::Cell, rc::Rc, time::Duration};

pub(crate) struct DevTools {
    active: Option<Session>,
}

struct Session {
    demo: DemoState,
    locale: Locale,
    action: Rc<Cell<Option<Action>>>,
    readout: Rc<Cell<Option<NodeId>>>,
    detail: Rc<Cell<Option<NodeId>>>,
    initialized: bool,
}

enum DemoState {
    Inspector(InspectorDemo),
    SignalGraph(SignalGraphDemo),
    Performance(PerformanceDemo),
    Recording(RecordingDemo),
    HotPatching(HotPatchDemo),
}

struct InspectorDemo {
    target: Rc<Cell<Option<NodeId>>>,
    highlight_on: bool,
    last_summary: String,
    last_detail: String,
}

struct SignalGraphDemo {
    count: Signal<i32>,
    _multiplier: Signal<i32>,
    product: Memo<i32>,
    _observer: EffectHandle,
    tracing: bool,
    last_triggers: Vec<TriggerEvent>,
}

struct PerformanceDemo {
    profiling: bool,
    frames: Vec<FrameProfile>,
    trace_preview: String,
}

struct RecordingDemo {
    recorder: EventRecorder,
    sample_clicks: u32,
    replay_summary: String,
}

struct HotPatchDemo {
    host_clicks: u32,
    mount_generation: u32,
    rebuilds: u32,
    last_event: &'static str,
}

#[derive(Clone, Copy)]
enum Action {
    InspectTree,
    ToggleHighlight,
    ToggleTriggerTrace,
    BumpSignal,
    SnapshotGraph,
    ToggleProfiling,
    CaptureFrame,
    ExportTrace,
    ToggleRecording,
    RecordSampleClick,
    VerifyReplay,
    HotMutate,
    HotRemount,
    HotRebuild,
}

pub(crate) fn page(s: &Studio, route: DevTool, l: Locale) -> Ui {
    let demo = match route {
        DevTool::Inspector => DemoState::Inspector(InspectorDemo {
            target: Rc::default(),
            highlight_on: false,
            last_summary: String::new(),
            last_detail: String::new(),
        }),
        DevTool::SignalGraph => {
            let count = oxiview::signal(3).map_err(err)?;
            count.set_label("demo.count").map_err(err)?;
            let multiplier = oxiview::signal(2).map_err(err)?;
            multiplier.set_label("demo.multiplier").map_err(err)?;
            let product =
                oxiview::memo(move || Ok(count.get()? * multiplier.get()?)).map_err(err)?;
            product.set_label("demo.product").map_err(err)?;
            let observer = oxiview::effect(move || {
                let _ = product.get()?;
                Ok(())
            })
            .map_err(err)?;
            observer.set_label("demo.observer").map_err(err)?;
            DemoState::SignalGraph(SignalGraphDemo {
                count,
                _multiplier: multiplier,
                product,
                _observer: observer,
                tracing: false,
                last_triggers: Vec::new(),
            })
        }
        DevTool::Performance => DemoState::Performance(PerformanceDemo {
            profiling: false,
            frames: Vec::new(),
            trace_preview: String::new(),
        }),
        DevTool::Recording => DemoState::Recording(RecordingDemo {
            recorder: EventRecorder::new(
                WindowId::new(1),
                PhysicalSize {
                    width: 1280,
                    height: 840,
                },
                1.0,
                SystemPreferences::default(),
            ),
            sample_clicks: 0,
            replay_summary: String::new(),
        }),
        DevTool::HotPatching => DemoState::HotPatching(HotPatchDemo {
            host_clicks: 1,
            mount_generation: 1,
            rebuilds: 0,
            last_event: "ready",
        }),
    };
    let session = Session {
        demo,
        locale: l,
        action: Rc::default(),
        readout: Rc::default(),
        detail: Rc::default(),
        initialized: false,
    };
    let view = pages::document(s, route, &session)?;
    s.devtools.borrow_mut().active = Some(session);
    Ok(view)
}

impl DevTools {
    pub(crate) const fn new() -> Self {
        Self { active: None }
    }

    pub(crate) fn leave(&mut self, tree: Option<&mut UiTree>) {
        if let Some(tree) = tree {
            tree.set_inspector_highlight(None);
        }
        let _ = set_trigger_trace(None);
        let _ = take_trigger_trace();
        set_frame_profiling(None);
        if let Some(Session {
            demo: DemoState::Recording(rec),
            ..
        }) = &mut self.active
        {
            let _ = rec.recorder.stop();
        }
        self.active = None;
    }

    pub(crate) fn observe(&mut self, event: &WindowEvent, now: Duration) {
        if let Some(Session {
            demo: DemoState::Recording(rec),
            ..
        }) = &mut self.active
            && rec.recorder.is_recording()
        {
            rec.recorder.observe(event, now);
        }
    }

    pub(crate) fn sync(&mut self, tree: &mut UiTree, now: Duration) -> Result<()> {
        let Some(session) = &mut self.active else {
            return Ok(());
        };
        let action = session.action.take();
        if action.is_none() && session.initialized {
            return Ok(());
        }
        session.initialized = true;
        let l = session.locale;
        let (summary, detail) = match &mut session.demo {
            DemoState::Inspector(state) => run_inspector(state, tree, action, l),
            DemoState::SignalGraph(state) => run_signal_graph(state, action, l)?,
            DemoState::Performance(state) => run_performance(state, action, now, l),
            DemoState::Recording(state) => run_recording(state, action, l)?,
            DemoState::HotPatching(state) => run_hot_patch(state, action, l),
        };
        if let Some(id) = session.readout.get() {
            tree.set_text(id, summary)?;
        }
        if let Some(id) = session.detail.get() {
            tree.set_text(id, detail)?;
        }
        Ok(())
    }
}

fn run_inspector(
    state: &mut InspectorDemo,
    tree: &mut UiTree,
    action: Option<Action>,
    l: Locale,
) -> (String, String) {
    if matches!(action, Some(Action::ToggleHighlight)) {
        state.highlight_on = !state.highlight_on;
        let highlight = state.highlight_on.then(|| {
            let node = state.target.get().unwrap_or_else(|| tree.root());
            InspectHighlight::new(node).with_label("inspector-sample-card")
        });
        tree.set_inspector_highlight(highlight);
    }
    if matches!(action, Some(Action::InspectTree | Action::ToggleHighlight))
        || state.last_summary.is_empty()
    {
        let snapshot = tree.inspect(InspectOptions::default());
        let highlight_label = if state.highlight_on {
            l.tr("Highlight ON", "高亮开启")
        } else {
            l.tr("Highlight OFF", "高亮关闭")
        };
        state.last_summary = format!(
            "{} {}   /   {} {}   /   {highlight_label}",
            snapshot.nodes.len(),
            l.tr("nodes", "个节点"),
            snapshot.diagnostics.layout_passes,
            l.tr("layout passes", "次布局"),
        );
        let card = state
            .target
            .get()
            .and_then(|id| snapshot.node(id))
            .or_else(|| snapshot.nodes.first());
        state.last_detail = if let Some(node) = card {
            let size = node.bounds.size();
            let content = node.box_model.content.size();
            format!(
                "kind={}  depth={}  bounds={:.0}x{:.0}  content={:.0}x{:.0}  pad={:.0}/{:.0}",
                node.kind.as_str(),
                node.depth,
                size.width(),
                size.height(),
                content.width(),
                content.height(),
                node.box_model.padding.top,
                node.box_model.padding.left,
            )
        } else {
            l.tr("No inspected node yet", "暂无已检查节点").to_owned()
        };
    }
    (state.last_summary.clone(), state.last_detail.clone())
}

fn run_signal_graph(
    state: &mut SignalGraphDemo,
    action: Option<Action>,
    l: Locale,
) -> Result<(String, String)> {
    match action {
        Some(Action::ToggleTriggerTrace) => {
            state.tracing = !state.tracing;
            set_trigger_trace(state.tracing.then_some(64))?;
            if !state.tracing {
                state.last_triggers.clear();
                let _ = take_trigger_trace();
            }
        }
        Some(Action::BumpSignal) => {
            let next = state.count.get()? + 1;
            state.count.set(next)?;
            let _ = state.product.get()?;
            if state.tracing {
                let events = take_trigger_trace()?;
                if !events.is_empty() {
                    state.last_triggers = events;
                }
            }
        }
        _ => {}
    }
    let snapshot = graph_snapshot()?;
    let labeled = snapshot
        .signals
        .iter()
        .filter(|s| s.label.as_deref().is_some_and(|n| n.starts_with("demo.")))
        .count()
        + snapshot
            .computations
            .iter()
            .filter(|c| c.label.as_deref().is_some_and(|n| n.starts_with("demo.")))
            .count();
    let trace_status = if state.tracing {
        l.tr("Trace ON", "追踪开启")
    } else {
        l.tr("Trace OFF", "追踪关闭")
    };
    let summary = format!(
        "{} {}   /   {} {}   /   {labeled} demo   /   {trace_status}",
        snapshot.signals.len(),
        l.tr("signals", "个信号"),
        snapshot.computations.len(),
        l.tr("computations", "个计算"),
    );
    let detail = if let Some(last) = state.last_triggers.last() {
        let kind = match last.kind {
            TriggerKind::SignalWrite => "SignalWrite",
            TriggerKind::MemoRun => "MemoRun",
            TriggerKind::EffectRun => "EffectRun",
        };
        format!(
            "product={}  triggers={}  last=#{} {} ({})",
            state.product.get()?,
            state.last_triggers.len(),
            last.sequence,
            kind,
            last.label.as_deref().unwrap_or("unnamed"),
        )
    } else {
        format!(
            "count={}  product={}  triggers=0",
            state.count.get()?,
            state.product.get()?,
        )
    };
    Ok((summary, detail))
}

fn run_performance(
    state: &mut PerformanceDemo,
    action: Option<Action>,
    now: Duration,
    l: Locale,
) -> (String, String) {
    match action {
        Some(Action::ToggleProfiling) => {
            state.profiling = !state.profiling;
            set_frame_profiling(state.profiling.then_some(120));
        }
        Some(Action::CaptureFrame) => {
            let idx = state.frames.len() as u64;
            state.frames.push(sample_frame_profile(idx, now));
        }
        Some(Action::ExportTrace) => {
            let mut profiles = frame_profiles();
            if profiles.is_empty() {
                if state.frames.is_empty() {
                    state.frames.push(sample_frame_profile(0, now));
                }
                profiles.clone_from(&state.frames);
            }
            let json = chrome_trace_json(&profiles, &[]);
            state.trace_preview = format!(
                "traceEvents={}  bytes={}  ph=X",
                profiles.len() * 6,
                json.len(),
            );
        }
        _ => {}
    }
    let status = if state.profiling {
        l.tr("Profiling ON", "剖析开启")
    } else {
        l.tr("Profiling OFF", "剖析关闭")
    };
    let summary = format!(
        "{status}   /   {} {}",
        state.frames.len(),
        l.tr("captured frames", "已采集帧"),
    );
    let detail = if !state.trace_preview.is_empty() {
        state.trace_preview.clone()
    } else if let Some(last) = state.frames.last() {
        format!(
            "frame #{}  events={}us  reactive={}us  layout={}us  paint={}us  submit={}us",
            last.frame_index,
            last.events.as_micros(),
            last.reactive_flush.as_micros(),
            last.layout.as_micros(),
            last.scene_paint.as_micros(),
            last.render_submit.as_micros(),
        )
    } else {
        l.tr(
            "Ready to capture per-frame stages",
            "就绪，可采集逐帧阶段耗时",
        )
        .to_owned()
    };
    (summary, detail)
}

fn sample_frame_profile(frame_index: u64, frame_start: Duration) -> FrameProfile {
    let durs = [
        Duration::from_micros(120),
        Duration::from_micros(95),
        Duration::from_micros(410),
        Duration::from_micros(330),
        Duration::from_micros(280),
    ];
    let mut cursor = frame_start;
    let mut stages = [StageTiming {
        stage: FrameStage::Events,
        start: frame_start,
        duration: Duration::ZERO,
    }; 5];
    for (i, (&stage, &duration)) in FrameStage::ALL.iter().zip(durs.iter()).enumerate() {
        stages[i] = StageTiming {
            stage,
            start: cursor,
            duration,
        };
        cursor += duration;
    }
    FrameProfile {
        window_id: WindowId::new(1),
        frame_index,
        frame_kind: FrameKind::Vsync,
        frame_start,
        events: durs[0],
        reactive_flush: durs[1],
        layout: durs[2],
        scene_paint: durs[3],
        render_submit: durs[4],
        total: durs.into_iter().sum(),
        stages,
    }
}

fn run_recording(
    state: &mut RecordingDemo,
    action: Option<Action>,
    l: Locale,
) -> Result<(String, String)> {
    match action {
        Some(Action::ToggleRecording) => {
            if state.recorder.is_recording() {
                let _ = state.recorder.stop();
            } else {
                state.recorder.start(
                    WindowId::new(1),
                    PhysicalSize {
                        width: 1280,
                        height: 840,
                    },
                    1.0,
                    SystemPreferences::default(),
                );
            }
        }
        Some(Action::RecordSampleClick) => {
            state.sample_clicks += 1;
        }
        Some(Action::VerifyReplay) => {
            let recording = if state.recorder.is_recording() {
                state.recorder.stop()
            } else {
                state.recorder.snapshot()
            };
            let json = recording.to_json()?;
            let parsed = EventRecording::from_json(&json)?;
            let report = replay_headless(&parsed, |_| build_replay_target())?;
            let digest = report
                .final_scene_digests
                .values()
                .next()
                .map_or_else(|| "none".to_owned(), |d| format!("{d:?}"));
            state.replay_summary = format!(
                "v{}  events={}  json={}B  digest={digest}",
                parsed.format_version,
                parsed.events.len(),
                json.len(),
            );
        }
        _ => {}
    }
    let status = if state.recorder.is_recording() {
        l.tr("Recording", "录制中")
    } else {
        l.tr("Idle", "空闲")
    };
    let summary = format!(
        "{status}   /   {} {}   /   {} {}",
        state.recorder.event_count(),
        l.tr("events", "条事件"),
        state.sample_clicks,
        l.tr("sample actions", "次示例交互"),
    );
    let detail = if state.replay_summary.is_empty() {
        l.tr(
            "Start recording, click sample action, then verify headless replay.",
            "开启录制并触发示例交互，随后验证无头回放。",
        )
        .to_owned()
    } else {
        state.replay_summary.clone()
    };
    Ok((summary, detail))
}

struct ReplayStubHost;
impl WindowHost for ReplayStubHost {}

fn build_replay_target()
-> std::result::Result<ManagedWindow<ReplayStubHost>, oxiview::window::Error> {
    let mut tree = UiTree::new().map_err(|e| oxiview::window::Error::Application(e.to_string()))?;
    tree.mount(tree.root(), oxiview::node())?;
    Ok(ManagedWindow::new(
        tree,
        Size::new(1280., 840.),
        ReplayStubHost,
    ))
}

fn run_hot_patch(state: &mut HotPatchDemo, action: Option<Action>, l: Locale) -> (String, String) {
    match action {
        Some(Action::HotMutate) => {
            state.host_clicks += 1;
            state.last_event = "mutated";
        }
        Some(Action::HotRemount) => {
            state.mount_generation += 1;
            state.last_event = "remounted";
        }
        Some(Action::HotRebuild) => {
            state.rebuilds += 1;
            state.mount_generation = 1;
            state.last_event = "rebuilt";
        }
        _ => {}
    }
    let summary = format!(
        "{} {}   /   {} #{}   /   {} {}",
        l.tr("Host clicks", "宿主点击计数"),
        state.host_clicks,
        l.tr("Mount", "挂载代次"),
        state.mount_generation,
        l.tr("Rebuilds", "重建次数"),
        state.rebuilds,
    );
    let detail = match state.last_event {
        "remounted" => l.tr(
            "Child scope remounted; host-owned signal preserved.",
            "子作用域已热重载，宿主信号状态完整保留。",
        ),
        "rebuilt" => l.tr(
            "hot_patch.window_rebuilt recovered from builder failure.",
            "hot_patch.window_rebuilt 已从视图构建失败中恢复。",
        ),
        "mutated" => l.tr(
            "Host signal mutated; ready for remount check.",
            "宿主信号已更新，可测试视图重载保留状态。",
        ),
        _ => l.tr(
            "Use ~/.cargo/bin/dx serve --hotpatch for live binary patching.",
            "使用 ~/.cargo/bin/dx serve --hotpatch 进行实时二进制热更新。",
        ),
    }
    .to_owned();
    (summary, detail)
}
