//! Resolves a rounded border-box background into retained solid and gradient draws.

use super::{NodePainting, SceneNodeId, UiError, append};
use oxiview_base::{Point, Rect};
use oxiview_scene::{Brush, ColorStop, NodeKind, Primitive, Scene};
use oxiview_style::{LinearGradient, Style};

pub(super) struct Background {
    base: Primitive,
    overlay: Option<Primitive>,
}

impl NodePainting {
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

fn gradient_brush(rect: Rect, gradient: &LinearGradient) -> Brush {
    let (dx, dy) = match gradient.angle_deg.rem_euclid(360.0) {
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
    Brush::LinearGradient(
        Point::new(cx - half * dx, cy - half * dy),
        Point::new(cx + half * dx, cy + half * dy),
        gradient
            .stops
            .iter()
            .map(|stop| ColorStop {
                position: stop.position,
                color: stop.color,
            })
            .collect(),
    )
}
