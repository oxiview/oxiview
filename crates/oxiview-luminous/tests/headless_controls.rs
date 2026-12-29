//! Headless `UiTree` behavioral tests for Luminous Precision chrome controls.

use oxiview_base::{Affine, Point, Size};
use oxiview_core::{NodeId, ReducedMotionPolicy, UiError, UiTree, node};
use oxiview_luminous::{
    ButtonVariant, DualSpeedSegmented, LuminousAppearance, LuminousButton, LuminousCommandItem,
    LuminousPalette, LuminousSegmentOption, OpticalCommandPalette, ProximityRimCard, SquishSwitch,
};
use oxiview_platform::{KeyCode, KeyModifiers, LogicalKey, PointerButton, WindowEvent};
use oxiview_reactive::signal;
use std::{cell::Cell, rc::Rc, time::Duration};

const VIEWPORT: Size = Size::new(800.0, 600.0);

fn key_down(code: KeyCode, at_ms: u64) -> WindowEvent {
    WindowEvent::Key {
        code,
        logical: LogicalKey::Named(code),
        modifiers: KeyModifiers::default(),
        pressed: true,
        repeat: false,
        timestamp: Duration::from_millis(at_ms),
    }
}

fn pointer_button(x: f64, y: f64, pressed: bool, at_ms: u64) -> WindowEvent {
    WindowEvent::PointerButton {
        button: PointerButton::Primary,
        pressed,
        position: Point::new(x, y),
        timestamp: Duration::from_millis(at_ms),
    }
}

#[test]
fn dual_speed_segmented_uses_spring_on_pointer_and_zero_ms_snap_on_arrows() {
    let mut tree = UiTree::new().expect("ui tree");
    let palette = LuminousPalette::default();
    let selected = signal(0usize).expect("selected signal");
    let control = DualSpeedSegmented::new(
        palette,
        "Mode",
        selected,
        vec![
            LuminousSegmentOption::new("live", "Live"),
            LuminousSegmentOption::new("burst", "Burst"),
            LuminousSegmentOption::new("calm", "Calm"),
        ],
    )
    .expect("segmented control");

    let root = tree.root();
    let track_id = tree.mount(root, control.view()).expect("mount segmented");
    tree.layout(VIEWPORT).expect("initial layout");

    // Keyboard ArrowRight must snap immediately (0 ms lock).
    tree.focus(track_id).expect("focus track");
    let _ = tree
        .dispatch(&key_down(KeyCode::ArrowRight, 10), VIEWPORT, |_, _, _| {})
        .expect("arrow right");
    assert_eq!(selected.get().expect("read selected"), 1);

    // ArrowLeft snaps back to 0.
    let _ = tree
        .dispatch(&key_down(KeyCode::ArrowLeft, 20), VIEWPORT, |_, _, _| {})
        .expect("arrow left");
    assert_eq!(selected.get().expect("read selected"), 0);

    // Pointer click on third option selects index 2 via spring glide.
    let children = tree.children(track_id).expect("track children").to_vec();
    let [x0, y0, x1, y1] = tree
        .bounds(children[3])
        .expect("third option bounds")
        .edges();
    let cx = (x0 + x1) * 0.5;
    let cy = (y0 + y1) * 0.5;
    let _ = tree
        .dispatch(&pointer_button(cx, cy, true, 30), VIEWPORT, |_, _, _| {})
        .expect("click third option");
    assert_eq!(selected.get().expect("read selected"), 2);
}

#[test]
fn luminous_button_invokes_click_and_morphs_reactive_label() {
    let mut tree = UiTree::new().expect("ui tree");
    let palette = LuminousPalette::default();
    let label = signal("Commit Frame".to_owned()).expect("label signal");
    let clicks = Rc::new(Cell::new(0usize));
    let clicks_cb = Rc::clone(&clicks);
    let label_cb = label;

    let btn = LuminousButton::reactive(palette, label)
        .variant(ButtonVariant::Secondary)
        .magnetic(true)
        .on_click(move || {
            clicks_cb.set(clicks_cb.get() + 1);
            let _ = label_cb.set("Compiling WGSL".to_owned());
        });

    let root = tree.root();
    let btn_id = tree.mount(root, btn.view()).expect("mount button");
    tree.layout(VIEWPORT).expect("layout");
    let [x0, y0, x1, y1] = tree.bounds(btn_id).expect("button bounds").edges();
    let cx = (x0 + x1) * 0.5;
    let cy = (y0 + y1) * 0.5;

    let _ = tree
        .dispatch(&pointer_button(cx, cy, true, 10), VIEWPORT, |_, _, _| {})
        .expect("down");
    let _ = tree
        .dispatch(&pointer_button(cx, cy, false, 20), VIEWPORT, |_, _, _| {})
        .expect("up");

    assert_eq!(clicks.get(), 1);
    assert_eq!(label.get().expect("label"), "Compiling WGSL");
}

#[test]
fn squish_switch_elongates_knob_on_press_and_toggles_on_release() {
    let mut tree = UiTree::new().expect("ui tree");
    let palette = LuminousPalette::default();
    let checked = signal(false).expect("checked signal");
    let switch = SquishSwitch::new(palette, "Reduce Motion", checked);
    let root = tree.root();
    let switch_id = tree.mount(root, switch.view()).expect("mount switch");
    tree.layout(VIEWPORT).expect("layout");

    let knob_id = tree.children(switch_id).expect("children")[0];
    let rest_w = tree
        .bounds(knob_id)
        .expect("rest knob bounds")
        .size()
        .width();
    assert!(
        (rest_w - 16.0).abs() < 0.5,
        "expected 16pt knob, got {rest_w}"
    );

    let [x0, y0, x1, y1] = tree.bounds(switch_id).expect("switch bounds").edges();
    let cx = (x0 + x1) * 0.5;
    let cy = (y0 + y1) * 0.5;

    let _ = tree
        .dispatch(&pointer_button(cx, cy, true, 10), VIEWPORT, |_, _, _| {})
        .expect("down");
    tree.layout(VIEWPORT).expect("layout pressed");
    let squish_w = tree
        .bounds(knob_id)
        .expect("squished knob bounds")
        .size()
        .width();
    assert!(
        (squish_w - 20.0).abs() < 0.5,
        "expected 20pt squished knob, got {squish_w}"
    );

    let _ = tree
        .dispatch(&pointer_button(cx, cy, false, 25), VIEWPORT, |_, _, _| {})
        .expect("up");
    assert!(checked.get().expect("checked toggled"));
}

#[test]
fn optical_command_palette_filters_and_navigates_with_zero_ms_arrows() {
    let mut tree = UiTree::new().expect("ui tree");
    let palette = LuminousPalette::default();
    let open = signal(true).expect("open signal");
    let executed = Rc::new(Cell::new(0usize));
    let exec_1 = Rc::clone(&executed);
    let exec_2 = Rc::clone(&executed);
    let exec_3 = Rc::clone(&executed);

    let cmd = OpticalCommandPalette::new(
        palette,
        open,
        vec![
            LuminousCommandItem::new("theme.dark", "Switch to Obsidian Dark", move || {
                exec_1.set(1);
            })
            .shortcut("⇧⌘D"),
            LuminousCommandItem::new("theme.light", "Switch to Porcelain Light", move || {
                exec_2.set(2);
            })
            .shortcut("⇧⌘L"),
            LuminousCommandItem::new("profiler.open", "Open Frame Profiler", move || {
                exec_3.set(3);
            }),
        ],
    )
    .expect("command palette");

    let root = tree.root();
    let _palette_id = tree.mount(root, cmd.view()).expect("mount palette");
    tree.layout(VIEWPORT).expect("layout");

    // Initially focused on search editor; ArrowDown moves to index 1 immediately (0 ms).
    let _ = tree
        .dispatch(&key_down(KeyCode::ArrowDown, 10), VIEWPORT, |_, _, _| {})
        .expect("arrow down");
    let _ = tree
        .dispatch(&key_down(KeyCode::Enter, 20), VIEWPORT, |_, _, _| {})
        .expect("enter");

    assert_eq!(executed.get(), 2);
    assert!(!open.get().expect("closed after execute"));
}

fn hover_card(tree: &mut UiTree, id: NodeId, at_ms: u64) -> Result<(), UiError> {
    let [x, y, _, _] = tree.bounds(id)?.edges();
    let _ = tree.dispatch(
        &WindowEvent::PointerMoved {
            position: Point::new(x + 5.0, y + 5.0),
            timestamp: Duration::from_millis(at_ms),
        },
        VIEWPORT,
        |_, _, _| {},
    )?;
    tree.advance_style_transitions(Duration::from_millis(at_ms + 96))?;
    Ok(())
}

#[test]
fn rim_card_default_hover_lights_edges_without_moving_content() {
    for appearance in [
        LuminousAppearance::ObsidianDark,
        LuminousAppearance::PorcelainLight,
    ] {
        let mut tree = UiTree::new().expect("tree");
        let palette = LuminousPalette::for_appearance(appearance, 238.0);
        let card = ProximityRimCard::new(palette, node());
        let id = tree.mount(tree.root(), card.view()).expect("mount");
        tree.layout(VIEWPORT).expect("layout");
        let resting = tree.style(id).expect("resting").clone();
        hover_card(&mut tree, id, 16).expect("hover card");
        let style = tree.style(id).expect("hovered");
        assert!(style.border_gradient.is_some() && style.background_gradient.is_some());
        assert_eq!(style.transform, Affine::IDENTITY);
        assert!(!tree.frame_demand().style_animation);
        let _ = tree
            .dispatch(
                &WindowEvent::PointerLeft {
                    timestamp: Duration::from_millis(128),
                },
                VIEWPORT,
                |_, _, _| {},
            )
            .expect("leave");
        assert_eq!(tree.style(id).expect("restored"), &resting);
        assert!(!tree.frame_demand().style_animation);
    }
}

#[test]
fn rim_card_opt_in_tilt_returns_to_rest_and_respects_reduced_motion() {
    let mut tree = UiTree::new().expect("tree");
    let card = ProximityRimCard::new(LuminousPalette::default(), node()).tilt(true);
    let id = tree.mount(tree.root(), card.view()).expect("mount");
    tree.layout(VIEWPORT).expect("layout");
    hover_card(&mut tree, id, 16).expect("hover card");
    assert_ne!(tree.style(id).expect("tilted").transform, Affine::IDENTITY);
    let _ = tree
        .dispatch(
            &WindowEvent::PointerLeft {
                timestamp: Duration::from_millis(128),
            },
            VIEWPORT,
            |_, _, _| {},
        )
        .expect("leave");
    tree.advance_style_transitions(Duration::from_millis(1600))
        .expect("settle");
    assert_eq!(tree.style(id).expect("resting").transform, Affine::IDENTITY);
    assert!(!tree.frame_demand().style_animation);
    hover_card(&mut tree, id, 1700).expect("hover card");
    tree.set_reduced_motion_policy(ReducedMotionPolicy::Always)
        .expect("reduce motion");
    tree.advance_style_transitions(Duration::from_millis(1812))
        .expect("stop tilt");
    assert_eq!(tree.style(id).expect("reduced").transform, Affine::IDENTITY);
    hover_card(&mut tree, id, 1900).expect("hover card");
    let style = tree.style(id).expect("reduced hover");
    assert_eq!(style.transform, Affine::IDENTITY);
    assert!(style.border_gradient.is_some());
    assert!(!tree.frame_demand().style_animation);
}

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn dispatch(tree: &mut UiTree, event: WindowEvent) -> TestResult {
    let report = tree.dispatch(&event, VIEWPORT, |_, _, _| {})?;
    for batch in report.reports {
        for outcome in batch.outcomes {
            outcome.result?;
        }
    }
    tree.layout(VIEWPORT)?;
    Ok(())
}

fn edit(tree: &mut UiTree, edit: oxiview_platform::TextInputEdit, at: u64) -> TestResult {
    use oxiview_platform::TextInputEvent;
    let snapshot = tree
        .focused_text_input_snapshot(VIEWPORT)?
        .ok_or("missing search editor")?;
    tree.apply_text_input_event(
        TextInputEvent {
            session: snapshot.session,
            revision: snapshot.revision,
            sequence: snapshot.acknowledged + 1,
            timestamp: Duration::from_millis(at),
            edit,
        },
        VIEWPORT,
    )?;
    tree.flush_updates(VIEWPORT, |_, _, _| {})?;
    tree.layout(VIEWPORT)?;
    Ok(())
}

#[test]
fn segmented_initial_layout_and_resize_keep_the_thumb_on_the_selected_option() -> TestResult {
    let mut tree = UiTree::new()?;
    let control = DualSpeedSegmented::new(
        LuminousPalette::default(),
        "Mode",
        signal(1usize)?,
        vec![
            LuminousSegmentOption::new("live", "Continuous frame stream"),
            LuminousSegmentOption::new("burst", "Burst on demand"),
            LuminousSegmentOption::new("calm", "Idle while settled"),
        ],
    )?;
    let track = tree.mount(tree.root(), control.view())?;
    let thumb = tree.children(track)?[0];
    let option = tree.children(track)?[2];
    for width in [800.0, 282.0, 640.0] {
        tree.layout(Size::new(width, 100.0))?;
        let [x, _, right, _] = tree.bounds(thumb)?.edges();
        let [left, _, end, _] = tree.bounds(option)?.edges();
        assert!(right - x > 24.0);
        assert!(
            (x - left).abs() < 0.01 && (right - end).abs() < 0.01,
            "thumb {x}..{right} vs option {left}..{end}"
        );
    }
    Ok(())
}

#[test]
fn scroll_area_tracks_programmatic_offsets_wheel_and_overflow_changes() -> TestResult {
    use oxiview_luminous::LuminousScrollArea;
    use oxiview_style::{LayoutStyle, Length, Style};
    let mut tree = UiTree::new()?;
    let area = LuminousScrollArea::new(LuminousPalette::default());
    let content = node().style(Style {
        layout: LayoutStyle {
            height: Length::Points(2400.0),
            width: Length::Percent(1.0),
            ..Default::default()
        },
        ..Default::default()
    });
    tree.mount(tree.root(), area.vertical("Samples", content))?;
    let thumb = area.thumb_node().ok_or("missing thumb")?;
    let vp = area.viewport_node().ok_or("missing viewport")?;
    tree.layout(VIEWPORT)?;
    let first = tree.bounds(thumb)?;
    assert!((first.size().height() - 148.5).abs() < 0.1, "{first:?}");
    tree.set_scroll_offset(vp, Point::new(0.0, 760.0))?;
    tree.layout(VIEWPORT)?;
    let presented_y = |tree: &UiTree| -> TestResult<f64> {
        Ok(tree
            .style(thumb)?
            .transform
            .transform_point(tree.bounds(thumb)?.origin())
            .y())
    };
    let next = presented_y(&tree)?;
    assert!(next > first.origin().y() + 100.0);
    assert_eq!(tree.bounds(thumb)?, first);
    dispatch(
        &mut tree,
        WindowEvent::Wheel {
            position: Point::new(200.0, 260.0),
            delta_x: 0.0,
            delta_y: 210.0,
            timestamp: Duration::from_millis(10),
        },
    )?;
    assert!(presented_y(&tree)? > next);
    tree.layout(Size::new(800.0, 3000.0))?;
    assert_eq!(tree.style(thumb)?.layout.height, Length::Points(0.0));
    tree.layout(VIEWPORT)?;
    assert_eq!(tree.bounds(thumb)?, first);
    Ok(())
}

#[test]
fn command_palette_scrolls_to_selection_and_respects_preedit_and_invoker() -> TestResult {
    use oxiview_luminous::OpticalCommandPalette;
    use oxiview_platform::{TextCommitKind, TextInputEdit};
    let mut tree = UiTree::new()?;
    let open = signal(false)?;
    let executed = Rc::new(Cell::new(None));
    let items = (0..9)
        .map(|index| {
            let result = Rc::clone(&executed);
            LuminousCommandItem::new(index.to_string(), format!("View {index}"), move || {
                result.set(Some(index));
            })
        })
        .collect();
    let palette = LuminousPalette::default();
    let invoker = tree.mount(
        tree.root(),
        LuminousButton::new(palette, "Commands")
            .on_click(move || {
                let _ = open.set(true);
            })
            .view(),
    )?;
    let dialog = tree.mount(
        tree.root(),
        OpticalCommandPalette::new(palette, open, items)?.view(),
    )?;
    tree.layout(VIEWPORT)?;
    tree.focus(invoker)?;
    dispatch(&mut tree, key_down(KeyCode::Enter, 10))?;
    let panel = tree.children(dialog)?[0];
    let list = tree.children(panel)?[1];
    let pill = tree.children(list)?[0];
    assert_eq!(tree.style(dialog)?.background.to_srgb()[3], 0.0);
    assert_eq!(
        tree.overlay(dialog)?.ok_or("missing overlay")?.scrim,
        Some(palette.scrim)
    );
    assert_eq!(tree.scroll_max_offset(list)?.y(), 38.0);
    let first_row = tree.children(tree.children(list)?[1])?[0];
    let label = tree.children(first_row)?[0];
    let order = tree.inspect(Default::default()).nodes;
    let pill_index = order
        .iter()
        .position(|n| n.id == pill)
        .ok_or("hidden pill")?;
    let label_index = order
        .iter()
        .position(|n| n.id == label)
        .ok_or("hidden label")?;
    assert!(label_index > pill_index);
    for at in 11..19 {
        let mut event = key_down(KeyCode::ArrowDown, at);
        if let WindowEvent::Key { repeat, .. } = &mut event {
            *repeat = at > 11;
        }
        dispatch(&mut tree, event)?;
    }
    let last = tree.children(tree.children(list)?[1])?[8];
    assert_eq!(tree.bounds(pill)?, tree.bounds(last)?);
    assert_eq!(tree.bounds(pill)?.edges()[3], tree.bounds(list)?.edges()[3]);
    assert_eq!(tree.scroll_offset(list)?, tree.scroll_max_offset(list)?);
    edit(
        &mut tree,
        TextInputEdit::SetMarked {
            range: 0..0,
            text: "vi".into(),
            selection: 2..2,
        },
        20,
    )?;
    dispatch(&mut tree, key_down(KeyCode::ArrowUp, 21))?;
    dispatch(&mut tree, key_down(KeyCode::Enter, 22))?;
    assert!(open.get()? && executed.get().is_none());
    dispatch(&mut tree, key_down(KeyCode::Escape, 23))?;
    assert!(open.get()?);
    assert_eq!(tree.bounds(pill)?, tree.bounds(last)?);
    edit(
        &mut tree,
        TextInputEdit::Commit {
            range: 0..0,
            text: "View 5".into(),
            kind: TextCommitKind::Typing,
        },
        24,
    )?;
    assert_eq!(tree.scroll_offset(list)?, Point::default());
    assert_eq!(tree.scroll_max_offset(list)?, Point::default());
    assert_eq!(
        tree.bounds(pill)?,
        tree.bounds(tree.children(tree.children(list)?[1])?[5])?
    );
    dispatch(&mut tree, key_down(KeyCode::Enter, 26))?;
    assert_eq!(executed.get(), Some(5));
    assert!(!open.get()?);
    assert_eq!(tree.focused_node(), Some(invoker));
    Ok(())
}

fn painted_glass_width(tree: &mut UiTree) -> TestResult<f64> {
    use oxiview_scene::{Brush, EncodedNode, Primitive};
    let painted = tree.paint(VIEWPORT, 1.0)?;
    for draw in painted.scene.encode(painted.root)?.nodes {
        if let EncodedNode::Draw {
            transform,
            primitive: Primitive::Fill(rect, _, Brush::Solid(color)),
            ..
        } = draw
            && color == LuminousPalette::default().glass_fill
        {
            let [x, y, right, _] = rect.edges();
            return Ok(transform.transform_point(Point::new(right, y)).x()
                - transform.transform_point(Point::new(x, y)).x());
        }
    }
    Err("dialog glass was not painted".into())
}

#[test]
fn inspect_dialog_uses_one_scrim_and_retains_its_card_on_interruption() -> TestResult {
    use oxiview_luminous::FlipMorphDialog;
    let mut tree = UiTree::new()?;
    let palette = LuminousPalette::default();
    let open = signal(false)?;
    let source = tree.mount(
        tree.root(),
        ProximityRimCard::new(palette, node())
            .shared_layout_key("chart")
            .on_inspect(move || {
                let _ = open.set(true);
            })
            .view(),
    )?;
    let trigger = tree.children(source)?[1];
    let dialog = tree.mount(
        tree.root(),
        FlipMorphDialog::new(palette, open, "Chart", || Ok(node()))
            .shared_layout_key("chart")
            .view(),
    )?;
    tree.layout(VIEWPORT)?;
    tree.focus(trigger)?;
    assert!(tree.active_overlays().is_empty());
    assert!(tree.capture_shared_layout(source)?);
    dispatch(&mut tree, key_down(KeyCode::Enter, 10))?;
    assert!(open.get()?);
    let card = tree.children(dialog)?[0];
    assert_eq!(tree.active_overlays(), vec![dialog]);
    assert_eq!(tree.focused_node(), Some(card));
    assert_eq!(tree.style(dialog)?.background.to_srgb()[3], 0.0);
    assert_eq!(
        tree.overlay(dialog)?.ok_or("missing overlay")?.scrim,
        Some(palette.scrim)
    );
    assert_eq!(tree.bounds(card)?.size().width(), 520.0);
    tree.advance_style_transitions(Duration::from_millis(10))?;
    tree.advance_style_transitions(Duration::from_millis(11))?;
    let first = painted_glass_width(&mut tree)?;
    let source_width = tree.bounds(source)?.size().width();
    assert!(
        (first - source_width).abs() < 3.0,
        "start {first} vs {source_width}"
    );
    tree.advance_style_transitions(Duration::from_millis(48))?;
    let middle = painted_glass_width(&mut tree)?;
    let opacity = tree.style(dialog)?.opacity;
    assert!(opacity > 0.0 && opacity < 1.0, "opacity {opacity}");
    tree.advance_style_transitions(Duration::from_millis(900))?;
    assert_eq!(tree.style(dialog)?.opacity, 1.0);
    let end = painted_glass_width(&mut tree)?;
    assert!(
        first < middle && middle < end,
        "widths {first}, {middle}, {end}"
    );
    assert_eq!(end, 520.0);
    dispatch(&mut tree, key_down(KeyCode::Escape, 905))?;
    tree.advance_style_transitions(Duration::from_millis(970))?;
    assert!(tree.contains(card));
    open.set(true)?;
    tree.flush_updates(VIEWPORT, |_, _, _| {})?;
    tree.advance_style_transitions(Duration::from_millis(2000))?;
    assert_eq!(tree.children(dialog)?, &[card]);
    dispatch(&mut tree, pointer_button(4.0, 4.0, true, 2010))?;
    tree.advance_style_transitions(Duration::from_millis(2300))?;
    assert!(!open.get()? && !tree.contains(card));
    assert_eq!(tree.focused_node(), Some(trigger));
    tree.set_reduced_motion_policy(ReducedMotionPolicy::Always)?;
    dispatch(&mut tree, key_down(KeyCode::Enter, 2400))?;
    dispatch(&mut tree, key_down(KeyCode::Escape, 2420))?;
    assert!(tree.active_overlays().is_empty());
    assert_eq!(tree.focused_node(), Some(trigger));
    Ok(())
}

#[test]
fn dock_vector_tile_uses_keyboard_and_shows_an_unscaled_tooltip() -> TestResult {
    use oxiview_luminous::{DockItem, OpticalDock};
    use oxiview_widgets::IconName;
    let mut tree = UiTree::new()?;
    let count = Rc::new(Cell::new(0));
    let clicks = Rc::clone(&count);
    let item = DockItem::new("commands", "K", "Command palette", move || {
        clicks.set(clicks.get() + 1);
    })
    .icon(IconName::Command);
    let dock = tree.mount(
        tree.root(),
        OpticalDock::new(LuminousPalette::default(), vec![item]).view(),
    )?;
    tree.layout(VIEWPORT)?;
    let holder = tree.children(dock)?[0];
    let tile = tree.children(holder)?[0];
    let tooltip = tree.children(holder)?[1];
    tree.focus(tile)?;
    dispatch(&mut tree, key_down(KeyCode::Enter, 10))?;
    assert_eq!(count.get(), 1);
    let [left, top, right, bottom] = tree.bounds(tile)?.edges();
    let x = (left + right) * 0.5;
    let y = (top + bottom) * 0.5;
    dispatch(
        &mut tree,
        WindowEvent::PointerMoved {
            position: Point::new(x, y),
            timestamp: Duration::from_millis(15),
        },
    )?;
    tree.advance_style_transitions(Duration::from_millis(700))?;
    tree.layout(VIEWPORT)?;
    assert!(tree.style(tile)?.scale > 1.4);
    assert_eq!(tree.style(tooltip)?.scale, 1.0);
    assert_eq!(tree.style(tooltip)?.opacity, 1.0);
    assert!(tree.bounds(tooltip)?.edges()[3] < top - 16.0);
    dispatch(&mut tree, pointer_button(x, y, true, 710))?;
    dispatch(&mut tree, pointer_button(x, y, false, 720))?;
    assert_eq!(count.get(), 2);
    Ok(())
}

#[test]
fn button_activation_carries_pointer_and_key_time_and_cancels_outside_release() -> TestResult {
    let mut tree = UiTree::new()?;
    let at = Rc::new(Cell::new(Duration::ZERO));
    let activated = Rc::clone(&at);
    let button = LuminousButton::new(LuminousPalette::default(), "Activate")
        .on_activate(move |_, timestamp| {
            activated.set(timestamp);
            Ok(())
        })
        .view();
    let id = tree.mount(tree.root(), button)?;
    tree.layout(VIEWPORT)?;
    let [x, y, right, bottom] = tree.bounds(id)?.edges();
    let cx = (x + right) * 0.5;
    let cy = (y + bottom) * 0.5;
    dispatch(&mut tree, pointer_button(cx, cy, true, 1200))?;
    dispatch(&mut tree, pointer_button(right + 10.0, cy, false, 1216))?;
    assert_eq!(at.get(), Duration::ZERO);
    dispatch(&mut tree, pointer_button(cx, cy, true, 1300))?;
    dispatch(&mut tree, pointer_button(cx, cy, false, 1316))?;
    assert_eq!(at.get(), Duration::from_millis(1316));
    dispatch(&mut tree, key_down(KeyCode::Enter, 1600))?;
    assert_eq!(at.get(), Duration::from_millis(1600));
    Ok(())
}

#[test]
fn removing_a_hovered_grid_cancels_only_its_visual_bindings() -> TestResult {
    use oxiview_luminous::CursorGlowingGrid;

    let mut tree = UiTree::new()?;
    let visible = signal(true)?;
    let p = LuminousPalette::default();
    let branch = tree.mount(
        tree.root(),
        oxiview_core::show(visible, move || {
            Ok(ProximityRimCard::new(p, CursorGlowingGrid::new(p).view()).view())
        }),
    )?;
    tree.layout(VIEWPORT)?;
    let card = tree.children(branch)?[0];
    let grid = tree.children(card)?[0];
    let tile = tree.children(tree.children(grid)?[0])?[0];
    hover_card(&mut tree, tile, 16)?;
    assert!(tree.style(tile)?.border_gradient.is_some());
    visible.set(false)?;
    let reports = tree.flush_updates(VIEWPORT, |_, _, _| {})?.reports;
    assert!(!tree.contains(card));
    assert!(
        reports
            .iter()
            .flat_map(|b| &b.outcomes)
            .all(|o| o.result.is_ok())
    );
    assert!(reports.iter().map(|b| b.canceled_bindings).sum::<usize>() >= 5);

    // An explicit write to a dead generation must still be reported.
    tree.command_sender()
        .set_style(tile, oxiview_style::Style::default())?;
    let invalid = tree.flush_updates(VIEWPORT, |_, _, _| {})?;
    assert!(
        invalid
            .reports
            .iter()
            .flat_map(|b| &b.outcomes)
            .any(|o| o.node == Some(tile) && o.result == Err(UiError::StaleNode))
    );
    Ok(())
}
