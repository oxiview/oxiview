//! Shared fitted camera, live overview and floating graph controls.
use super::model::bounds;
use crate::canvas::{CanvasWorldItem, InteractiveCanvas, Viewport2D, ui};
use oxiview_base::{Point, Rect, Size};
use oxiview_core::{Action, NodeSemantics, PointerEventKind, SemanticRole, View, node};
use oxiview_platform::PointerButton;
use oxiview_reactive::{ReactiveError, Signal, effect, signal};
use oxiview_scene::{Brush, Primitive};
use oxiview_style::{
    AppearanceMode, Length, Position, Style,
    linear::{LinearMetrics, TypeRole},
};

pub(super) fn derived<T: PartialEq + 'static>(
    read: impl Fn() -> Result<T, ReactiveError> + 'static,
) -> Result<Signal<T>, ReactiveError> {
    let result = signal(read()?)?;
    effect(move || {
        result.set_if_changed(read()?)?;
        Ok(())
    })?;
    Ok(result)
}
pub(super) fn optional<T: Default + 'static>(
    v: Option<Signal<T>>,
) -> Result<Signal<T>, ReactiveError> {
    match v {
        Some(v) => Ok(v),
        None => signal(T::default()),
    }
}
#[derive(Clone, Copy)]
pub(super) struct Surface {
    pub camera: Signal<Viewport2D>,
    pub rects: Signal<Vec<Rect>>,
    size: Signal<Size>,
    fit_below_toolbar: bool,
    pub appearance: Option<Signal<AppearanceMode>>,
}
impl Surface {
    pub(super) fn new(
        camera: Option<Signal<Viewport2D>>,
        rects: Signal<Vec<Rect>>,
        appearance: Option<Signal<AppearanceMode>>,
        toolbar: bool,
    ) -> Result<Self, ReactiveError> {
        let surface = Self {
            camera: optional(camera)?,
            rects,
            appearance,
            size: signal(Size::default())?,
            fit_below_toolbar: camera.is_none() && toolbar,
        };
        if camera.is_none() {
            let mut fitted = false;
            effect(move || {
                if !fitted && !rects.with(Vec::is_empty)? {
                    let size = surface.size.get()?;
                    if size.width() > 0. && size.height() > 0. {
                        fitted = true;
                        surface.fit();
                    }
                }
                Ok(())
            })?;
        }
        Ok(surface)
    }
    fn fit(self) {
        let world = self.rects.with(|rects| bounds(rects.iter().copied()));
        if let (Ok(world), Ok(size)) = (world, self.size.get()) {
            let margin = LinearMetrics::SPACE_5;
            let fit = |area| Viewport2D::fit_bounds(world, area, margin, Viewport2D::MIN_ZOOM..=4.);
            let mut camera = fit(size);
            // Keep the original centering when there is already room for the
            // floating controls. Caller-owned cameras retain full-canvas fits.
            let reserve = LinearMetrics::COMFORTABLE_CONTROL_MIN + 2. * LinearMetrics::SPACE_1;
            if self.fit_below_toolbar
                && size.height() > reserve + 2. * margin
                && camera.world_to_view(world.origin()).y() < reserve + margin
            {
                camera = fit(Size::new(size.width(), size.height() - reserve))
                    .pan_by(Point::new(0., reserve));
            }
            let _ = self.camera.set(camera);
        }
    }
    fn zoom_by(self, factor: f64) {
        if let (Ok(v), Ok(s)) = (self.camera.get(), self.size.get()) {
            let center = Point::new(s.width() * 0.5, s.height() * 0.5);
            let _ = self
                .camera
                .set(v.zoom_around(center, factor, Viewport2D::UNBOUNDED_LIMITS));
        }
    }
    pub(super) fn canvas(self, cards: View, label: String) -> InteractiveCanvas {
        let item = CanvasWorldItem::new(Point::default(), Size::default(), cards);
        let canvas = InteractiveCanvas::new(self.camera)
            .world_items(vec![item])
            .label(label);
        if let Some(mode) = self.appearance {
            canvas.appearance(mode)
        } else {
            canvas
        }
    }
    pub(super) fn mount(self, canvas: View, mini: bool, toolbar: Option<View>) -> View {
        let canvas = canvas
            .on_setup(move |tree, id| {
                tree.add_scroll_listener(id, move |state, _| {
                    self.size
                        .set_if_changed(state.viewport)
                        .map_err(crate::Error::from)
                        .map_err(crate::Error::into_ui_error)?;
                    Ok(())
                })
            })
            .on_action(Action::new("fit", "Fit graph"), move |_, _, _| self.fit());
        let mut s = Style::default();
        // Anchor the canvas layers and controls to this pane even when the
        // graph is inset below a window toolbar or inside a split view.
        s.layout.position = Position::Relative;
        s.layout.width = Length::Percent(1.);
        s.layout.height = Length::Percent(1.);
        let mut view = node().style(s).child(canvas);
        if mini {
            view = view.child(self.minimap());
        }
        if let Some(bar) = toolbar {
            view = view.child(bar);
        }
        view
    }
    pub(super) fn toolbar(self, controls: impl IntoIterator<Item = View>) -> View {
        let mut s = Style::default();
        s.layout.position = Position::Absolute;
        s.layout.inset.left = Length::Points(8.);
        s.layout.inset.top = Length::Points(8.);
        s.layout.align_items = oxiview_style::Alignment::Center;
        s.layout.padding = oxiview_style::Edges::symmetric(Length::Points(8.), Length::Points(4.));
        s.layout.border_width = oxiview_style::Edges::all(1.);
        s.layout.column_gap = Length::Points(8.);
        node()
            .theme_type("extra-card")
            .style_patch(ui::layout_patch(s))
            .semantics(NodeSemantics::new(SemanticRole::Toolbar, "Graph tools"))
            .children(controls)
            .child(ui::button("−", move || self.zoom_by(0.8)))
            .child(
                ui::label("", TypeRole::TabularSm, "extra-text")
                    .bind_text(move || Ok(self.camera.get()?.format_percent())),
            )
            .child(ui::button("+", move || self.zoom_by(1.25)))
            .child(ui::button("Fit", move || self.fit()))
    }
    fn minimap(self) -> View {
        let size = Size::new(144., 96.);
        let mut s = ui::absolute(Point::default(), size);
        s.layout.inset.left = Length::Auto;
        s.layout.inset.top = Length::Auto;
        s.layout.inset.right = Length::Points(8.);
        s.layout.inset.bottom = Length::Points(8.);
        s.layout.border_width = oxiview_style::Edges::all(1.);
        s.overflow = oxiview_style::Overflow::Clip;
        let mut held = false;
        let view = node()
            .style_patch(ui::layout_patch(s))
            .theme_type("extra-card")
            .semantics(NodeSemantics::new(SemanticRole::Region, "Minimap"))
            .on_pointer(move |e, _, q| {
                match e.kind {
                    PointerEventKind::Down if e.button == Some(PointerButton::Primary) => {
                        held = true;
                        q.capture(e.current_target);
                    }
                    PointerEventKind::Move if held => {}
                    PointerEventKind::Up | PointerEventKind::Cancel if held => {
                        held = false;
                        q.release_capture(e.current_target);
                        return;
                    }
                    _ => return,
                }
                if let (Ok(rects), Ok(v), Ok(scene)) =
                    (self.rects.get(), self.camera.get(), self.size.get())
                {
                    let map = Projection::new(bounds(rects.into_iter()), size);
                    let p = map.inverse(e.local_position);
                    let _ = self.camera.set(Viewport2D::new(
                        Point::new(
                            scene.width() * 0.5 - p.x() * v.zoom(),
                            scene.height() * 0.5 - p.y() * v.zoom(),
                        ),
                        v.zoom(),
                    ));
                }
            });
        ui::scene(view, self.appearance, move |s, p| {
            let rects = self.rects.get()?;
            let map = Projection::new(bounds(rects.iter().copied()), s);
            let mut out: Vec<_> = rects
                .into_iter()
                .map(|r| {
                    Primitive::Fill(
                        map.rect(r),
                        Default::default(),
                        Brush::Solid(p.border_strong),
                    )
                })
                .collect();
            let lens = self
                .camera
                .get()?
                .view_rect_to_world(Rect::from_origin_size(Point::default(), self.size.get()?));
            out.push(Primitive::Stroke(
                map.rect(lens),
                Default::default(),
                1.,
                Brush::Solid(p.accent),
            ));
            Ok(out)
        })
    }
}
struct Projection {
    scale: f64,
    offset: Point,
}
impl Projection {
    fn new(r: Rect, s: Size) -> Self {
        let [l, t, u, b] = r.edges();
        let scale = ((s.width() - 8.) / (u - l).max(1.)).min((s.height() - 8.) / (b - t).max(1.));
        let scale = if scale.is_finite() && scale > 0. {
            scale
        } else {
            1.
        };
        Self {
            scale,
            offset: Point::new(
                s.width() * 0.5 - (l * 0.5 + u * 0.5) * scale,
                s.height() * 0.5 - (t * 0.5 + b * 0.5) * scale,
            ),
        }
    }
    fn inverse(&self, p: Point) -> Point {
        Point::new(
            (p.x() - self.offset.x()) / self.scale,
            (p.y() - self.offset.y()) / self.scale,
        )
    }
    fn rect(&self, r: Rect) -> Rect {
        let [l, t, u, b] = r.edges();
        Rect::new(
            l * self.scale + self.offset.x(),
            t * self.scale + self.offset.y(),
            u * self.scale + self.offset.x(),
            b * self.scale + self.offset.y(),
        )
    }
}
pub(super) fn full() -> oxiview_style::Style {
    let mut s = oxiview_style::Style::default();
    s.layout.width = oxiview_style::Length::Percent(1.);
    s.layout.height = oxiview_style::Length::Percent(1.);
    s
}
pub(super) fn at(view: View, x: f64, y: f64, w: f64, h: f64) -> View {
    view.style_patch(ui::layout_patch(ui::absolute(
        Point::new(x, y),
        Size::new(w.max(0.), h.max(0.)),
    )))
}
