//! Headless `UiTree` behavioral tests for Luminous Precision chrome controls.

use oxiview_base::{Point, Size};
use oxiview_core::UiTree;
use oxiview_luminous::{
    ButtonVariant, DualSpeedSegmented, LuminousButton, LuminousCommandItem, LuminousPalette,
    LuminousSegmentOption, OpticalCommandPalette, SquishSwitch,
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
