//! Resolves a rounded border-box background into retained solid and gradient draws.

use super::{DrawHandles, NodePainting, SceneNodeId, UiError, append};
use oxiview_base::{Color, Point, Rect};
use oxiview_scene::{Brush, ColorStop, NodeKind, Primitive, Scene};
use oxiview_style::{BackgroundGradient, Style};

pub(super) struct Background {
    base: Primitive,
    overlay: Option<Primitive>,
}

#[derive(Clone, Copy)]
pub(super) enum Backdrop {
    None,
    Blur(f64, oxiview_base::BlurQuality),
    Tint(Color),
}

impl super::UiTree {
    pub(super) fn backdrop_treatment(
        &self,
        node: &super::Node,
        underlay: Option<Rect>,
    ) -> Result<Backdrop, UiError> {
        if node.style.backdrop_blur <= 0.0 {
            return Ok(Backdrop::None);
        }
        if let Some(color) = self.backdrop_surface() {
            return Ok(Backdrop::Tint(color));
        }
        if let Some(rect) = underlay {
            let [l, t, r, b] = self.layout_motion_bounds(node.id, true)?.edges();
            let [x, y, right, bottom] = rect.edges();
            if l.max(x) < r.min(right) && t.max(y) < b.min(bottom) {
                return Ok(
                    if node.style.background.to_srgb()[3] > 0.0
                        || node.style.background_gradient.is_some()
                    {
                        Backdrop::None
                    } else {
                        Backdrop::Tint(self.overlay_surface())
                    },
                );
            }
        }
        Ok(Backdrop::Blur(
            node.style.backdrop_blur,
            node.style.backdrop_quality,
        ))
    }
}

impl NodePainting {
    pub(super) fn backdrop(&self, treatment: Backdrop) -> Option<Primitive> {
        let radii = self.background_radii?;
        Some(match treatment {
            Backdrop::None => return None,
            Backdrop::Tint(color) => Primitive::Fill(self.rect, radii, Brush::Solid(color)),
            Backdrop::Blur(sigma, quality) if quality != oxiview_base::BlurQuality::Exact => {
                Primitive::BackdropGroup(oxiview_scene::BackdropGroup {
                    panes: [(self.rect, radii)].into(),
                    sigma,
                    quality,
                })
            }
            Backdrop::Blur(sigma, _) => Primitive::BackdropBlur {
                rect: self.rect,
                radii,
                sigma,
            },
        })
    }

    pub(super) fn background(&self, style: &Style) -> Option<Background> {
        let radii = self.background_radii?;
        let fill = |brush| Primitive::Fill(self.rect, radii, brush);
        let solid = fill(Brush::Solid(style.background));
        let gradient = style
            .background_gradient
            .as_ref()
            .map(|gradient| fill(gradient_brush(self.rect, gradient)));
        Some(match gradient {
            Some(gradient) if style.background.to_srgb()[3] == 0.0 => Background {
                base: gradient,
                overlay: None,
            },
            overlay => Background {
                base: solid,
                overlay,
            },
        })
    }
}

impl DrawHandles {
    pub(super) fn update_backdrop(
        &mut self,
        scene: &mut Scene,
        parent: SceneNodeId,
        primitive: Option<Primitive>,
    ) -> Result<(), UiError> {
        match (self.backdrop, primitive.map(NodeKind::Draw)) {
            (Some(id), Some(kind)) if scene.content(id)? != &kind => scene.replace(id, kind)?,
            (None, Some(kind)) => {
                self.backdrop = Some(scene.insert(Some(parent), self.shadow_layers, kind)?);
            }
            (Some(id), None) => {
                scene.remove(id)?;
                self.backdrop = None;
            }
            _ => {}
        }
        Ok(())
    }
}

impl Background {
    pub(super) fn mount(
        self,
        scene: &mut Scene,
        parent: SceneNodeId,
    ) -> Result<SceneNodeId, UiError> {
        let id = append(scene, parent, NodeKind::Draw(self.base))?;
        if let Some(overlay) = self.overlay {
            append(scene, id, NodeKind::Draw(overlay))?;
        }
        Ok(id)
    }

    pub(super) fn replace(self, scene: &mut Scene, id: SceneNodeId) -> Result<(), UiError> {
        // The optional second draw belongs to the background. Toggling it preserves
        // the identity and stacking position of the box, its shadows and its content.
        scene.replace(id, NodeKind::Draw(self.base))?;
        match (scene.children(Some(id))?.first().copied(), self.overlay) {
            (Some(child), Some(overlay)) => scene.replace(child, NodeKind::Draw(overlay))?,
            (Some(child), None) => scene.remove(child)?,
            (None, Some(overlay)) => {
                append(scene, id, NodeKind::Draw(overlay))?;
            }
            (None, None) => {}
        }
        Ok(())
    }
}

pub(super) fn gradient_brush(rect: Rect, gradient: &BackgroundGradient) -> Brush {
    let origin = rect.origin();
    let point = |p: Point| Point::new(origin.x() + p.x(), origin.y() + p.y());
    let stops = gradient
        .stops()
        .iter()
        .map(|stop| ColorStop {
            position: stop.position,
            color: stop.color,
        })
        .collect();
    match gradient {
        BackgroundGradient::Linear { angle_deg, .. } => {
            let (start, end) = linear_endpoints(rect, *angle_deg);
            Brush::LinearGradient(start, end, stops)
        }
        BackgroundGradient::Radial {
            start_center,
            start_radius,
            end_center,
            end_radius,
            ..
        } => Brush::RadialGradient {
            start_center: point(*start_center),
            start_radius: *start_radius,
            end_center: point(*end_center),
            end_radius: *end_radius,
            stops,
        },
        BackgroundGradient::Sweep {
            center,
            start_angle,
            end_angle,
            ..
        } => Brush::SweepGradient {
            center: point(*center),
            start_angle: *start_angle,
            end_angle: *end_angle,
            stops,
        },
    }
}

fn linear_endpoints(rect: Rect, angle_deg: f64) -> (Point, Point) {
    let (dx, dy) = match angle_deg.rem_euclid(360.0) {
        0.0 => (0.0, -1.0),
        90.0 => (1.0, 0.0),
        180.0 => (0.0, 1.0),
        270.0 => (-1.0, 0.0),
        angle => {
            let (sin, cos) = angle.to_radians().sin_cos();
            (sin, -cos)
        }
    };
    // Project the border box onto the gradient axis so a line perpendicular
    // to either endpoint passes through its corresponding extreme corner.
    let [left, top, right, bottom] = rect.edges();
    let half = ((right - left) * dx.abs() + (bottom - top) * dy.abs()) * 0.5;
    let (cx, cy) = (left.midpoint(right), top.midpoint(bottom));
    (
        Point::new(cx - half * dx, cy - half * dy),
        Point::new(cx + half * dx, cy + half * dy),
    )
}
