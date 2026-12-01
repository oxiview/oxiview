//! Facade integration coverage. This crate depends only on `oxiview`.

mod sample {
    oxiview::oxi_module!("tests/sample.oxi");
}

use oxiview::desktop::{PhysicalSize, PointerButton, WindowEvent, WindowId};
use oxiview::headless::{HeadlessControl, HeadlessOutput, HeadlessPlatform, RgbaImage};
use oxiview::input::PointerEventKind;
use oxiview::style::linear::LinearPalette;
use oxiview::style::{Length, Position, Style};
use oxiview::text::{TextStyle, TextSystem};
use oxiview::widgets::controls::{Button, TextField};
use oxiview::window::{Brush, EncodedNode, FrameTiming, Primitive};
use oxiview::{
    AppError, AppWindow, Color, HostTurn, Point, Rect, Size, UiTree, View, WindowAttributes,
    WindowHost,
};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const WAIT: Duration = Duration::from_secs(5);
const INTERVAL: Duration = Duration::from_millis(10);
const VIEWPORT_WIDTH: f64 = 8.0;
const VIEWPORT_HEIGHT: f64 = 6.0;
const RED: [u8; 4] = [220, 32, 32, 255];
const GREEN: [u8; 4] = [32, 180, 64, 255];
const CARD: [u8; 4] = [18, 52, 86, 255];

mod props {
    /// Props used to exercise the facade derive.
    #[derive(oxiview::Props)]
    pub struct BadgeProps {
        /// Mark assigned by the caller.
        pub mark: u32,
        /// Value with a derive-supplied default.
        #[prop(default = 7)]
        pub extra: u32,
    }
}

pub use props::BadgeProps;

fn inline_badge(mark: u32) -> View {
    oxiview::view! {
        <Node style={sample::card(mark)}>
            <Node />
        </Node>
    }
}

fn embedded_badge() -> View {
    oxiview::oxi_view!("tests/badge.oxi")
}

fn text_of(error: impl std::fmt::Display) -> String {
    error.to_string()
}

fn label_style() -> TextStyle {
    TextStyle {
        family: Some("Noto Sans".into()),
        font_size: 12.0,
        ..TextStyle::default()
    }
}

fn fonts() -> Result<Rc<RefCell<TextSystem>>, String> {
    let mut system = TextSystem::without_system_fonts();
    let faces = system
        .register_font(include_bytes!("../../oxiview-text/tests/fonts/NotoSans.ttf").to_vec())
        .map_err(text_of)?;
    if faces == 0 {
        return Err("Noto Sans registered no faces".into());
    }
    Ok(Rc::new(RefCell::new(system)))
}

fn srgb_bytes(color: Color) -> [u8; 4] {
    let [red, green, blue, alpha] = color.to_srgb();
    [byte(red), byte(green), byte(blue), byte(alpha)]
}

fn byte(channel: f32) -> u8 {
    let scaled = (f64::from(channel) * 255.0).round();
    if !(0.0..=255.0).contains(&scaled) {
        return 0;
    }
    let whole = scaled as u16;
    u8::try_from(whole).unwrap_or(0)
}

fn finite_pixel(value: f64) -> Result<u32, String> {
    if !value.is_finite() || value < 0.0 || value > f64::from(u32::MAX) {
        return Err(format!("sample coordinate {value} is outside the image"));
    }
    Ok(value.floor() as u32)
}

fn pixel(image: &oxiview::headless::RgbaImage, x: u32, y: u32) -> Result<[u8; 4], String> {
    let start = (y as usize)
        .checked_mul(image.width() as usize)
        .and_then(|row| row.checked_add(x as usize))
        .and_then(|index| index.checked_mul(4))
        .ok_or_else(|| format!("pixel {x},{y} overflows"))?;
    let bytes = image.pixels().get(start..start + 4).ok_or_else(|| {
        format!(
            "pixel {x},{y} is outside {}x{}",
            image.width(),
            image.height()
        )
    })?;
    let mut sample = [0; 4];
    sample.copy_from_slice(bytes);
    Ok(sample)
}

fn sample_padding(image: &oxiview::headless::RgbaImage, bounds: Rect) -> Result<[u8; 4], String> {
    let origin = bounds.origin();
    let size = bounds.size();
    if size.width() < 16.0 || size.height() < 16.0 {
        return Err(format!(
            "control is too small to sample: {}x{}",
            size.width(),
            size.height()
        ));
    }
    pixel(
        image,
        finite_pixel(origin.x() + 6.0)?,
        finite_pixel(origin.y() + size.height() / 2.0)?,
    )
}

fn mount_badge(view: View, mark: u32) -> Result<(), String> {
    let mut tree = UiTree::new().map_err(text_of)?;
    let id = tree.mount(tree.root(), view).map_err(text_of)?;
    let style = tree.style(id).map_err(text_of)?;
    assert_eq!(
        style.background,
        Color::from_rgba8(CARD[0], CARD[1], CARD[2], CARD[3])
    );
    let opacity = if mark == 0 { 0.5 } else { 1.0 };
    assert_eq!(style.opacity, opacity);
    assert_eq!(tree.children(id).map_err(text_of)?.len(), 1);
    Ok(())
}

fn contains_fill(painted: &oxiview::window::PaintedScene, color: Color) -> Result<bool, String> {
    let encoded = painted.scene.encode(painted.root).map_err(text_of)?;
    Ok(encoded.nodes.iter().any(|draw| {
        matches!(
            draw,
            EncodedNode::Draw {
                primitive: Primitive::Fill(_, _, Brush::Solid(fill)),
                ..
            } if *fill == color
        )
    }))
}

fn window_config() -> WindowAttributes {
    WindowAttributes {
        title: "facade".into(),
        logical_size: Size::new(VIEWPORT_WIDTH, VIEWPORT_HEIGHT),
        resize_timeout: Duration::from_secs(1),
    }
}

fn cover(background: Color) -> Style {
    let mut style = Style {
        background,
        ..Style::default()
    };
    style.layout.position = Position::Absolute;
    style.layout.inset.left = Length::Points(0.0);
    style.layout.inset.top = Length::Points(0.0);
    style.layout.width = Length::Points(VIEWPORT_WIDTH);
    style.layout.height = Length::Points(VIEWPORT_HEIGHT);
    style
}

fn color(rgba: [u8; 4]) -> Color {
    Color::from_rgba8(rgba[0], rgba[1], rgba[2], rgba[3])
}

#[derive(Clone, Copy, Debug)]
enum Note {
    Event {
        kind: &'static str,
        viewport: Size,
        now: Duration,
    },
    Paint {
        viewport: Size,
        resized: bool,
    },
}

struct Probe {
    tx: Sender<Note>,
}

impl WindowHost for Probe {
    fn event(
        &mut self,
        event: &WindowEvent,
        _tree: &mut UiTree,
        turn: &mut HostTurn<'_>,
    ) -> Result<(), oxiview::window::Error> {
        let kind = match event {
            WindowEvent::PointerMoved { .. } => "pointer",
            WindowEvent::Resized { .. } => "resized",
            WindowEvent::ScaleFactorChanged { .. } => "scale",
            _ => "other",
        };
        let _ = self.tx.send(Note::Event {
            kind,
            viewport: turn.viewport,
            now: turn.now,
        });
        Ok(())
    }

    fn before_paint(
        &mut self,
        _tree: &mut UiTree,
        viewport: Size,
        resized: bool,
        _timing: FrameTiming,
    ) -> Result<(), oxiview::window::Error> {
        let _ = self.tx.send(Note::Paint { viewport, resized });
        Ok(())
    }
}

struct Running {
    driver: HeadlessControl,
    view_id: WindowId,
    view_output: HeadlessOutput,
    hosted_id: WindowId,
    hosted_output: HeadlessOutput,
    notes: Receiver<Note>,
    done: Receiver<Result<(), AppError>>,
    worker: Option<JoinHandle<()>>,
}

impl Running {
    fn start(notes: Receiver<Note>, windows: Vec<AppWindow>) -> Result<Self, String> {
        let (ready_tx, ready_rx) = mpsc::channel();
        let (done_tx, done_rx) = mpsc::channel();
        let worker = thread::Builder::new()
            .name("facade-headless".into())
            .spawn(move || {
                let result = match HeadlessPlatform::new(INTERVAL) {
                    Ok((platform, driver)) => oxiview::headless::run_headless_multi_window(
                        platform,
                        windows,
                        move |_context, outputs| {
                            ready_tx
                                .send((driver.clone(), outputs.to_vec()))
                                .map_err(|error| {
                                    oxiview::desktop::Error::OperationFailed(error.to_string())
                                })?;
                            Ok(())
                        },
                    ),
                    Err(error) => Err(AppError::Operation(error.to_string())),
                };
                let _ = done_tx.send(result);
            })
            .map_err(text_of)?;
        let ready = ready_rx.recv_timeout(WAIT);
        let (driver, outputs) = match ready {
            Ok(ready) => ready,
            Err(error) => {
                let run = done_rx.recv_timeout(WAIT);
                let _ = worker.join();
                return Err(match run {
                    Ok(Ok(())) => format!("runner finished before exposing windows: {error}"),
                    Ok(Err(run_error)) => run_error.to_string(),
                    Err(_) => format!("runner did not expose windows: {error}"),
                });
            }
        };
        if outputs.len() != 2 {
            for (id, _) in &outputs {
                let _ = driver.request_user_close(*id);
            }
            let _ = done_rx.recv_timeout(WAIT);
            let _ = worker.join();
            return Err(format!("expected 2 windows, found {}", outputs.len()));
        }
        let (view_id, view_output) = outputs[0].clone();
        let (hosted_id, hosted_output) = outputs[1].clone();
        Ok(Self {
            driver,
            view_id,
            view_output,
            hosted_id,
            hosted_output,
            notes,
            done: done_rx,
            worker: Some(worker),
        })
    }

    fn finish(&mut self) -> Result<(), String> {
        let Some(worker) = self.worker.take() else {
            return Ok(());
        };
        let _ = self.driver.request_user_close(self.view_id);
        let _ = self.driver.request_user_close(self.hosted_id);
        let result = self
            .done
            .recv_timeout(WAIT)
            .map_err(|_| "runner did not finish".to_string())?;
        worker
            .join()
            .map_err(|_| "runner thread panicked".to_string())?;
        result.map_err(text_of)
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.finish();
    }
}

fn wait_size(output: &HeadlessOutput, width: u32, height: u32) -> Result<(), String> {
    wait_image(output, None, |image| {
        Ok(image.width() == width && image.height() == height)
    })
    .map_err(|error| format!("image {width}x{height}: {error}"))
}

fn wait_pixel(output: &HeadlessOutput, x: u32, y: u32, expected: [u8; 4]) -> Result<(), String> {
    wait_image(output, None, |image| Ok(pixel(image, x, y)? == expected))
        .map_err(|error| format!("pixel {x},{y} expected {expected:?}: {error}"))
}

fn wait_image(
    output: &HeadlessOutput,
    driver: Option<&HeadlessControl>,
    mut matches: impl FnMut(&RgbaImage) -> Result<bool, String>,
) -> Result<(), String> {
    let deadline = Instant::now() + WAIT;
    let mut frame = output.snapshot().map_err(text_of)?;
    loop {
        if let Some(image) = &frame.image
            && matches(image)?
        {
            return Ok(());
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(format!(
                "no matching image after {} presentations",
                frame.presents
            ));
        }
        let timeout = if let Some(driver) = driver {
            // Watcher delivery is asynchronous, so keep advancing the virtual display clock.
            pump(driver)?;
            remaining.min(INTERVAL)
        } else {
            remaining
        };
        if let Some(next) = output
            .wait_frame_timeout(frame.presents, timeout)
            .map_err(text_of)?
        {
            frame = next;
        }
    }
}

fn pump(driver: &HeadlessControl) -> Result<(), String> {
    let now = driver.now().map_err(text_of)?;
    let target = now
        .checked_add(INTERVAL)
        .ok_or_else(|| "headless clock overflow".to_string())?;
    driver.advance_to(target).map_err(text_of)
}

fn wait_color(
    driver: &HeadlessControl,
    output: &HeadlessOutput,
    x: u32,
    y: u32,
    expected: [u8; 4],
) -> Result<(), String> {
    wait_image(output, Some(driver), |image| {
        Ok(pixel(image, x, y)? == expected)
    })
    .map_err(|error| format!("color {expected:?}: {error}"))
}

fn take_note(rx: &Receiver<Note>, want: impl Fn(&Note) -> bool) -> Result<Note, String> {
    let deadline = Instant::now() + WAIT;
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err("timed out waiting for a host note".into());
        }
        match rx.recv_timeout(remaining) {
            Ok(note) if want(&note) => return Ok(note),
            Ok(_) => {}
            Err(RecvTimeoutError::Timeout) => {
                return Err("timed out waiting for a host note".into());
            }
            Err(RecvTimeoutError::Disconnected) => {
                return Err("host channel closed before the expected note".into());
            }
        }
    }
}

#[test]
fn facade_macros_build_the_same_badge_without_internal_crates() -> Result<(), String> {
    let missing = BadgeProps::builder().build();
    assert!(matches!(missing, Err(error) if error.field == "mark"));
    let props = BadgeProps::builder().mark(4).build().map_err(text_of)?;
    assert_eq!(props.extra, 7);
    assert_eq!(sample::card(0).opacity, 0.5);
    assert_eq!(sample::card(props.mark).opacity, 1.0);

    mount_badge(sample::badge(props.mark), props.mark)?;
    mount_badge(inline_badge(props.mark), props.mark)?;
    mount_badge(embedded_badge(), props.mark)?;
    mount_badge(sample::badge(0), 0)?;
    Ok(())
}

#[test]
fn controls_render_linear_precision_without_install_theme() -> Result<(), String> {
    let fonts = fonts()?;
    let mut tree = UiTree::with_text_system(Rc::clone(&fonts)).map_err(text_of)?;
    assert!(!tree.has_theme_fallback());
    assert!(Rc::ptr_eq(&tree.text_system(), &fonts));

    let button = Button::default();
    let button_id = tree
        .mount(tree.root(), button.view("Open", label_style(), || {}))
        .map_err(text_of)?;
    assert_eq!(button.node(), Some(button_id));
    assert!(tree.has_theme_fallback());

    let field = TextField::new("Hello");
    let field_id = tree
        .mount(tree.root(), field.view("Name", label_style()))
        .map_err(text_of)?;
    assert_eq!(field.node(), Some(field_id));
    assert!(tree.has_theme_fallback());

    let palette = LinearPalette::light();
    let button_style = tree.style(button_id).map_err(text_of)?;
    assert_eq!(button_style.background, palette.elevated);
    assert_eq!(button_style.border_color, palette.border_subtle);
    let field_style = tree.style(field_id).map_err(text_of)?;
    assert_eq!(field_style.background, palette.elevated);
    assert_eq!(field_style.border_color, palette.border_subtle);

    let viewport = Size::new(320.0, 160.0);
    tree.layout(viewport).map_err(text_of)?;
    let painted = tree.paint(viewport, 1.0).map_err(text_of)?;
    assert!(contains_fill(&painted, palette.elevated)?);
    let image = oxiview::headless::render_headless_scene(
        &painted,
        oxiview::headless::PixelSize {
            width: 320,
            height: 160,
        },
    )
    .map_err(text_of)?;
    let elevated = srgb_bytes(palette.elevated);
    assert_eq!(
        sample_padding(&image, tree.bounds(button_id).map_err(text_of)?)?,
        elevated
    );
    assert_eq!(
        sample_padding(&image, tree.bounds(field_id).map_err(text_of)?)?,
        elevated
    );
    Ok(())
}

#[test]
fn headless_windows_render_scale_and_deliver_events() -> Result<(), String> {
    let (click_tx, click_rx) = mpsc::channel();
    let view = AppWindow::try_view(window_config(), move |_context, _tree| {
        Ok(oxiview::node()
            .style(cover(color(RED)))
            .on_pointer(move |event, _tree, commands| {
                if event.kind == PointerEventKind::Down {
                    commands.set_style(event.current_target, cover(color(GREEN)));
                    let _ = click_tx.send(());
                }
            }))
    });
    let (note_tx, note_rx) = mpsc::channel();
    let hosted = AppWindow::try_hosted(window_config(), move |_context, _tree| {
        Ok(Probe { tx: note_tx })
    });
    let mut session = Running::start(note_rx, vec![view, hosted])?;

    wait_size(&session.view_output, 8, 6)?;
    wait_pixel(&session.view_output, 1, 1, RED)?;
    let first_paint = take_note(&session.notes, |note| {
        matches!(
            note,
            Note::Paint {
                resized: false,
                viewport,
                ..
            } if viewport.width() == VIEWPORT_WIDTH && viewport.height() == VIEWPORT_HEIGHT
        )
    })?;
    assert!(matches!(first_paint, Note::Paint { resized: false, .. }));
    wait_size(&session.hosted_output, 8, 6)?;

    assert_host_pointer_and_resize(&session)?;

    session
        .driver
        .resize(
            session.view_id,
            PhysicalSize {
                width: 16,
                height: 12,
            },
            2.0,
        )
        .map_err(text_of)?;
    wait_size(&session.view_output, 16, 12)?;
    wait_pixel(&session.view_output, 2, 2, RED)?;

    session
        .driver
        .pointer_button(
            session.view_id,
            PointerButton::Primary,
            true,
            Point::new(1.0, 1.0),
            None,
        )
        .map_err(text_of)?;
    click_rx
        .recv_timeout(WAIT)
        .map_err(|_| "pointer down did not reach the view".to_string())?;
    wait_color(&session.driver, &session.view_output, 14, 10, GREEN)?;
    session.finish()
}

fn assert_host_pointer_and_resize(session: &Running) -> Result<(), String> {
    session
        .driver
        .pointer_moved(
            session.hosted_id,
            Point::new(1.0, 1.0),
            Some(Duration::from_millis(12)),
        )
        .map_err(text_of)?;
    let pointer = take_note(&session.notes, |note| {
        matches!(
            note,
            Note::Event {
                kind: "pointer",
                ..
            }
        )
    })?;
    match pointer {
        Note::Event { viewport, now, .. } => {
            assert_eq!(viewport, Size::new(VIEWPORT_WIDTH, VIEWPORT_HEIGHT));
            assert_eq!(now, Duration::from_millis(12));
        }
        Note::Paint { .. } => return Err("pointer delivery was reported as paint".into()),
    }

    session
        .driver
        .resize(
            session.hosted_id,
            PhysicalSize {
                width: 8,
                height: 6,
            },
            2.0,
        )
        .map_err(text_of)?;
    let scaled = take_note(&session.notes, |note| {
        matches!(note, Note::Paint { resized: true, .. })
    })?;
    match scaled {
        Note::Paint { viewport, resized } => {
            assert!(resized);
            assert_eq!(viewport, Size::new(4.0, 3.0));
        }
        Note::Event { .. } => return Err("scale change was reported as an event".into()),
    }
    wait_size(&session.hosted_output, 8, 6)?;

    Ok(())
}

#[test]
fn facade_overlays_escape_clip_rasterize_above_scrim_and_trap_modal_focus() -> Result<(), String> {
    use oxiview::desktop::{KeyModifiers, LogicalKey};
    use oxiview::input::{Action, FocusPolicy, KeyBinding, KeyChord, Keymap};
    use oxiview::layout::AnchoredPlacement;
    use oxiview::style::Overflow;
    use oxiview::{AnchorPlacement, OverlayLayer, OverlayOptions, OverlayPlacement};
    use std::cell::Cell;

    let mut tree = UiTree::new().map_err(text_of)?;
    let viewport = Size::new(240.0, 180.0);

    let bg_fired = Rc::new(Cell::new(0_u32));
    let bg_fired_cb = Rc::clone(&bg_fired);
    let ctrl = KeyModifiers {
        control: true,
        ..KeyModifiers::default()
    };
    let root_keymap = Keymap::new([KeyBinding::new(
        "bg.secret",
        [KeyChord::logical(LogicalKey::Character("b".into()), ctrl)],
    )])
    .map_err(text_of)?;
    tree.set_keymap(tree.root(), root_keymap).map_err(text_of)?;
    tree.register_action(
        tree.root(),
        Action::new("bg.secret", "Background action"),
        move |_, _, _| bg_fired_cb.set(bg_fired_cb.get() + 1),
    )
    .map_err(text_of)?;

    let mut clipped_card = Style {
        background: color([240, 240, 245, 255]),
        overflow: Overflow::Clip,
        ..Style::default()
    };
    clipped_card.layout.position = Position::Absolute;
    clipped_card.layout.inset.left = Length::Points(160.0);
    clipped_card.layout.inset.top = Length::Points(140.0);
    clipped_card.layout.width = Length::Points(48.0);
    clipped_card.layout.height = Length::Points(24.0);

    let trigger_slot: Rc<Cell<Option<oxiview::NodeId>>> = Rc::new(Cell::new(None));
    let trigger_capture = Rc::clone(&trigger_slot);
    let card_id = tree
        .mount(
            tree.root(),
            oxiview::node()
                .style(clipped_card)
                .focusable(FocusPolicy::Tab)
                .on_mount(move |id| trigger_capture.set(Some(id))),
        )
        .map_err(text_of)?;
    let trigger_id = trigger_slot.get().ok_or("missing trigger id")?;
    assert_eq!(card_id, trigger_id);
    tree.focus(trigger_id).map_err(text_of)?;

    let mut pop_style = Style {
        background: color(GREEN),
        ..Style::default()
    };
    pop_style.layout.width = Length::Points(96.0);
    pop_style.layout.height = Length::Points(64.0);

    let popover_id = tree
        .mount(
            card_id,
            oxiview::node()
                .style(pop_style)
                .overlay(OverlayOptions::new(
                    OverlayLayer::Overlay,
                    OverlayPlacement::Anchored(
                        AnchoredPlacement::new(trigger_id, AnchorPlacement::BottomStart)
                            .padding(8.0),
                    ),
                )),
        )
        .map_err(text_of)?;

    tree.layout(viewport).map_err(text_of)?;
    assert_eq!(
        tree.resolved_anchor_placement(popover_id)
            .map_err(text_of)?,
        Some(AnchorPlacement::TopStart),
    );
    let pop_bounds = tree.bounds(popover_id).map_err(text_of)?;
    assert_eq!(pop_bounds, Rect::new(136.0, 72.0, 232.0, 136.0));

    let painted = tree.paint(viewport, 1.0).map_err(text_of)?;
    let image = oxiview::headless::render_headless_scene(
        &painted,
        oxiview::headless::PixelSize {
            width: 240,
            height: 180,
        },
    )
    .map_err(text_of)?;
    // Pixel (145, 85) is completely outside clipped_card (160..208, 140..164) yet painted GREEN!
    assert_eq!(pixel(&image, 145, 85)?, GREEN);

    assert_modal_focus_trap(&mut tree, viewport, trigger_id, ctrl, &bg_fired)?;

    Ok(())
}

fn assert_modal_focus_trap(
    tree: &mut UiTree,
    viewport: Size,
    trigger_id: oxiview::NodeId,
    ctrl: oxiview::desktop::KeyModifiers,
    bg_fired: &std::cell::Cell<u32>,
) -> Result<(), String> {
    use oxiview::desktop::{KeyCode, KeyModifiers, LogicalKey};
    use oxiview::input::FocusPolicy;
    use oxiview::{DismissReason, OverlayOptions};
    use std::cell::Cell;

    // Open a Modal Dialog with Escape dismissal -> traps focus, blocks Ctrl+B, and restores focus on Escape.
    let mut modal_style = Style {
        background: color(RED),
        ..Style::default()
    };
    modal_style.layout.width = Length::Points(100.0);
    modal_style.layout.height = Length::Points(60.0);

    let modal_btn_slot: Rc<Cell<Option<oxiview::NodeId>>> = Rc::new(Cell::new(None));
    let modal_btn_capture = Rc::clone(&modal_btn_slot);
    let modal_self: Rc<Cell<Option<oxiview::NodeId>>> = Rc::new(Cell::new(None));
    let modal_self_dismiss = Rc::clone(&modal_self);
    let modal_id = tree
        .mount(
            tree.root(),
            oxiview::node()
                .style(modal_style)
                .overlay(OverlayOptions::modal())
                .on_dismiss(move |reason, _, cmds| {
                    assert_eq!(reason, DismissReason::Escape);
                    if let Some(id) = modal_self_dismiss.get() {
                        cmds.remove(id);
                    }
                })
                .child(
                    oxiview::node()
                        .focusable(FocusPolicy::Tab)
                        .on_mount(move |id| modal_btn_capture.set(Some(id))),
                ),
        )
        .map_err(text_of)?;
    modal_self.set(Some(modal_id));
    assert_eq!(tree.focused_node(), modal_btn_slot.get());

    // Ctrl+B on root is blocked by the active Modal boundary.
    for pressed in [true, false] {
        tree.dispatch(
            &WindowEvent::Key {
                code: KeyCode::Unidentified,
                logical: LogicalKey::Character("b".into()),
                modifiers: ctrl,
                pressed,
                repeat: false,
                timestamp: Duration::from_millis(20),
            },
            viewport,
            |_, _, _| {},
        )
        .map_err(text_of)?;
    }
    assert_eq!(bg_fired.get(), 0);

    // Escape dismisses the Modal and restores focus to `trigger_id`.
    for pressed in [true, false] {
        tree.dispatch(
            &WindowEvent::Key {
                code: KeyCode::Escape,
                logical: LogicalKey::Named(KeyCode::Escape),
                modifiers: KeyModifiers::default(),
                pressed,
                repeat: false,
                timestamp: Duration::from_millis(25),
            },
            viewport,
            |_, _, _| {},
        )
        .map_err(text_of)?;
    }
    assert!(!tree.contains(modal_id));
    assert_eq!(tree.focused_node(), Some(trigger_id));
    Ok(())
}

#[test]
fn facade_scroll_area_reactive_controls_and_typed_semantics_work_end_to_end() -> Result<(), String>
{
    use oxiview::input::{NodeSemantics, NumericSemantics, SemanticRole};
    use oxiview::layout::{ScrollAxes, ScrollState};
    use oxiview::style::{FlexDirection, LayoutPatch, StylePatch};
    use oxiview::widgets::controls::{ScrollArea, Toggle, ToggleKind};

    assert!(ScrollAxes::VERTICAL.any());
    let mut tree = UiTree::with_text_system(fonts()?).map_err(text_of)?;
    let viewport = Size::new(320.0, 140.0);

    let notifications = oxiview::signal(false).map_err(text_of)?;
    let username = oxiview::signal("ada".to_string()).map_err(text_of)?;
    let username_error = oxiview::signal(None::<String>).map_err(text_of)?;

    let toggle = Toggle::default();
    let field = TextField::default();
    let area = ScrollArea::default();

    let form = oxiview::node()
        .semantics(NodeSemantics::new(SemanticRole::Region, "Profile settings"))
        .style_patch(StylePatch {
            layout: LayoutPatch {
                flex_direction: Some(FlexDirection::Column),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(toggle.bound_view(
            "Enable alerts",
            label_style(),
            ToggleKind::Checkbox,
            notifications,
        ))
        .child(field.bound_view_with_validation(
            "Username",
            label_style(),
            username,
            username_error,
        ))
        .child(oxiview::node().style_patch(StylePatch {
            layout: LayoutPatch {
                height: Some(Length::Points(260.0)),
                flex_shrink: Some(0.0),
                ..Default::default()
            },
            ..Default::default()
        }));

    let area_id = tree
        .mount(
            tree.root(),
            area.vertical("Settings scroll", form).map_err(text_of)?,
        )
        .map_err(text_of)?;
    tree.layout(viewport).map_err(text_of)?;

    let area_sem = tree
        .semantics(area_id)
        .map_err(text_of)?
        .ok_or("missing scroll area semantics")?;
    assert_eq!(area_sem.role, SemanticRole::ScrollArea);

    let vp_id = area.viewport_node().ok_or("missing viewport node")?;
    let scroll_state: ScrollState = tree.scroll_state(vp_id).map_err(text_of)?;
    assert!(scroll_state.max_offset.y() > 0.0);

    let track_id = area
        .vertical_scrollbar()
        .node()
        .ok_or("missing scrollbar track")?;
    let thumb_id = area
        .vertical_scrollbar()
        .thumb_node()
        .ok_or("missing scrollbar thumb")?;
    assert!(tree.bounds(thumb_id).map_err(text_of)?.size().height() > 0.0);
    assert_eq!(
        tree.semantics(track_id)
            .map_err(text_of)?
            .ok_or("missing scrollbar semantics")?
            .numeric,
        Some(NumericSemantics::new(0.0).range(0.0, scroll_state.max_offset.y()))
    );

    assert_bound_toggle_changes_state(&mut tree, &toggle, notifications, viewport)?;

    assert_bound_field_validation(&mut tree, &field, username, username_error, viewport)?;

    // Mounting the validation Alert also expanded the auto_scroll content extent!
    let updated_scroll = tree.scroll_state(vp_id).map_err(text_of)?;
    assert!(updated_scroll.max_offset.y() > scroll_state.max_offset.y());

    // Wheel scrolling updates ScrollArea offset and scrollbar NumericSemantics.
    tree.dispatch(
        &WindowEvent::Wheel {
            position: Point::new(40.0, 40.0),
            delta_x: 0.0,
            delta_y: 80.0,
            timestamp: Duration::from_millis(30),
        },
        viewport,
        |_, _, _| {},
    )
    .map_err(text_of)?;
    assert_eq!(tree.scroll_offset(vp_id).map_err(text_of)?.y(), 80.0);
    assert_eq!(
        tree.semantics(track_id)
            .map_err(text_of)?
            .ok_or("missing scrollbar semantics")?
            .numeric,
        Some(NumericSemantics::new(80.0).range(0.0, updated_scroll.max_offset.y()))
    );
    Ok(())
}

fn assert_bound_toggle_changes_state(
    tree: &mut UiTree,
    toggle: &oxiview::widgets::controls::Toggle,
    notifications: oxiview::Signal<bool>,
    viewport: Size,
) -> Result<(), String> {
    use oxiview::desktop::{KeyCode, KeyModifiers, LogicalKey};
    use oxiview::input::CheckedState;

    // Space activates Signal-bound Toggle and updates CheckedState.
    let toggle_id = toggle.node().ok_or("missing toggle node")?;
    tree.focus(toggle_id).map_err(text_of)?;
    for pressed in [true, false] {
        tree.dispatch(
            &WindowEvent::Key {
                code: KeyCode::Space,
                logical: LogicalKey::Named(KeyCode::Space),
                modifiers: KeyModifiers::default(),
                pressed,
                repeat: false,
                timestamp: Duration::from_millis(10),
            },
            viewport,
            |_, _, _| {},
        )
        .map_err(text_of)?;
    }
    assert!(notifications.get().map_err(text_of)?);
    assert_eq!(
        tree.semantics(toggle_id)
            .map_err(text_of)?
            .ok_or("missing toggle semantics")?
            .checked,
        Some(CheckedState::Checked)
    );

    Ok(())
}

fn assert_bound_field_validation(
    tree: &mut UiTree,
    field: &TextField,
    username: oxiview::Signal<String>,
    username_error: oxiview::Signal<Option<String>>,
    viewport: Size,
) -> Result<(), String> {
    use oxiview::desktop::{TextCommitKind, TextInputEdit, TextInputEvent, TextInputSession};

    // Typing into Signal-bound TextField updates Signal<String> and validation error signal updates `invalid`.
    let editor_id = field.node().ok_or("missing editor node")?;
    tree.focus(editor_id).map_err(text_of)?;
    let state = tree
        .focused_editor_state(viewport)
        .map_err(text_of)?
        .ok_or("missing editor state")?;
    tree.apply_text_input_event(
        TextInputEvent {
            session: TextInputSession(state.session),
            revision: state.input_revision,
            sequence: 1,
            edit: TextInputEdit::Commit {
                range: 3..3,
                text: "_lovelace".into(),
                kind: TextCommitKind::Typing,
            },
            timestamp: Duration::from_millis(20),
        },
        viewport,
    )
    .map_err(text_of)?;
    assert_eq!(username.get().map_err(text_of)?, "ada_lovelace");

    username_error
        .set(Some("Username is reserved".into()))
        .map_err(text_of)?;
    tree.flush_updates(viewport, |_, _, _| {})
        .map_err(text_of)?;
    assert!(
        tree.semantics(editor_id)
            .map_err(text_of)?
            .ok_or("missing editor semantics")?
            .invalid
    );

    Ok(())
}
