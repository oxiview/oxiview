//! Mounted split-pane geometry, accessibility, pointer capture, and keyboard input.

#![cfg(feature = "split-pane")]

use oxiview_base::{Color, Point, PointerCursor, Rect, Size};
use oxiview_core::{NodeId, NodeSemantics, ReducedMotionPolicy, SemanticRole, UiTree, View, node};
use oxiview_platform::{KeyCode, KeyModifiers, LogicalKey, PointerButton, WindowEvent};
use oxiview_reactive::{Signal, signal};
use oxiview_scene::{Brush, EncodedNode, Primitive};
use oxiview_style::{AppearanceMode, Edges, LayoutPatch, Length, Position, StylePatch};
use oxiview_widgets::{SplitAxis, SplitPane};
use std::{error::Error, time::Duration};

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

const AXES: [SplitAxis; 2] = [SplitAxis::Horizontal, SplitAxis::Vertical];

struct Fixture {
    tree: UiTree,
    axis: SplitAxis,
    ratio: Signal<f64>,
    split: NodeId,
    handle: NodeId,
    first: NodeId,
    second: NodeId,
    viewport: Size,
    now: Duration,
}

impl Fixture {
    fn new(
        axis: SplitAxis,
        initial: f64,
        configure: impl FnOnce(SplitPane) -> SplitPane,
    ) -> TestResult<Self> {
        let mut tree = UiTree::new()?;
        let ratio = signal(initial)?;
        let first = panel("First");
        let second = panel("Second");
        let control = match axis {
            SplitAxis::Horizontal => SplitPane::horizontal(ratio, first, second),
            SplitAxis::Vertical => SplitPane::vertical(ratio, first, second),
        };
        // The offset keeps accidental use of window coordinates visible when dragging.
        let parent = tree.mount(
            tree.root(),
            node().style_patch(StylePatch {
                layout: LayoutPatch {
                    position: Some(Position::Absolute),
                    inset: Some(Edges {
                        top: Length::Points(30.),
                        left: Length::Points(50.),
                        ..Edges::all(Length::Auto)
                    }),
                    width: Some(Length::Percent(0.8)),
                    height: Some(Length::Percent(0.8)),
                    ..Default::default()
                },
                ..Default::default()
            }),
        )?;
        let split = tree.mount(
            parent,
            configure(control).label("Resize editor panels").view(),
        )?;
        let viewport = Size::new(500., 500.);
        tree.layout(viewport)?;
        Ok(Self {
            axis,
            ratio,
            split,
            viewport,
            handle: labeled(&tree, split, "Resize editor panels")?,
            first: labeled(&tree, split, "First")?,
            second: labeled(&tree, split, "Second")?,
            tree,
            now: Duration::ZERO,
        })
    }

    fn point(&self, offset: f64) -> TestResult<Point> {
        let [left, top, right, bottom] = self.tree.bounds(self.split)?.edges();
        Ok(match self.axis {
            SplitAxis::Horizontal => Point::new(left + offset, top.midpoint(bottom)),
            SplitAxis::Vertical => Point::new(left.midpoint(right), top + offset),
        })
    }

    fn hit_cursor(&self, offset: f64) -> TestResult<PointerCursor> {
        let mut hit = self.tree.hit_test(self.point(offset)?)?;
        while let Some(id) = hit {
            if let Some(cursor) = self.tree.style(id)?.cursor {
                return Ok(cursor);
            }
            hit = self.tree.parent(id)?;
        }
        Ok(PointerCursor::Default)
    }

    fn assert_panes(&self, first_length: f64, total: f64) -> TestResult {
        let [x0, y0, x1, y1] = self.tree.bounds(self.split)?.edges();
        let (first, second) = match self.axis {
            SplitAxis::Horizontal => {
                near(x1 - x0, total);
                (
                    Rect::new(x0, y0, x0 + first_length, y1),
                    Rect::new(x0 + first_length, y0, x1, y1),
                )
            }
            SplitAxis::Vertical => {
                near(y1 - y0, total);
                (
                    Rect::new(x0, y0, x1, y0 + first_length),
                    Rect::new(x0, y0 + first_length, x1, y1),
                )
            }
        };
        for (id, expected) in [(self.first, first), (self.second, second)] {
            for (got, want) in self
                .tree
                .bounds(id)?
                .edges()
                .into_iter()
                .zip(expected.edges())
            {
                near(got, want);
            }
        }
        Ok(())
    }

    fn assert_range(&self, value: f64, min: f64, max: f64) -> TestResult {
        let sem = self
            .tree
            .semantics(self.handle)?
            .ok_or("missing semantics")?;
        assert_eq!(sem.role.as_str(), "separator");
        let numeric = sem.numeric.ok_or("missing numeric semantics")?;
        near(numeric.value, value);
        near(numeric.min.ok_or("missing minimum")?, min);
        near(numeric.max.ok_or("missing maximum")?, max);
        Ok(())
    }

    fn send(&mut self, event: impl FnOnce(Duration) -> WindowEvent) -> TestResult {
        self.now += Duration::from_millis(20);
        let dispatch = self
            .tree
            .dispatch(&event(self.now), self.viewport, |_, _, _| {})?;
        for report in dispatch.reports {
            for outcome in report.outcomes {
                outcome.result?;
            }
        }
        Ok(())
    }

    fn move_to(&mut self, offset: f64) -> TestResult {
        let position = self.point(offset)?;
        self.send(|timestamp| WindowEvent::PointerMoved {
            position,
            timestamp,
        })
    }

    fn button(&mut self, offset: f64, pressed: bool) -> TestResult {
        let position = self.point(offset)?;
        self.send(|timestamp| WindowEvent::PointerButton {
            position,
            pressed,
            button: PointerButton::Primary,
            timestamp,
        })
    }

    fn key(&mut self, code: KeyCode, shift: bool) -> TestResult {
        for pressed in [true, false] {
            self.send(|timestamp| WindowEvent::Key {
                code,
                pressed,
                timestamp,
                logical: LogicalKey::Named(code),
                modifiers: KeyModifiers {
                    shift,
                    ..Default::default()
                },
                repeat: false,
            })?;
        }
        Ok(())
    }
}

fn panel(label: &str) -> View {
    node()
        .semantics(NodeSemantics::new(SemanticRole::Region, label))
        .style_patch(StylePatch {
            layout: LayoutPatch {
                width: Some(Length::Percent(1.)),
                height: Some(Length::Percent(1.)),
                ..Default::default()
            },
            ..Default::default()
        })
}

fn labeled(tree: &UiTree, root: NodeId, label: &str) -> TestResult<NodeId> {
    let mut nodes = vec![root];
    while let Some(id) = nodes.pop() {
        if tree.semantics(id)?.is_some_and(|sem| sem.label == label) {
            return Ok(id);
        }
        nodes.extend(tree.children(id)?);
    }
    Err(format!("missing {label:?}").into())
}

fn near(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 0.001,
        "expected {expected}, got {actual}"
    );
}

#[test]
fn split_pane_initial_and_external_ratios_set_both_panel_bounds() -> TestResult {
    for axis in AXES {
        let mut fixture = Fixture::new(axis, 0.35, |pane| pane)?;
        fixture.assert_panes(140., 400.)?;
        fixture.assert_range(35., 20., 80.)?;
        fixture.ratio.set(0.65)?;
        fixture.tree.flush_updates(fixture.viewport, |_, _, _| {})?;
        fixture.assert_panes(260., 400.)?;
        fixture.assert_range(65., 20., 80.)?;
    }
    Ok(())
}

fn painted_fill(
    fixture: &mut Fixture,
    select: impl Fn(Rect, Color) -> bool,
) -> TestResult<(Rect, Color)> {
    let painted = fixture.tree.paint(fixture.viewport, 1.)?;
    let scene = painted.scene.encode(painted.root)?;
    for entry in scene.nodes {
        if let EncodedNode::Draw {
            primitive: Primitive::Fill(rect, _, Brush::Solid(fill)),
            transform,
            ..
        } = entry
        {
            let [x0, y0, x1, y1] = rect.edges();
            let start = transform.transform_point(Point::new(x0, y0));
            let end = transform.transform_point(Point::new(x1, y1));
            let bounds = Rect::new(start.x(), start.y(), end.x(), end.y());
            if select(bounds, fill) {
                return Ok((bounds, fill));
            }
        }
    }
    Err("missing indicator fill".into())
}

#[test]
fn split_pane_nine_point_hit_area_uses_axis_cursor_and_highlights_thin_line() -> TestResult {
    for (axis, cursor) in [
        (SplitAxis::Horizontal, PointerCursor::ColResize),
        (SplitAxis::Vertical, PointerCursor::RowResize),
    ] {
        let mut fixture = Fixture::new(axis, 0.5, |pane| pane)?;
        fixture
            .tree
            .set_reduced_motion_policy(ReducedMotionPolicy::Always)?;
        for appearance in [AppearanceMode::Light, AppearanceMode::Dark] {
            fixture.tree.set_appearance_mode(appearance)?;
            fixture.move_to(194.)?;
            let palette = fixture.tree.linear_palette();
            let (line, _) = painted_fill(&mut fixture, |_, color| color == palette.border_subtle)?;
            let at = fixture.point(200.)?;
            let [x0, y0, x1, y1] = line.edges();
            match axis {
                SplitAxis::Horizontal => {
                    near(x1 - x0, 1.);
                    near(x0.midpoint(x1), at.x());
                    near(y1 - y0, 400.);
                }
                SplitAxis::Vertical => {
                    near(y1 - y0, 1.);
                    near(y0.midpoint(y1), at.y());
                    near(x1 - x0, 400.);
                }
            }
            for (offset, hovered) in [(195., false), (196., true), (204., true), (205., false)] {
                fixture.move_to(offset)?;
                assert_eq!(
                    fixture.tree.interaction_state(fixture.handle)?.hovered,
                    hovered,
                    "{axis:?} at {offset}"
                );
                if hovered {
                    assert_eq!(fixture.hit_cursor(offset)?, cursor);
                    painted_fill(&mut fixture, |_, color| color == palette.accent)?;
                }
            }
        }
    }
    Ok(())
}

#[test]
fn split_pane_hover_animates_the_line_to_the_accent_color() -> TestResult {
    let mut fixture = Fixture::new(SplitAxis::Horizontal, 0.5, |pane| pane)?;
    fixture.tree.set_state_transitions_enabled(true)?;
    let palette = fixture.tree.linear_palette();
    let (line, _) = painted_fill(&mut fixture, |_, color| color == palette.border_subtle)?;
    fixture.move_to(200.)?;
    fixture
        .tree
        .advance_style_transitions(fixture.now + Duration::from_millis(40))?;
    let (_, middle) = painted_fill(&mut fixture, |bounds, _| bounds == line)?;
    assert_ne!(middle, palette.border_subtle);
    assert_ne!(middle, palette.accent);
    fixture
        .tree
        .advance_style_transitions(fixture.now + Duration::from_millis(200))?;
    let (_, final_color) = painted_fill(&mut fixture, |bounds, _| bounds == line)?;
    assert_eq!(final_color, palette.accent);
    assert!(!fixture.tree.frame_demand().style_animation);
    Ok(())
}

#[test]
fn split_pane_captured_drag_preserves_grab_offset_and_limits_each_pane() -> TestResult {
    for axis in AXES {
        let mut fixture = Fixture::new(axis, 0.5, |pane| pane.min_first(100.).min_second(120.))?;
        fixture.button(203., true)?;
        fixture.button(203., true)?;
        assert_eq!(fixture.tree.capture_holder(), Some(fixture.handle));
        for (position, expected) in [(153., 150.), (-100., 100.), (360., 280.)] {
            fixture.move_to(position)?;
            near(fixture.ratio.get()?, expected / 400.);
            fixture.tree.layout(fixture.viewport)?;
            fixture.assert_panes(expected, 400.)?;
            fixture.assert_range(expected / 4., 25., 70.)?;
        }
        let cursor = match axis {
            SplitAxis::Horizontal => PointerCursor::ColResize,
            SplitAxis::Vertical => PointerCursor::RowResize,
        };
        assert_eq!(fixture.hit_cursor(360.)?, cursor);
        fixture.button(360., false)?;
        assert_eq!(fixture.tree.capture_holder(), None);
        assert_eq!(fixture.hit_cursor(360.)?, PointerCursor::Default);
        fixture.button(280., true)?;
        assert_eq!(fixture.tree.capture_holder(), Some(fixture.handle));
        fixture.move_to(360.)?;
        fixture.send(|timestamp| WindowEvent::PointerInterrupted { timestamp })?;
        assert_eq!(fixture.tree.capture_holder(), None);
        assert_eq!(fixture.hit_cursor(360.)?, PointerCursor::Default);
        fixture.move_to(160.)?;
        near(fixture.ratio.get()?, 0.70);
    }
    Ok(())
}

#[test]
fn split_pane_double_click_resets_to_configured_ratio() -> TestResult {
    let mut fixture = Fixture::new(SplitAxis::Horizontal, 0.35, |pane| pane.default_ratio(0.65))?;
    fixture.button(140., true)?;
    fixture.button(140., false)?;
    near(fixture.ratio.get()?, 0.35);
    fixture.button(140., true)?;
    fixture.button(140., false)?;
    near(fixture.ratio.get()?, 0.65);
    fixture.tree.layout(fixture.viewport)?;
    fixture.assert_panes(260., 400.)?;
    Ok(())
}

#[test]
fn split_pane_focused_axis_keys_step_and_jump_within_legal_range() -> TestResult {
    use KeyCode::{ArrowDown, ArrowLeft, ArrowRight, ArrowUp, End, Home, PageDown, PageUp, Tab};
    for (axis, previous, next, orthogonal) in [
        (SplitAxis::Horizontal, ArrowLeft, ArrowRight, ArrowDown),
        (SplitAxis::Vertical, ArrowUp, ArrowDown, ArrowLeft),
    ] {
        let mut fixture = Fixture::new(axis, 0.5, |pane| pane)?;
        fixture.key(Tab, false)?;
        assert_eq!(fixture.tree.focused_node(), Some(fixture.handle));
        for (code, shift, expected) in [
            (orthogonal, false, 0.5),
            (previous, false, 0.45),
            (next, false, 0.5),
            (next, true, 0.6),
            (PageUp, false, 0.5),
            (PageDown, false, 0.6),
            (Home, false, 0.2),
            (previous, false, 0.2),
            (End, false, 0.8),
            (next, false, 0.8),
        ] {
            fixture.key(code, shift)?;
            near(fixture.ratio.get()?, expected);
        }
        let mut custom = Fixture::new(axis, 0.5, |pane| pane.step(0.02))?;
        custom.key(Tab, false)?;
        custom.key(previous, false)?;
        near(custom.ratio.get()?, 0.48);
    }
    Ok(())
}

#[test]
fn split_pane_undersized_container_shares_space_proportionally_and_recovers() -> TestResult {
    let mut fixture = Fixture::new(SplitAxis::Horizontal, 0.7, |pane| {
        pane.min_first(120.).min_second(80.)
    })?;
    fixture.viewport = Size::new(125., 125.);
    fixture.tree.layout(fixture.viewport)?;
    fixture.assert_panes(60., 100.)?;
    fixture.assert_range(60., 60., 60.)?;
    fixture.viewport = Size::new(500., 500.);
    fixture.tree.layout(fixture.viewport)?;
    fixture.assert_panes(280., 400.)?;
    fixture.assert_range(70., 30., 80.)?;
    fixture.viewport = Size::new(125., 125.);
    fixture.tree.layout(fixture.viewport)?;
    fixture.key(KeyCode::Tab, false)?;
    fixture.key(KeyCode::End, false)?;
    near(fixture.ratio.get()?, 0.6);
    Ok(())
}

#[test]
fn split_pane_nonfinite_inputs_and_overflowing_minima_keep_finite_bounds() -> TestResult {
    let fixture = Fixture::new(SplitAxis::Horizontal, f64::NAN, |pane| {
        pane.min_first(f64::INFINITY).min_second(f64::NAN)
    })?;
    fixture.assert_panes(200., 400.)?;
    fixture.assert_range(50., 20., 80.)?;
    let fixture = Fixture::new(SplitAxis::Vertical, 0.25, |pane| {
        pane.min_first(f64::MAX).min_second(f64::MAX)
    })?;
    fixture.assert_panes(200., 400.)?;
    fixture.assert_range(50., 50., 50.)?;
    Ok(())
}

#[test]
fn split_pane_nested_resize_settles_both_dividers_in_one_layout() -> TestResult {
    let mut tree = UiTree::new()?;
    let inner = SplitPane::horizontal(signal(0.8)?, panel("Editor"), panel("Preview"))
        .min_first(90.)
        .min_second(60.)
        .label("Inner divider");
    let outer = SplitPane::horizontal(signal(0.9)?, inner.view(), panel("Inspector"))
        .min_first(120.)
        .min_second(80.);
    let split = tree.mount(tree.root(), outer.view())?;
    let editor = labeled(&tree, split, "Editor")?;
    let preview = labeled(&tree, split, "Preview")?;
    let inspector = labeled(&tree, split, "Inspector")?;
    let handle = labeled(&tree, split, "Inner divider")?;
    for (width, inner_width, editor_width) in [
        (800., 720., 576.),
        (230., 150., 90.),
        (170., 102., 61.2),
        (800., 720., 576.),
    ] {
        tree.layout(Size::new(width, 200.))?;
        near(tree.bounds(editor)?.size().width(), editor_width);
        near(
            tree.bounds(preview)?.size().width(),
            inner_width - editor_width,
        );
        near(tree.bounds(inspector)?.size().width(), width - inner_width);
        let numeric = tree
            .semantics(handle)?
            .and_then(|sem| sem.numeric)
            .ok_or("missing inner range")?;
        near(numeric.value, 100. * editor_width / inner_width);
    }
    Ok(())
}

#[test]
fn split_pane_disabled_handle_skips_focus_and_ignores_drag() -> TestResult {
    let mut fixture = Fixture::new(SplitAxis::Vertical, 0.5, |pane| pane.disabled(true))?;
    assert!(fixture.tree.interaction_state(fixture.handle)?.disabled);
    fixture.key(KeyCode::Tab, false)?;
    assert_ne!(fixture.tree.focused_node(), Some(fixture.handle));
    fixture.button(200., true)?;
    assert_eq!(fixture.tree.capture_holder(), None);
    fixture.move_to(260.)?;
    fixture.button(260., false)?;
    near(fixture.ratio.get()?, 0.5);
    Ok(())
}
