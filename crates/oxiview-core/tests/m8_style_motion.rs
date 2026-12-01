//! Retained transitions through window events and the on-demand scheduler.

use oxiview_base::{Affine, Color, Point, Size};
use oxiview_core::{NodeId, ReducedMotionPolicy, UiTree, node, text};
use oxiview_platform::{SystemPreferences, WindowEvent};
use oxiview_scene::{Brush, EncodedNode, Primitive};
use oxiview_style::{
    Alignment, Edges, LayoutPatch, LayoutStyle, Length, StateVariant, Style, StylePatch, Theme,
    motion::{Easing, MotionSpec, Spring},
};
use oxiview_text::{TextStyle, TextSystem};
use oxiview_window::{FrameDemand, FrameKind, FrameTiming, PaintedScene, Scheduler};
use std::{cell::RefCell, rc::Rc, time::Duration};

const VIEW: Size = Size::new(320.0, 180.0);
const TIMED: MotionSpec = MotionSpec::Timed {
    duration: Duration::from_millis(100),
    easing: Easing::Linear,
};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn dark() -> Color {
    Color::from_rgba8(0, 0, 0, 255)
}

fn light() -> Color {
    Color::from_rgba8(255, 255, 255, 255)
}

fn ms(value: u64) -> Duration {
    Duration::from_millis(value)
}

fn moving_at(value: u64) -> WindowEvent {
    WindowEvent::PointerMoved {
        position: Point::new(8.0, 8.0),
        timestamp: ms(value),
    }
}

fn tick(
    tree: &mut UiTree,
    scheduler: &mut Scheduler,
    at: u64,
) -> Result<bool, oxiview_core::UiError> {
    let timing = FrameTiming {
        predicted_presentation_timestamp: ms(at),
        refresh_interval: ms(10),
        kind: FrameKind::Vsync,
    };
    tree.dispatch(
        &WindowEvent::Frame {
            predicted_presentation_timestamp: timing.predicted_presentation_timestamp,
            refresh_interval: timing.refresh_interval,
        },
        VIEW,
        |_, _, _| {},
    )?;
    scheduler.set_ui_frame_demand(tree.frame_demand());
    let paints = scheduler.frame();
    if paints {
        tree.paint(VIEW, 1.0)?;
        scheduler.produced(timing, ms(at - 1));
    }
    Ok(paints)
}

fn base() -> Style {
    Style {
        layout: LayoutStyle {
            width: Length::Points(60.0),
            height: Length::Points(40.0),
            ..LayoutStyle::default()
        },
        background: dark(),
        ..Style::default()
    }
}

#[test]
fn theme_state_arms_real_demand_and_paints_the_final_sample_before_idling() -> TestResult {
    let mut tree = UiTree::new()?;
    tree.set_theme(Theme::from_toml(
        "version = 1\n[rules.button]\nbackground = '#000000'\n[rules.button.hovered]\nbackground = '#ffffff'\npadding = 12",
    )?)?;
    let id = tree.mount(
        tree.root(),
        node().theme_type("button").style_patch(StylePatch {
            layout: LayoutPatch {
                width: Some(Length::Points(60.0)),
                height: Some(Length::Points(40.0)),
                ..LayoutPatch::default()
            },
            ..StylePatch::default()
        }),
    )?;
    tree.paint(VIEW, 1.0)?;
    let mut scheduler = Scheduler::default();
    scheduler.set_ui_frame_demand(tree.frame_demand());
    assert!(!scheduler.schedule().request_frame);

    let routed = tree.dispatch(&moving_at(10), VIEW, |_, _, _| {})?;
    assert!(!routed.changed);
    assert_eq!(tree.style(id)?.background, dark());
    assert!(tree.frame_demand().style_animation);
    scheduler.set_ui_frame_demand(tree.frame_demand());
    assert!(scheduler.schedule().request_frame);
    assert!(!scheduler.schedule().request_frame);

    assert!(tick(&mut tree, &mut scheduler, 50)?);
    let [red, _, _, _] = tree.style(id)?.background.to_srgb();
    assert!((0.0..1.0).contains(&red));
    let Length::Points(padding) = tree.style(id)?.layout.padding.left else {
        unreachable!("padding must remain in points");
    };
    assert!(padding > 0.0 && padding < 12.0);
    assert!(scheduler.schedule().request_frame);

    assert!(tick(&mut tree, &mut scheduler, 170)?);
    assert_eq!(tree.style(id)?.background, light());
    assert_eq!(
        tree.style(id)?.layout.padding,
        Edges::all(Length::Points(12.0))
    );
    assert_eq!(tree.frame_demand(), FrameDemand::default());
    assert!(!scheduler.schedule().request_frame);
    assert!(!tick(&mut tree, &mut scheduler, 180)?);
    Ok(())
}

#[test]
fn automatic_state_motion_eases_out_in_eighty_milliseconds_or_snaps() -> TestResult {
    for reduced in [false, true] {
        let mut tree = UiTree::new()?;
        tree.set_theme_fallback(Theme::from_linear_toml(
            "version = 1\n[rules.button.hovered]\nopacity = 0.5",
        )?)?;
        tree.set_system_preferences(SystemPreferences {
            reduced_motion: Some(reduced),
            ..Default::default()
        })?;
        tree.mount(
            tree.root(),
            node().theme_type("button").style_patch(StylePatch {
                background: Some(dark()),
                layout: LayoutPatch {
                    width: Some(Length::Points(60.0)),
                    height: Some(Length::Points(40.0)),
                    ..Default::default()
                },
                ..Default::default()
            }),
        )?;
        tree.paint(VIEW, 1.0)?;
        tree.dispatch(&moving_at(10), VIEW, |_, _, _| {})?;
        assert_eq!(tree.frame_demand().style_animation, !reduced);
        if !reduced {
            assert!(tree.advance_style_transitions(ms(50))?);
            assert_eq!(background_composite(&tree.paint(VIEW, 1.0)?)?.1, 0.625);
            assert!(tree.advance_style_transitions(ms(89))?);
            assert!(tree.frame_demand().style_animation);
            assert!(tree.advance_style_transitions(ms(90))?);
        }
        assert_eq!(background_composite(&tree.paint(VIEW, 1.0)?)?.1, 0.5);
        assert_eq!(tree.frame_demand(), FrameDemand::default());
    }
    Ok(())
}

#[test]
fn custom_frame_path_anchors_after_idle_and_steps_discrete_properties_immediately() -> TestResult {
    let mut tree = UiTree::new()?;
    let id = tree.append(tree.root(), base())?;
    tree.paint(VIEW, 1.0)?;
    assert!(!tree.advance_style_transitions(ms(1))?);
    let mut target = base();
    target.layout.width = Length::Points(100.0);
    target.layout.height = Length::Percent(0.5);
    target.layout.align_self = Some(Alignment::End);
    target.background = light();
    target.transform = Affine::new([2.0, 0.5, -0.5, 1.5, 20.0, 10.0]);
    target.opacity = 0.5;
    assert!(tree.transition_style(id, target.clone(), TIMED)?);
    assert_eq!(tree.style(id)?.layout.width, Length::Points(60.0));
    assert_eq!(tree.style(id)?.layout.height, Length::Percent(0.5));
    assert_eq!(tree.style(id)?.layout.align_self, Some(Alignment::End));
    assert_eq!(tree.style(id)?.background, dark());
    assert!(!tree.advance_style_transitions(ms(10_000))?);
    assert!(tree.advance_style_transitions(ms(10_050))?);
    assert_eq!(
        tree.style(id)?.transform.coefficients(),
        [1.5, 0.25, -0.25, 1.25, 10.0, 5.0],
    );
    assert_eq!(tree.style(id)?.opacity, 0.75);
    tree.paint(VIEW, 1.0)?;
    assert!((tree.bounds(id)?.size().width() - 80.0).abs() < 0.01);
    assert!(!tree.advance_style_transitions(ms(10_040))?);
    assert!(!tree.advance_style_transitions(ms(10_050))?);
    assert!(tree.advance_style_transitions(ms(10_100))?);
    assert_eq!(tree.style(id)?, &target);
    assert!(tree.frame_demand().needs_paint);
    assert!(!tree.frame_demand().style_animation);
    Ok(())
}

#[test]
fn mounting_opt_out_and_reduced_motion_snap_at_the_correct_boundary() -> TestResult {
    let mut tree = UiTree::new()?;
    let id = tree.mount(
        tree.root(),
        node().style(base()).style_variant(
            StateVariant::Hovered,
            StylePatch {
                background: Some(light()),
                ..StylePatch::default()
            },
        ),
    )?;
    tree.dispatch(&moving_at(1), VIEW, |_, _, _| {})?;
    assert_eq!(tree.style(id)?.background, light());
    assert!(!tree.frame_demand().style_animation);
    tree.paint(VIEW, 1.0)?;

    let leave = |at| WindowEvent::PointerLeft { timestamp: ms(at) };
    tree.dispatch(&leave(20), VIEW, |_, _, _| {})?;
    assert!(tree.frame_demand().style_animation);
    assert!(tree.set_state_transitions_enabled(false)?);
    assert_eq!(tree.style(id)?.background, dark());
    assert!(!tree.frame_demand().style_animation);
    tree.dispatch(&moving_at(30), VIEW, |_, _, _| {})?;
    assert_eq!(tree.style(id)?.background, light());
    assert!(!tree.frame_demand().style_animation);
    tree.dispatch(&leave(40), VIEW, |_, _, _| {})?;
    tree.paint(VIEW, 1.0)?;

    assert_reduced_motion_snaps_pending_transition(&mut tree, id)
}

fn assert_reduced_motion_snaps_pending_transition(tree: &mut UiTree, id: NodeId) -> TestResult {
    let mut target = base();
    target.layout.width = Length::Points(160.0);
    assert!(tree.transition_style(id, target.clone(), TIMED)?);
    assert!(!tree.advance_style_transitions(ms(50))?);
    assert!(tree.advance_style_transitions(ms(80))?);
    tree.paint(VIEW, 1.0)?;
    assert!(tree.frame_demand().style_animation);
    let mut scheduler = Scheduler::default();
    scheduler.set_ui_frame_demand(tree.frame_demand());
    assert!(scheduler.schedule().request_frame);

    tree.dispatch(
        &WindowEvent::PreferencesChanged {
            preferences: SystemPreferences {
                reduced_motion: Some(true),
                ..SystemPreferences::default()
            },
        },
        VIEW,
        |_, _, _| {},
    )?;
    assert_eq!(tree.style(id)?, &target);
    assert!(tree.reduced_motion());
    assert!(tree.frame_demand().needs_paint);
    assert!(!tree.frame_demand().style_animation);
    assert!(tick(tree, &mut scheduler, 90)?);
    assert!(!scheduler.schedule().request_frame);
    assert!(!UiTree::new()?.reduced_motion());
    assert!(!tree.set_reduced_motion_policy(ReducedMotionPolicy::Always)?);
    tree.set_system_preferences(SystemPreferences::default())?;
    assert!(tree.reduced_motion());
    assert!(tree.transition_style(id, base(), TIMED)?);
    assert_eq!(tree.style(id)?, &base());
    assert!(!tree.frame_demand().style_animation);
    Ok(())
}

#[test]
fn queued_transition_retargets_with_velocity_and_cleanup_retires_demand() -> TestResult {
    let mut tree = UiTree::new()?;
    let id = tree.append(tree.root(), base())?;
    tree.paint(VIEW, 1.0)?;
    let mut expanded = base();
    expanded.layout.width = Length::Points(180.0);
    tree.set_pointer_handler(id, move |event, _, commands| {
        if event.kind == oxiview_core::PointerEventKind::Move {
            commands.transition_style(id, expanded.clone(), MotionSpec::Spring(Spring::default()));
        }
    })?;
    tree.dispatch(&moving_at(10), VIEW, |_, _, _| {})?;
    assert!(tree.frame_demand().style_animation);
    assert!(tree.advance_style_transitions(ms(50))?);
    let before = tree.style(id)?.layout.width;
    assert!(tree.transition_style(id, base(), MotionSpec::Spring(Spring::default()))?);
    assert_eq!(tree.style(id)?.layout.width, before);
    assert!(tree.advance_style_transitions(ms(51))?);
    let (Length::Points(before), Length::Points(after)) = (before, tree.style(id)?.layout.width)
    else {
        unreachable!("width must remain in points");
    };
    assert!(
        after > before,
        "incoming spring velocity should survive the reversal"
    );
    tree.remove(id)?;
    assert!(!tree.frame_demand().style_animation);

    let id = tree.append(tree.root(), base())?;
    let mut target = base();
    target.opacity = 0.5;
    assert!(tree.transition_style(id, target, TIMED)?);
    tree.dispatch(&WindowEvent::Destroyed, VIEW, |_, _, _| {})?;
    assert_eq!(tree.frame_demand(), FrameDemand::default());
    Ok(())
}

#[test]
fn transform_and_opacity_samples_reuse_the_compositing_path() -> TestResult {
    let mut tree = UiTree::new()?;
    let mut fonts = TextSystem::without_system_fonts();
    fonts.register_font(include_bytes!("../../oxiview-text/tests/fonts/NotoSans.ttf").to_vec())?;
    tree.set_text_system(Rc::new(RefCell::new(fonts)));
    let mut initial_style = base();
    initial_style.layout.height = Length::Auto;
    let text_style = TextStyle {
        family: Some("Noto Sans".into()),
        ..TextStyle::default()
    };
    let id = tree.mount(
        tree.root(),
        text("Motion", text_style).style(initial_style.clone()),
    )?;
    let initial = tree.paint(VIEW, 1.0)?;
    let content = tree
        .painted_content_node(id)
        .ok_or("missing text content")?;
    let before = tree.diagnostics();
    assert!(before.measured_nodes > 0);
    let mut target = initial_style;
    target.transform = Affine::new([2.0, 0.5, -0.5, 1.5, 20.0, 10.0]);
    target.opacity = 0.5;
    assert!(tree.transition_style(id, target.clone(), TIMED)?);
    assert_eq!(tree.style(id)?, &target);
    assert!(!tree.frame_demand().needs_paint);
    assert!(!tree.advance_style_transitions(ms(10))?);
    assert!(tree.advance_style_transitions(ms(60))?);
    let middle = tree.paint(VIEW, 1.0)?;
    assert_eq!(
        background_composite(&middle)?,
        (Affine::new([1.5, 0.25, -0.25, 1.25, 10.0, 5.0]), 0.75),
    );
    assert_eq!(tree.style(id)?, &target);
    assert_eq!(tree.painted_content_node(id), Some(content));
    assert!(std::ptr::eq(
        initial.scene.content(content)?,
        middle.scene.content(content)?,
    ));
    assert_eq!(background_composite(&initial)?, (Affine::IDENTITY, 1.0));
    assert!(tree.advance_style_transitions(ms(110))?);
    let terminal = tree.paint(VIEW, 1.0)?;
    assert_eq!(
        background_composite(&terminal)?,
        (target.transform, target.opacity),
    );
    assert_eq!(tree.style(id)?, &target);
    assert_eq!(tree.frame_demand(), FrameDemand::default());
    assert_eq!(
        tree.diagnostics(),
        oxiview_core::UiDiagnostics {
            scene_updates: before.scene_updates + 2,
            ..before
        },
    );
    Ok(())
}

fn background_composite(
    painted: &PaintedScene,
) -> Result<(Affine, f64), Box<dyn std::error::Error>> {
    let mut opacity = Vec::new();
    for node in painted.scene.encode(painted.root)?.nodes {
        match node {
            EncodedNode::BeginOpacity(value) => opacity.push(value),
            EncodedNode::EndOpacity => {
                opacity.pop();
            }
            EncodedNode::Draw {
                primitive: Primitive::Fill(_, _, Brush::Solid(color)),
                transform,
                ..
            } if color == dark() => return Ok((transform, opacity.iter().product())),
            _ => {}
        }
    }
    Err("missing motion test background".into())
}

fn shift(x: f64) -> Affine {
    Affine::new([1.0, 0.0, 0.0, 1.0, x, 0.0])
}

#[test]
fn composite_retarget_preserves_velocity_and_set_style_keeps_explicit_override() -> TestResult {
    let mut tree = UiTree::new()?;
    let id = tree.append(tree.root(), base())?;
    tree.paint(VIEW, 1.0)?;
    let mut target = base();
    target.transform = shift(40.0);
    target.opacity = 0.5;
    let spring = MotionSpec::Spring(Spring::default());
    assert!(tree.transition_style(id, target, spring)?);
    assert!(!tree.advance_style_transitions(ms(10))?);
    assert!(tree.advance_style_transitions(ms(50))?);
    let before = background_composite(&tree.paint(VIEW, 1.0)?)?;

    let explicit = (shift(70.0), 0.25);
    tree.set_composite(id, explicit.0, explicit.1)?;
    let masked = tree.paint(VIEW, 1.0)?;
    assert_eq!(background_composite(&masked)?, explicit);
    assert!(tree.transition_style(id, base(), spring)?);
    assert!(!tree.advance_style_transitions(ms(51))?);
    assert!(!tree.frame_demand().needs_paint);
    tree.clear_composite(id)?;
    let after = background_composite(&tree.paint(VIEW, 1.0)?)?;
    assert!(after.0.coefficients()[4] > before.0.coefficients()[4]);
    assert!(after.1 < before.1);

    tree.set_composite(id, explicit.0, explicit.1)?;
    tree.paint(VIEW, 1.0)?;
    let mut replacement = base();
    replacement.transform = shift(12.0);
    replacement.opacity = 0.625;
    assert!(!tree.set_style(id, replacement.clone())?);
    assert_eq!(tree.frame_demand(), FrameDemand::default());
    assert!(!tree.advance_style_transitions(ms(200))?);
    assert_eq!(tree.paint(VIEW, 1.0)?.scene, masked.scene);
    tree.clear_composite(id)?;
    assert_eq!(
        background_composite(&tree.paint(VIEW, 1.0)?)?,
        (replacement.transform, replacement.opacity),
    );
    assert_eq!(tree.style(id)?, &replacement);
    Ok(())
}

#[test]
fn mixed_retarget_takes_over_from_the_current_composite_sample() -> TestResult {
    let mut tree = UiTree::new()?;
    let id = tree.append(tree.root(), base())?;
    tree.paint(VIEW, 1.0)?;
    let mut target = base();
    target.transform = shift(40.0);
    target.opacity = 0.5;
    assert!(tree.transition_style(id, target, TIMED)?);
    assert!(!tree.advance_style_transitions(ms(10))?);
    assert!(tree.advance_style_transitions(ms(60))?);
    let current = (shift(20.0), 0.75);
    assert_eq!(background_composite(&tree.paint(VIEW, 1.0)?)?, current);

    let mut target = base();
    target.layout.width = Length::Points(100.0);
    target.transform = shift(-20.0);
    assert!(tree.transition_style(id, target.clone(), TIMED)?);
    assert_eq!(
        (tree.style(id)?.transform, tree.style(id)?.opacity),
        current
    );
    assert!(!tree.frame_demand().needs_paint);
    assert!(tree.advance_style_transitions(ms(110))?);
    assert_eq!(tree.style(id)?.layout.width, Length::Points(60.0));
    let mixed_frame = tree.paint(VIEW, 1.0)?;
    let mixed_sample = (tree.style(id)?.transform, tree.style(id)?.opacity);
    assert_ne!(mixed_sample, current);
    assert_eq!(background_composite(&mixed_frame)?, mixed_sample);
    assert!(tree.advance_style_transitions(ms(160))?);
    assert_eq!(tree.style(id)?.layout.width, Length::Points(80.0));
    assert!(tree.advance_style_transitions(ms(210))?);
    assert_eq!(tree.style(id)?, &target);
    assert!(!tree.frame_demand().style_animation);
    Ok(())
}

#[test]
fn themed_composite_transitions_snap_on_theme_revision_and_reduced_motion() -> TestResult {
    let mut tree = UiTree::new()?;
    let theme = |opacity| {
        Theme::from_toml(&format!(
            "version = 1\n[rules.button.hovered]\nopacity = {opacity}",
        ))
    };
    tree.set_theme(theme(0.5)?)?;
    let id = tree.mount(
        tree.root(),
        node()
            .theme_type("button")
            .style_patch(StylePatch {
                background: Some(dark()),
                layout: LayoutPatch {
                    width: Some(Length::Points(60.0)),
                    height: Some(Length::Points(40.0)),
                    ..LayoutPatch::default()
                },
                ..StylePatch::default()
            })
            .style_variant(
                StateVariant::Hovered,
                StylePatch {
                    transform: Some(shift(40.0)),
                    ..StylePatch::default()
                },
            ),
    )?;
    tree.paint(VIEW, 1.0)?;
    tree.dispatch(&moving_at(10), VIEW, |_, _, _| {})?;
    assert!(tree.advance_style_transitions(ms(50))?);
    let (transform, opacity) = background_composite(&tree.paint(VIEW, 1.0)?)?;
    assert!((0.0..40.0).contains(&transform.coefficients()[4]));
    assert!((0.5..1.0).contains(&opacity));
    assert!(tree.set_theme(theme(0.25)?)?);
    assert!(!tree.frame_demand().style_animation);
    assert_eq!(
        background_composite(&tree.paint(VIEW, 1.0)?)?,
        (shift(40.0), 0.25),
    );

    tree.dispatch(
        &WindowEvent::PointerLeft { timestamp: ms(60) },
        VIEW,
        |_, _, _| {},
    )?;
    assert!(tree.advance_style_transitions(ms(100))?);
    tree.paint(VIEW, 1.0)?;
    assert!(tree.set_reduced_motion_policy(ReducedMotionPolicy::Always)?);
    assert!(!tree.frame_demand().style_animation);
    assert_eq!(
        background_composite(&tree.paint(VIEW, 1.0)?)?,
        (Affine::IDENTITY, 1.0)
    );
    assert_eq!(tree.style(id)?, &base());
    Ok(())
}
