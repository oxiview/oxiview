//! Regression tests for infinite zoom range and vector glyph sharpness under zoom.
#![cfg(feature = "graph")]

use oxiview_base::{Point, Size};
use oxiview_core::{UiTree, View};
use oxiview_platform::WindowEvent;
use oxiview_reactive::signal;
use oxiview_scene::{EncodedNode, Primitive};
use oxiview_text::{TextStyle, TextSystem};
use oxiview_widgets::NumberInput;
use oxiview_widgets_extra::{
    DagEdge, DagNode, DagNodeStatus, DagView, GraphDocument, GraphHistory, GraphNode, GraphPort,
    InteractiveCanvas, NodeEditor, PortType, Viewport2D,
};
use std::{cell::RefCell, rc::Rc, time::Duration};

type TestResult = Result<(), Box<dyn std::error::Error>>;

const VIEWPORT: Size = Size::new(960.0, 420.0);

fn deterministic_tree(view: View) -> Result<UiTree, Box<dyn std::error::Error>> {
    let mut system = TextSystem::without_system_fonts();
    system.register_font(include_bytes!("../../oxiview-text/tests/fonts/NotoSans.ttf").to_vec())?;
    let mut tree = UiTree::with_text_system(Rc::new(RefCell::new(system)))?;
    tree.mount(tree.root(), view)?;
    tree.layout(VIEWPORT)?;
    Ok(tree)
}

#[test]
fn canvas_and_dag_zoom_freely_past_four_hundred_and_sixteen_hundred_percent() -> TestResult {
    let camera = signal(Viewport2D::default())?;
    let mut tree = deterministic_tree(InteractiveCanvas::new(camera).show_hud(true).view())?;
    tree.paint(VIEWPORT, 2.0)?;

    // Zoom in repeatedly via wheel events well beyond the old 400% (4.0) and 1600% (16.0) walls.
    for step in 0..45_u64 {
        tree.dispatch(
            &WindowEvent::Wheel {
                position: Point::new(240.0, 180.0),
                delta_x: 0.0,
                delta_y: -40.0,
                timestamp: Duration::from_millis(step * 16),
            },
            VIEWPORT,
            |_, _, _| {},
        )?;
        tree.flush_updates(VIEWPORT, |_, _, _| {})?;
    }
    let zoomed_in = camera.get()?.zoom();
    assert!(
        zoomed_in > 50.0,
        "expected infinite zoom-in well past 400% and 1600%, stuck at {:.2}%",
        zoomed_in * 100.0
    );
    let high_zoom_scene = tree.paint(VIEWPORT, 2.0)?;
    high_zoom_scene.scene.encode(high_zoom_scene.root)?;

    // Zoom out repeatedly well below the old 20% (0.2) and 5% (0.05) walls.
    for step in 0..90_u64 {
        tree.dispatch(
            &WindowEvent::Wheel {
                position: Point::new(240.0, 180.0),
                delta_x: 0.0,
                delta_y: 40.0,
                timestamp: Duration::from_millis(1_000 + step * 16),
            },
            VIEWPORT,
            |_, _, _| {},
        )?;
        tree.flush_updates(VIEWPORT, |_, _, _| {})?;
    }
    let zoomed_out = camera.get()?.zoom();
    assert!(
        zoomed_out < 0.01,
        "expected infinite zoom-out below 1%, stuck at {:.4}%",
        zoomed_out * 100.0
    );
    let low_zoom_scene = tree.paint(VIEWPORT, 2.0)?;
    low_zoom_scene.scene.encode(low_zoom_scene.root)?;

    // Verify full MIN_ZOOM..=MAX_ZOOM extremes and adaptive percentage formatting.
    let min_cam = Viewport2D::new(Point::default(), 0.0);
    let max_cam = Viewport2D::new(Point::default(), 1e9);
    assert_eq!(min_cam.zoom(), Viewport2D::MIN_ZOOM);
    assert_eq!(max_cam.zoom(), Viewport2D::MAX_ZOOM);
    assert_eq!(min_cam.format_percent(), "0.01%");
    assert_eq!(
        Viewport2D::new(Point::default(), 0.005).format_percent(),
        "0.50%"
    );
    assert_eq!(
        Viewport2D::new(Point::default(), 0.05).format_percent(),
        "5.0%"
    );
    assert_eq!(Viewport2D::default().format_percent(), "100%");
    assert_eq!(
        Viewport2D::new(Point::default(), 4.0).format_percent(),
        "400%"
    );
    assert_eq!(max_cam.format_percent(), "1000000%");
    for extreme in [min_cam, max_cam] {
        camera.set(extreme)?;
        tree.flush_updates(VIEWPORT, |_, _, _| {})?;
        let scene = tree.paint(VIEWPORT, 2.0)?;
        scene.scene.encode(scene.root)?;
    }
    Ok(())
}

#[test]
fn dag_zoom_emits_vector_glyphs_without_upscaled_bitmap_blur_or_relayout() -> TestResult {
    let dag_camera = signal(Viewport2D::default())?;
    let nodes = vec![
        DagNode::new("input", "Input Dispatch").status(DagNodeStatus::Success),
        DagNode::new("flush", "Signal Flush").status(DagNodeStatus::Success),
    ];
    let edges = vec![DagEdge::new("input", "flush")];
    let mut dag_tree = deterministic_tree(
        DagView::new(nodes, edges)
            .viewport(dag_camera)
            .show_hud(false)
            .show_minimap(false)
            .view(),
    )?;

    // Paint at 100% first (device-grid hinted raster mode), then transition via
    // retained Composite updates to 400% and 2500%, then back to 100%.
    dag_tree.paint(VIEWPORT, 2.0)?;
    let baseline_diag = dag_tree.diagnostics();

    for zoom in [4.0, 25.0] {
        dag_camera.set(Viewport2D::new(Point::new(0.0, 0.0), zoom))?;
        dag_tree.flush_updates(VIEWPORT, |_, _, _| {})?;
        let painted = dag_tree.paint(VIEWPORT, 2.0)?;
        let diag = dag_tree.diagnostics();
        assert_eq!(
            diag.layout_passes, baseline_diag.layout_passes,
            "camera zoom must use retained Composite transforms without re-running layout"
        );
        let encoded = painted.scene.encode(painted.root)?;

        let mut vector_glyphs = 0_usize;
        let mut upscaled_bitmap_glyphs = 0_usize;
        for node in encoded.nodes {
            if let EncodedNode::Draw {
                primitive,
                transform,
                ..
            } = node
            {
                let stretch = transform.coefficients()[0].abs();
                if stretch >= zoom * 2.0 - 1e-3 {
                    match primitive {
                        Primitive::Glyph(_) => vector_glyphs += 1,
                        Primitive::Image(_, _) => upscaled_bitmap_glyphs += 1,
                        _ => {}
                    }
                }
            }
        }
        assert!(
            vector_glyphs >= 10 && upscaled_bitmap_glyphs == 0,
            "at zoom {zoom}x: expected crisp vector glyphs only, got {vector_glyphs} vector vs {upscaled_bitmap_glyphs} blurry upscaled bitmap images"
        );
    }

    dag_camera.set(Viewport2D::default())?;
    dag_tree.flush_updates(VIEWPORT, |_, _, _| {})?;
    let restored = dag_tree.paint(VIEWPORT, 2.0)?;
    assert_eq!(
        dag_tree.diagnostics().layout_passes,
        baseline_diag.layout_passes
    );
    restored.scene.encode(restored.root)?;
    Ok(())
}

#[test]
fn retained_paint_cache_zoom_switches_glyphs_in_place_without_scene_rebuild() -> TestResult {
    let pure_camera = signal(Viewport2D::default())?;
    let mut pure_tree = deterministic_tree(
        InteractiveCanvas::new(pure_camera)
            .grid(oxiview_widgets_extra::CanvasGridStyle::None)
            .world_items(vec![oxiview_widgets_extra::CanvasWorldItem::new(
                Point::new(16.0, 16.0),
                Size::new(180.0, 48.0),
                oxiview_core::text(
                    "Signal Flush",
                    TextStyle {
                        family: Some("Noto Sans".into()),
                        ..TextStyle::default()
                    },
                ),
            )])
            .view(),
    )?;
    pure_tree.paint(VIEWPORT, 2.0)?;
    let pure_base = pure_tree.diagnostics();
    for zoom in [4.0, 25.0, 1.0] {
        pure_camera.set(Viewport2D::new(Point::default(), zoom))?;
        pure_tree.flush_updates(VIEWPORT, |_, _, _| {})?;
        let scene = pure_tree.paint(VIEWPORT, 2.0)?;
        assert_eq!(pure_tree.diagnostics().scene_builds, pure_base.scene_builds);
        let encoded = scene.scene.encode(scene.root)?;
        if zoom > 1.0 {
            let bitmaps = encoded
                .nodes
                .iter()
                .filter(|n| {
                    matches!(
                        n,
                        EncodedNode::Draw {
                            primitive: Primitive::Image(..),
                            ..
                        }
                    )
                })
                .count();
            assert_eq!(bitmaps, 0, "in-place PaintCache zoom kept bitmap glyphs");
        }
    }
    Ok(())
}

#[test]
fn zoomed_node_editor_switches_editable_number_input_to_vector_glyphs() -> TestResult {
    let editor_camera = signal(Viewport2D::default())?;
    let threshold = signal(0.65_f64)?;
    let doc = GraphDocument::new(
        vec![
            GraphNode::new("gate", "Threshold Gate", Point::new(24.0, 24.0))
                .inputs(vec![GraphPort::new("in", "Input", PortType::Number)]),
        ],
        vec![],
    );
    let history = GraphHistory::new(doc)?;
    let mut editor_tree = deterministic_tree(
        NodeEditor::new(history)
            .viewport(editor_camera)
            .show_toolbar(false)
            .show_minimap(false)
            .node_body(move |_| {
                Some(
                    NumberInput::new(threshold, 0.0..=1.0)
                        .step(0.05)
                        .precision(2)
                        .view(TextStyle::default()),
                )
            })
            .view(),
    )?;
    editor_tree.paint(VIEWPORT, 2.0)?;
    editor_camera.set(Viewport2D::new(Point::default(), 6.0))?;
    editor_tree.flush_updates(VIEWPORT, |_, _, _| {})?;
    let editor_painted = editor_tree.paint(VIEWPORT, 2.0)?;
    let editor_encoded = editor_painted.scene.encode(editor_painted.root)?;
    let blurry_editor_images = editor_encoded
        .nodes
        .iter()
        .filter(|node| match node {
            EncodedNode::Draw {
                primitive: Primitive::Image(_, _),
                transform,
                ..
            } => transform.coefficients()[0].abs() >= 10.0,
            _ => false,
        })
        .count();
    assert_eq!(
        blurry_editor_images, 0,
        "editable NumberInput inside zoomed NodeEditor still emitted {blurry_editor_images} upscaled bitmap glyph images"
    );
    Ok(())
}
