//! Shared retained plot layout, drawing primitives and input routing.

use super::{LinearScale, nice_ticks};
use crate::{canvas::ui, theme};
use oxiview_base::{BezierPath, Color, CornerRadii, PathCommand, Point, Rect, Size};
use oxiview_core::{
    Action, FocusPolicy, NodeSemantics, PointerEventKind, SemanticRole, UiError, View, node,
};
use oxiview_platform::{KeyCode, LogicalKey, PointerButton};
use oxiview_reactive::{ReactiveError, Signal, signal};
use oxiview_scene::{Brush, Primitive, StrokeStyle};
use oxiview_style::{
    AppearanceMode, FlexDirection, Length, Overflow, Style,
    linear::{LinearPalette, TypeRole},
};

pub(super) fn state<T: 'static>(
    s: Option<Signal<T>>,
    initial: T,
) -> Result<Signal<T>, ReactiveError> {
    s.map_or_else(|| signal(initial), Ok)
}

pub(super) fn column() -> View {
    let mut style = Style::default();
    style.layout.flex_direction = FlexDirection::Column;
    style.layout.width = Length::Percent(1.);
    style.layout.flex_grow = 1.;
    style.layout.min_height = Length::Points(0.);
    style.layout.row_gap = Length::Points(4.);
    node()
        .style_patch(ui::layout_patch(style))
        .theme_type("extra-surface")
        .on_setup(|t, _| theme::install_theme(t).map(|_| ()))
}
pub(super) fn readout(f: impl Fn() -> Result<String, ReactiveError> + 'static) -> View {
    ui::label("", TypeRole::TabularSm, "extra-muted").bind_text(f)
}
pub(super) fn surface(
    label: String,
    appearance: Option<Signal<AppearanceMode>>,
    paint: impl Fn(Size, LinearPalette) -> Result<Vec<Primitive>, ReactiveError> + 'static,
) -> View {
    let mut style = Style::default();
    style.layout.width = Length::Percent(1.);
    style.layout.height = Length::Points(180.);
    style.layout.flex_grow = 1.;
    style.layout.min_height = Length::Points(48.);
    style.overflow = Overflow::Clip;
    ui::scene(
        node()
            .theme_type("extra-canvas")
            .style_patch(ui::layout_patch(style))
            .focusable(FocusPolicy::Tab)
            .semantics(NodeSemantics::new(SemanticRole::Region, label)),
        appearance,
        paint,
    )
}

#[derive(Clone, Copy)]
pub(super) enum Gesture {
    Hover(Point),
    Leave,
    Start(Point),
    Drag(Point, Point),
    End(Point, Point),
    Cancel,
}
pub(super) fn pointer(view: View, mut handle: impl FnMut(Gesture, Size) + 'static) -> View {
    let mut start = None;
    view.on_pointer(move |e, tree, q| {
        let Ok(bounds) = tree.bounds(e.current_target) else {
            return;
        };
        let p = e.local_position;
        let gesture = match e.kind {
            PointerEventKind::Down if e.button == Some(PointerButton::Primary) => {
                q.focus(e.current_target);
                q.capture(e.current_target);
                start = Some(p);
                Gesture::Start(p)
            }
            PointerEventKind::Move => start.map_or(Gesture::Hover(p), |a| Gesture::Drag(a, p)),
            PointerEventKind::Up if e.button == Some(PointerButton::Primary) => {
                let Some(a) = start.take() else { return };
                q.release_capture(e.current_target);
                Gesture::End(a, p)
            }
            PointerEventKind::Cancel => {
                start = None;
                q.release_capture(e.current_target);
                Gesture::Cancel
            }
            PointerEventKind::Leave if start.is_none() => Gesture::Leave,
            _ => return,
        };
        handle(gesture, bounds.size());
    })
}
pub(super) fn keyboard(
    mut view: View,
    handle: impl Fn(KeyCode) + Clone + 'static,
) -> Result<View, UiError> {
    let mut keys = Vec::new();
    for (id, key) in [
        ("previous", KeyCode::ArrowLeft),
        ("next", KeyCode::ArrowRight),
        ("reset", KeyCode::Escape),
    ] {
        let f = handle.clone();
        keys.push((id, LogicalKey::Named(key)));
        view = view.on_action(Action::new(id, id), move |_, _, _| f(key));
    }
    Ok(view.keymap(ui::keys(keys)?))
}
pub(super) fn step(selected: Signal<Option<usize>>, count: usize, key: KeyCode) {
    let Ok(index) = selected.get() else { return };
    let next = if key == KeyCode::Escape || count == 0 {
        None
    } else {
        Some(
            match (key, index) {
                (KeyCode::ArrowLeft, Some(i)) => i.saturating_sub(1),
                (KeyCode::ArrowLeft, None) => count - 1,
                (_, Some(i)) => i.saturating_add(1),
                _ => 0,
            }
            .min(count - 1),
        )
    };
    let _ = selected.set_if_changed(next);
}
#[derive(Clone, Copy)]
pub(super) struct Axes {
    pub x: LinearScale,
    pub y: LinearScale,
}
impl Axes {
    pub(super) fn new(size: Size, x: (f64, f64), y: (f64, f64)) -> Self {
        Self {
            x: LinearScale::new(x, (8., (size.width() - 8.).max(9.))),
            y: LinearScale::new(y, ((size.height() - 8.).max(9.), 8.)),
        }
    }
    pub(super) fn point(self, x: f64, y: f64) -> Point {
        Point::new(self.x.project(x), self.y.project(y))
    }
    pub(super) fn domain(self, p: Point) -> Point {
        let bounded = |v: f64, s: LinearScale| {
            let (a, b) = s.range();
            s.invert(v.max(a.min(b)).min(a.max(b)))
        };
        Point::new(bounded(p.x(), self.x), bounded(p.y(), self.y))
    }
    pub(super) fn grid(self, p: LinearPalette) -> Vec<Primitive> {
        let (a, b) = self.x.range();
        let (lo, hi) = self.y.domain();
        nice_ticks(lo, hi, 5)
            .into_iter()
            .map(|y| {
                let y = self.y.project(y);
                fill(Rect::new(a, y, b, y + 1.), p.border_subtle)
            })
            .collect()
    }
}
pub(super) fn rect(a: Point, b: Point) -> Rect {
    Rect::new(
        a.x().min(b.x()),
        a.y().min(b.y()),
        a.x().max(b.x()),
        a.y().max(b.y()),
    )
}
pub(super) fn fill(rect: Rect, color: Color) -> Primitive {
    Primitive::Fill(rect, Default::default(), Brush::Solid(color))
}
pub(super) fn tint(color: Color, opacity: f32) -> Color {
    let mut rgba = color.to_srgb();
    rgba[3] = opacity;
    Color::from_srgb(rgba)
}
pub(super) fn dot(p: Point, r: f64, c: Color) -> Primitive {
    Primitive::Fill(
        Rect::new(p.x() - r, p.y() - r, p.x() + r, p.y() + r),
        CornerRadii::uniform(r),
        Brush::Solid(c),
    )
}
pub(super) fn path(commands: Vec<PathCommand>) -> Result<BezierPath, ReactiveError> {
    BezierPath::new(commands).map_err(|e| ReactiveError::User(e.to_string()))
}
pub(super) fn stroke(path: BezierPath, style: StrokeStyle, color: Color) -> Primitive {
    Primitive::StrokePath(path, style, Brush::Solid(color))
}
