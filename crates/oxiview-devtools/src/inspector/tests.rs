//! Headless unit tests for the Linear Precision Inspector UI and protocol.

use super::{InspectorCallbacks, InspectorCommand, InspectorSnapshot, InspectorTab, InspectorView};
use oxiview_base::Size;
use oxiview_core::{InspectOptions, NodeSemantics, SemanticRole, UiTree, node};
use oxiview_platform::WindowId;
use oxiview_reactive::{
    effect, graph_snapshot, memo, set_trigger_trace, signal, take_trigger_trace,
};
use oxiview_style::{AppearanceMode, Display, LayoutPatch, Length, StylePatch};
use oxiview_window::{FrameKind, FrameProfile, FrameStage, StageTiming};
use std::{cell::RefCell, rc::Rc, time::Duration};

fn sample_snapshot() -> InspectorSnapshot {
    let mut target = UiTree::new().unwrap();
    let root = target.root();
    let view = node()
        .debug_name("task-board")
        .semantics(NodeSemantics::new(SemanticRole::Region, "Task Board"))
        .style_patch(StylePatch {
            layout: LayoutPatch {
                display: Some(Display::Flex),
                width: Some(Length::Points(400.0)),
                height: Some(Length::Points(300.0)),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(
            node()
                .debug_name("add-button")
                .semantics(NodeSemantics::new(SemanticRole::Button, "Add Task"))
                .style_patch(StylePatch {
                    layout: LayoutPatch {
                        width: Some(Length::Points(120.0)),
                        height: Some(Length::Points(32.0)),
                        ..Default::default()
                    },
                    ..Default::default()
                }),
        );
    target.mount(root, view).unwrap();
    let _ = target.paint(Size::new(400.0, 300.0), 1.0).unwrap();
    let ui = target.inspect(InspectOptions::default());

    let _ = set_trigger_trace(Some(32));
    let count = signal(1_u32).unwrap();
    let _ = count.set_label("task_count");
    let doubled = memo(move || Ok(count.get()? * 2)).unwrap();
    let _ = doubled.set_label("doubled_count");
    let sink = Rc::new(RefCell::new(0_u32));
    let sink_clone = Rc::clone(&sink);
    let eff = effect(move || {
        *sink_clone.borrow_mut() = doubled.get()?;
        Ok(())
    })
    .unwrap();
    let _ = eff.set_label("sync_count");
    let _ = count.set(2);
    let _ = oxiview_reactive::flush();

    let graph = graph_snapshot().unwrap();
    let trigger_trace = take_trigger_trace().unwrap();
    let _ = set_trigger_trace(None);

    let frame_profiles = vec![FrameProfile {
        window_id: WindowId::new(1),
        frame_index: 0,
        frame_kind: FrameKind::Vsync,
        frame_start: Duration::from_millis(16),
        events: Duration::from_micros(200),
        reactive_flush: Duration::from_micros(150),
        layout: Duration::from_micros(300),
        scene_paint: Duration::from_micros(400),
        render_submit: Duration::from_micros(500),
        total: Duration::from_micros(1550),
        stages: [
            StageTiming {
                stage: FrameStage::Events,
                start: Duration::from_millis(16),
                duration: Duration::from_micros(200),
            },
            StageTiming {
                stage: FrameStage::ReactiveFlush,
                start: Duration::from_micros(16_200),
                duration: Duration::from_micros(150),
            },
            StageTiming {
                stage: FrameStage::Layout,
                start: Duration::from_micros(16_350),
                duration: Duration::from_micros(300),
            },
            StageTiming {
                stage: FrameStage::ScenePaint,
                start: Duration::from_micros(16_650),
                duration: Duration::from_micros(400),
            },
            StageTiming {
                stage: FrameStage::RenderSubmit,
                start: Duration::from_micros(17_050),
                duration: Duration::from_micros(500),
            },
        ],
    }];

    InspectorSnapshot {
        target_window: WindowId::new(1),
        ui,
        graph,
        trigger_trace,
        frame_profiles,
        recording_active: false,
        recorded_events: 4,
        profiling_active: true,
        trigger_trace_capacity: Some(32),
        pick_mode: false,
        selected_node: None,
    }
}

#[test]
fn inspector_view_renders_all_four_tabs_in_light_and_dark() {
    let snap = sample_snapshot();
    let snapshot_sig = signal(snap).unwrap();
    let tab_sig = signal(InspectorTab::Elements).unwrap();
    let appearance_sig = signal(AppearanceMode::Light).unwrap();
    let commands = Rc::new(RefCell::new(Vec::<InspectorCommand>::new()));
    let cmd_clone = Rc::clone(&commands);
    let callbacks =
        InspectorCallbacks::new(move |cmd| cmd_clone.borrow_mut().push(cmd), |_json| {});

    let mut tree = UiTree::new().unwrap();
    let root = tree.root();
    let view = InspectorView::new(snapshot_sig)
        .active_tab(tab_sig)
        .appearance(appearance_sig)
        .callbacks(callbacks)
        .view();
    tree.mount(root, view).unwrap();

    let viewport = Size::new(960.0, 640.0);
    for mode in [AppearanceMode::Light, AppearanceMode::Dark] {
        appearance_sig.set_if_changed(mode).unwrap();
        for tab in [
            InspectorTab::Elements,
            InspectorTab::Signals,
            InspectorTab::Performance,
            InspectorTab::Recording,
        ] {
            tab_sig.set_if_changed(tab).unwrap();
            let _ = oxiview_reactive::flush();
            let _scene = tree
                .paint(viewport, 1.0)
                .unwrap_or_else(|err| panic!("paint failed for {mode:?}/{tab:?}: {err:?}"));
        }
    }

    tab_sig.set_if_changed(InspectorTab::Elements).unwrap();
    let _ = oxiview_reactive::flush();
    let _ = tree.paint(viewport, 1.0).unwrap();
    let inspected = tree.inspect(InspectOptions::default());
    assert!(
        inspected
            .nodes
            .iter()
            .any(|n| n.semantic_name.as_deref() == Some("oxiview Inspector"))
    );
}
