//! Canvas camera commands and captured pointer gestures.

use super::{CanvasWheelMode, Marquee, Viewport2D, ui};
use oxiview_base::{Point, Rect, Size};
use oxiview_core::{
    Action, PointerEventKind, UiCommands, UiError, UiPointerEvent, UiTree, View, node,
};
use oxiview_platform::{KeyCode, KeyModifiers, LogicalKey, PointerButton};
use oxiview_reactive::Signal;
use oxiview_style::{Length, Position, Style, linear::TypeRole};
use std::{cell::Cell, ops::RangeInclusive, rc::Rc};

#[derive(Clone)]
pub(super) struct CameraControls {
    camera: Signal<Viewport2D>,
    size: Signal<Size>,
    bounds: Option<Rect>,
    limits: RangeInclusive<f64>,
}
impl CameraControls {
    pub(super) fn new(
        camera: Signal<Viewport2D>,
        size: Signal<Size>,
        bounds: Option<Rect>,
        limits: RangeInclusive<f64>,
    ) -> Self {
        Self {
            camera,
            size,
            bounds,
            limits,
        }
    }
    fn command(&self, id: &str) {
        let (Ok(v), Ok(s)) = (self.camera.get(), self.size.get()) else {
            return;
        };
        let center = Point::new(s.width() / 2., s.height() / 2.);
        let next = match id {
            "zoom-in" => v.zoom_around(center, 1.25, self.limits.clone()),
            "zoom-out" => v.zoom_around(center, 0.8, self.limits.clone()),
            "fit" => self.bounds.map_or_else(Viewport2D::default, |b| {
                Viewport2D::fit_bounds(b, s, 12., self.limits.clone())
            }),
            "left" => v.pan_by(Point::new(32., 0.)),
            "right" => v.pan_by(Point::new(-32., 0.)),
            "up" => v.pan_by(Point::new(0., 32.)),
            _ => v.pan_by(Point::new(0., -32.)),
        };
        let _ = self.camera.set(next);
    }
    pub(super) fn keyboard(&self, mut root: View) -> Result<View, UiError> {
        let mut keys = vec![];
        for (id, key) in [
            ("zoom-in", LogicalKey::Character("+".into())),
            ("zoom-out", LogicalKey::Character("-".into())),
            ("fit", LogicalKey::Character("0".into())),
            ("left", LogicalKey::Named(KeyCode::ArrowLeft)),
            ("right", LogicalKey::Named(KeyCode::ArrowRight)),
            ("up", LogicalKey::Named(KeyCode::ArrowUp)),
            ("down", LogicalKey::Named(KeyCode::ArrowDown)),
        ] {
            keys.push((id, key));
            let controls = self.clone();
            root = root.on_action(Action::new(id, id), move |_, _, _| controls.command(id));
        }
        keys.push(("zoom-in", LogicalKey::Character("=".into())));
        Ok(root.keymap(ui::keys(keys)?))
    }
    pub(super) fn hud(&self) -> View {
        let mut style = Style::default();
        style.layout.position = Position::Absolute;
        style.layout.inset.left = Length::Points(8.);
        style.layout.inset.bottom = Length::Points(8.);
        style.layout.align_items = oxiview_style::Alignment::Center;
        style.layout.padding =
            oxiview_style::Edges::symmetric(Length::Points(8.), Length::Points(4.));
        style.layout.border_width = oxiview_style::Edges::all(1.);
        style.layout.column_gap = Length::Points(6.);
        let command = |title, id| {
            let controls = self.clone();
            ui::button(title, move || controls.command(id))
        };
        let v = self.camera;
        node()
            .style_patch(ui::layout_patch(style))
            .theme_type("extra-card")
            .child(command("−", "zoom-out"))
            .child(
                ui::label("", TypeRole::TabularSm, "extra-text")
                    .bind_text(move || Ok(format!("{:.0}%", v.get()?.zoom() * 100.))),
            )
            .child(command("+", "zoom-in"))
            .child(command("Fit", "fit"))
    }
}
enum Drag {
    Pan(Point, PointerButton),
    Select(Point),
}
pub(super) fn interactions(
    root: View,
    content: View,
    controls: CameraControls,
    mode: CanvasWheelMode,
    modifiers: Option<Signal<KeyModifiers>>,
    marquee: Option<Marquee>,
) -> View {
    let anchor = Rc::new(Cell::new(None));
    let camera = controls.camera;
    let root = wheel_receiver(
        root.child(content),
        controls,
        mode,
        modifiers,
        anchor.clone(),
    );
    let mut drag = None;
    let handler = move |e: &UiPointerEvent, _: &UiTree, q: &mut UiCommands| {
        let p = e.local_position;
        anchor.set(Some(p));
        let Ok(v) = camera.get() else {
            return;
        };
        match e.kind {
            PointerEventKind::Down
                if e.button == Some(PointerButton::Middle)
                    || (e.button == Some(PointerButton::Primary)
                        && e.target == e.current_target) =>
            {
                let select = e.button == Some(PointerButton::Primary)
                    && modifiers.is_none_or(|s| s.get().is_ok_and(|m| m.shift));
                drag = if let Some((selection, _)) = &marquee
                    && select
                {
                    let start = v.view_to_world(p);
                    let _ = selection.set(Some(rect(start, start)));
                    Some(Drag::Select(start))
                } else {
                    Some(Drag::Pan(p, e.button.unwrap_or(PointerButton::Primary)))
                };
                q.focus(e.current_target);
                q.capture(e.current_target);
                q.set_theme_variant(e.current_target, "extra-canvas", "extra-canvas-drag");
            }
            PointerEventKind::Move => match &mut drag {
                Some(Drag::Pan(last, _)) => {
                    let _ = camera.set(v.pan_by(Point::new(p.x() - last.x(), p.y() - last.y())));
                    *last = p;
                }
                Some(Drag::Select(start)) => {
                    if let Some((selection, _)) = &marquee {
                        let _ = selection.set(Some(rect(*start, v.view_to_world(p))));
                    }
                }
                None => {}
            },
            PointerEventKind::Up | PointerEventKind::Cancel if drag.is_some() => {
                let button = match drag {
                    Some(Drag::Pan(_, b)) => b,
                    _ => PointerButton::Primary,
                };
                if e.kind == PointerEventKind::Up && e.button != Some(button) {
                    return;
                }
                if let Some(Drag::Select(start)) = drag.take()
                    && let Some((selection, done)) = &marquee
                {
                    let _ = selection.set(None);
                    if e.kind == PointerEventKind::Up {
                        done(rect(start, v.view_to_world(p)));
                    }
                }
                q.release_capture(e.current_target);
                q.set_theme_type(e.current_target, "extra-canvas");
            }
            _ => {}
        }
    };
    root.on_pointer(handler)
}
fn rect(a: Point, b: Point) -> Rect {
    Rect::new(
        a.x().min(b.x()),
        a.y().min(b.y()),
        a.x().max(b.x()),
        a.y().max(b.y()),
    )
}

fn wheel_receiver(
    root: View,
    controls: CameraControls,
    mode: CanvasWheelMode,
    modifiers: Option<Signal<KeyModifiers>>,
    cursor: Rc<Cell<Option<Point>>>,
) -> View {
    let camera = controls.camera;
    let size = controls.size;
    // Receive native scroll input anywhere over the canvas. Counter-position the
    // content at the scroll origin so only the world camera moves its children.
    root.on_setup(move |tree, id| {
        let content = *tree.children(id)?.first().ok_or(UiError::StaleNode)?;
        let center = Point::new(65536., 65536.);
        tree.set_scroll_content_extent(id, Size::new(131072., 131072.))?;
        tree.set_scroll_offset(id, center)?;
        let mut last = center;
        let mut resetting = false;
        tree.add_scroll_listener(id, move |state, tree| {
            let mut content_style = ui::layer_style();
            content_style.layout.inset.left = Length::Points(state.offset.x());
            content_style.layout.inset.top = Length::Points(state.offset.y());
            tree.set_style(content, content_style)?;
            size.set_if_changed(state.viewport)
                .map_err(|e| UiError::Reactive(e.to_string()))?;
            let d = Point::new(last.x() - state.offset.x(), last.y() - state.offset.y());
            last = state.offset;
            if !resetting && d != Point::default() {
                let mods = modifiers.and_then(|s| s.get().ok()).unwrap_or_default();
                let anchor = cursor.get().unwrap_or(Point::new(
                    state.viewport.width() * 0.5,
                    state.viewport.height() * 0.5,
                ));
                let old = camera.get().map_err(|e| UiError::Reactive(e.to_string()))?;
                let next = if mode == CanvasWheelMode::ZoomAtPointer || mods.control || mods.meta {
                    old.zoom_around(anchor, (d.y() * 0.01).exp(), controls.limits.clone())
                } else {
                    old.pan_by(d)
                };
                camera
                    .set(next)
                    .map_err(|e| UiError::Reactive(e.to_string()))?;
            }
            if resetting {
                resetting = false;
            } else if (state.offset.x() - center.x()).abs() > 32768.
                || (state.offset.y() - center.y()).abs() > 32768.
            {
                resetting = true;
                tree.scoped_command_sender(id)?
                    .set_scroll_offset(id, center)?;
            }
            Ok(())
        })
    })
}
