//! A small retained counter that exercises the real window executor, deadlines,
//! input and interruptible motion before mounting the complete Gallery.

use super::{AppResult, Metrics, app_error};
use oxiview::{
    Affine, AnimationStatus, Button, Color, CornerRadii, HostTurn, ManagedWindow, NodeId, Signal,
    Size, UiError, UiTree, WindowHost,
    desktop::{KeyCode, WindowEvent},
    node, signal, spawn_local,
    style::{
        Alignment, Edges, FlexDirection, LayoutStyle, Length, Style,
        motion::{Easing, Motion, MotionSpec},
    },
    text,
    text::TextStyle,
    window::{Application, FrameTiming},
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};
use wasm_bindgen::JsValue;
use wasm_bindgen_futures::JsFuture;

#[derive(Clone, Copy)]
struct Values {
    clicks: Signal<u32>,
    timers: Signal<u32>,
    futures: Signal<u32>,
}

struct Counter {
    metrics: Rc<Metrics>,
    values: Values,
    button: Button,
    motion: Rc<RefCell<Motion>>,
    display: Rc<Cell<(f64, bool)>>,
    marker: NodeId,
    deadline: Option<Duration>,
}

pub(super) fn mount(mut tree: UiTree, metrics: Rc<Metrics>) -> AppResult<Box<dyn Application>> {
    let values = Values {
        clicks: signal(0).map_err(app_error)?,
        timers: signal(0).map_err(app_error)?,
        futures: signal(0).map_err(app_error)?,
    };
    let color = tree.linear_palette();
    let button = Button::default();
    let typography = TextStyle {
        family: Some("Noto Sans, Oxiview Editing Fixture".into()),
        color: color.text_primary,
        ..Default::default()
    };
    let panel = tree.mount(
        tree.root(),
        node()
            .style(Style {
                background: color.canvas,
                layout: LayoutStyle {
                    width: Length::Percent(1.),
                    height: Length::Percent(1.),
                    flex_direction: FlexDirection::Column,
                    align_items: Alignment::Start,
                    padding: Edges::all(Length::Points(24.)),
                    row_gap: Length::Points(16.),
                    ..Default::default()
                },
                ..Default::default()
            })
            .child(
                text("Clicks 0    Timers 0    Futures 0", typography.clone()).bind_text(
                    move || {
                        Ok(format!(
                            "Clicks {}    Timers {}    Futures {}",
                            values.clicks.get()?,
                            values.timers.get()?,
                            values.futures.get()?
                        ))
                    },
                ),
            )
            .child(button.primary_view("Increment", typography, move || {
                if let Ok(count) = values.clicks.get() {
                    let _ = values.clicks.set(count.saturating_add(1));
                }
            })),
    )?;
    let motion = Rc::new(RefCell::new(Motion::new(0.).map_err(app_error)?));
    let display = Rc::new(Cell::new((0., false)));
    let sample = Rc::clone(&motion);
    let displayed = Rc::clone(&display);
    let marker = tree.mount(
        panel,
        node()
            .style(marker_style(color.accent, 0.))
            .on_animation_frame(move |tree, id, at| {
                let point = sample
                    .try_borrow()
                    .map_err(|_| UiError::HandlerBusy)?
                    .sample(at);
                displayed.set((point.value, point.active));
                tree.set_style(id, marker_style(color.accent, point.value))?;
                Ok(if point.active {
                    AnimationStatus::Active
                } else {
                    AnimationStatus::Settled
                })
            }),
    )?;
    let host = Counter {
        values,
        metrics,
        button,
        motion,
        marker,
        display,
        deadline: None,
    };
    Ok(Box::new(ManagedWindow::new(
        tree,
        super::super::view::SIZE,
        host,
    )))
}

fn marker_style(color: Color, x: f64) -> Style {
    Style {
        background: color,
        border_radii: CornerRadii::uniform(8.),
        transform: Affine::new([1., 0., 0., 1., x, 0.]),
        layout: LayoutStyle {
            width: Length::Points(28.),
            height: Length::Points(28.),
            ..Default::default()
        },
        ..Default::default()
    }
}

impl Counter {
    fn snapshot(&self, tree: &UiTree) -> AppResult {
        let button = self
            .button
            .node()
            .ok_or_else(|| app_error("counter button missing"))?;
        let (x, active) = self.display.get();
        self.metrics.state.replace(
            serde_json::json!({
                "button":tree.bounds(button)?.edges(),
                "clicks":self.values.clicks.get().map_err(app_error)?,
                "timers":self.values.timers.get().map_err(app_error)?,
                "futures":self.values.futures.get().map_err(app_error)?,
                "x":x, "active":active,
            })
            .to_string(),
        );
        Ok(())
    }
}

impl WindowHost for Counter {
    fn event(
        &mut self,
        event: &WindowEvent,
        tree: &mut UiTree,
        turn: &mut HostTurn<'_>,
    ) -> AppResult {
        match event {
            WindowEvent::Key {
                pressed: true,
                repeat: false,
                code,
                ..
            } => match code {
                KeyCode::KeyT => {
                    self.deadline = Some(turn.now.saturating_add(Duration::from_millis(80)));
                }
                KeyCode::KeyF => {
                    let futures = self.values.futures;
                    // Resolve on a later microtask, after this window turn reaches idle.
                    let _ = spawn_local(async move {
                        let _ = JsFuture::from(js_sys::Promise::resolve(&JsValue::UNDEFINED)).await;
                        futures.set(futures.get()?.saturating_add(1))?;
                        Ok(())
                    })
                    .map_err(app_error)?;
                }
                KeyCode::KeyR | KeyCode::KeyA => {
                    let spec = MotionSpec::Timed {
                        duration: Duration::from_millis(360),
                        easing: Easing::EaseInOut,
                    };
                    let target = if *code == KeyCode::KeyR { 0. } else { 160. };
                    self.motion
                        .try_borrow_mut()
                        .map_err(app_error)?
                        .retarget(target, spec, turn.now)
                        .map_err(app_error)?;
                    tree.wake_animation_driver(self.marker)?;
                }
                _ => {}
            },
            WindowEvent::Frame { .. } if self.deadline.is_some_and(|at| turn.now >= at) => {
                self.deadline = None;
                let timers = self.values.timers;
                timers
                    .set(timers.get().map_err(app_error)?.saturating_add(1))
                    .map_err(app_error)?;
            }
            WindowEvent::Destroyed => return Ok(()),
            _ => {}
        }
        self.snapshot(tree)
    }

    fn next_deadline(&self) -> Option<Duration> {
        self.deadline
    }

    fn before_paint(&mut self, tree: &mut UiTree, _: Size, _: bool, _: FrameTiming) -> AppResult {
        self.metrics
            .paints
            .set(self.metrics.paints.get().saturating_add(1));
        self.snapshot(tree)
    }
}
