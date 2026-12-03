//! Bottom-right world overview with captured click and drag navigation.

use super::{Viewport2D, grid::fill, ui};
use oxiview_base::{Color, Point, Rect, Size};
use oxiview_core::{NodeSemantics, PointerEventKind, SemanticRole, View, node};
use oxiview_platform::PointerButton;
use oxiview_reactive::Signal;
use oxiview_scene::{Brush, Primitive};
use oxiview_style::{AppearanceMode, Length, Overflow};

/// Dimensions and world-space summary rectangles for the overview.
#[must_use]
#[derive(Clone, Debug)]
pub struct CanvasMinimapOptions {
    /// Minimap dimensions in viewport points.
    pub size: Size,
    /// World rectangles with an optional category color.
    pub items: Vec<(Rect, Option<Color>)>,
}
impl Default for CanvasMinimapOptions {
    fn default() -> Self {
        Self {
            size: Size::new(144., 96.),
            items: vec![],
        }
    }
}
impl CanvasMinimapOptions {
    pub(super) fn view(
        self,
        camera: Signal<Viewport2D>,
        size: Signal<Size>,
        bounds: Rect,
        appearance: Option<Signal<AppearanceMode>>,
    ) -> View {
        let s = self.size;
        let mut style = ui::absolute(Point::default(), s);
        style.layout.inset.left = Length::Auto;
        style.layout.inset.top = Length::Auto;
        style.layout.inset.right = Length::Points(8.);
        style.layout.inset.bottom = Length::Points(8.);
        style.layout.border_width = oxiview_style::Edges::all(1.);
        style.overflow = Overflow::Clip;
        let mut held = false;
        let view = node()
            .style_patch(ui::layout_patch(style))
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
                let world = projection(bounds, s).view_to_world(e.local_position);
                if let (Ok(v), Ok(sz)) = (camera.get(), size.get()) {
                    let _ = camera.set(Viewport2D::new(
                        Point::new(
                            sz.width() * 0.5 - world.x() * v.zoom(),
                            sz.height() * 0.5 - world.y() * v.zoom(),
                        ),
                        v.zoom(),
                    ));
                }
            });
        ui::scene(view, appearance, move |s, p| {
            let map = projection(bounds, s);
            let mut out = vec![fill(map.world_rect_to_view(bounds), p.container)];
            out.extend(
                self.items
                    .iter()
                    .map(|(r, c)| fill(map.world_rect_to_view(*r), c.unwrap_or(p.border_strong))),
            );
            let lens = camera
                .get()?
                .view_rect_to_world(Rect::from_origin_size(Point::default(), size.get()?));
            out.push(Primitive::Stroke(
                map.world_rect_to_view(lens),
                Default::default(),
                1.,
                Brush::Solid(p.accent),
            ));
            Ok(out)
        })
    }
}
// An overview may need a scale much smaller than the interactive camera minimum.
struct Projection {
    scale: f64,
    x: f64,
    y: f64,
}
impl Projection {
    fn view_to_world(&self, p: Point) -> Point {
        Point::new((p.x() - self.x) / self.scale, (p.y() - self.y) / self.scale)
    }
    fn world_rect_to_view(&self, r: Rect) -> Rect {
        let [l, t, r, b] = r.edges();
        Rect::new(
            l * self.scale + self.x,
            t * self.scale + self.y,
            r * self.scale + self.x,
            b * self.scale + self.y,
        )
    }
}
fn projection(bounds: Rect, size: Size) -> Projection {
    let [l, t, r, b] = bounds.edges();
    let w = r - l;
    let h = b - t;
    let scale = if w > 0. && h > 0. {
        ((size.width() - 8.) / w).min((size.height() - 8.) / h)
    } else {
        1.
    };
    let scale = if scale.is_finite() && scale > 0. {
        scale
    } else {
        1.
    };
    Projection {
        scale,
        x: size.width() * 0.5 - (l * 0.5 + r * 0.5) * scale,
        y: size.height() * 0.5 - (t * 0.5 + b * 0.5) * scale,
    }
}
