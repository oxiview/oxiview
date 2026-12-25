//! Prepares reusable border geometry and updates its retained draw nodes in paint order.

use super::{
    UiError,
    geometry::{Winding, contour, inset, padding_box, reduce_radii},
};
use oxiview_base::{Affine, BezierPath, Color, CornerRadii, Rect};
use oxiview_scene::{Brush, Clip, FillRule, NodeId, NodeKind, Primitive, Scene};
use oxiview_style::{BackgroundGradient, Edges};

pub(super) enum BorderPainting {
    Uniform {
        center: Rect,
        radii: CornerRadii,
        width: f64,
    },
    Strips {
        inner: Rect,
    },
    Ring {
        path: BezierPath,
        clip_outer: bool,
    },
}

impl BorderPainting {
    pub(super) fn prepare(
        rect: Rect,
        radii: CornerRadii,
        border: Edges<f64>,
    ) -> Result<Option<Self>, UiError> {
        let size = rect.size();
        if size.width() <= 0.0 || size.height() <= 0.0 || border == Edges::all(0.0) {
            return Ok(None);
        }
        if border == Edges::all(border.left) {
            // The GPU folds this exact clipped center stroke into its preceding background fill.
            let width = border.left.min(size.width()).min(size.height());
            return Ok(Some(Self::Uniform {
                center: inset(rect, width / 2.0),
                radii: reduce_radii(radii, width / 2.0),
                width,
            }));
        }
        let padding = padding_box(rect, radii, border);
        if radii == CornerRadii::default() {
            return Ok(Some(Self::Strips {
                inner: padding.rect,
            }));
        }
        let mut commands = Vec::with_capacity(20);
        contour(&mut commands, rect, radii, Winding::Clockwise);
        let has_hole = padding.rect.size().width() > 0.0 && padding.rect.size().height() > 0.0;
        if has_hole {
            contour(
                &mut commands,
                padding.rect,
                padding.radii,
                Winding::Counterclockwise,
            );
        }
        let path = BezierPath::new(commands).map_err(|err| UiError::Style(err.to_string()))?;
        let clip_outer = has_hole && padding.outer_clip.is_some();
        Ok(Some(Self::Ring { path, clip_outer }))
    }

    pub(super) fn scope(&self, rect: Rect, radii: CornerRadii) -> NodeKind {
        match self {
            Self::Uniform { .. }
            | Self::Ring {
                clip_outer: true, ..
            } => NodeKind::Clip(Clip::RoundedRect(rect, radii)),
            _ => NodeKind::Transform(Affine::IDENTITY),
        }
    }

    pub(super) fn paint(
        &self,
        scene: &mut Scene,
        scope: NodeId,
        rect: Rect,
        color: Color,
        gradient: Option<&BackgroundGradient>,
    ) -> Result<(), UiError> {
        let ink = if let Some(gradient) = gradient {
            super::background::gradient_brush(rect, gradient)
        } else {
            if color.to_srgb()[3] == 0.0 {
                while let Some(&id) = scene.children(Some(scope))?.last() {
                    scene.remove(id)?;
                }
                return Ok(());
            }
            Brush::Solid(color)
        };
        // Geometry changes re-prepare this scope. A color or gradient edit only replaces
        // existing draws, and a transition through transparency removes or restores children.
        let mut index = 0;
        let mut draw = |primitive| -> Result<(), UiError> {
            let kind = NodeKind::Draw(primitive);
            if let Some(&id) = scene.children(Some(scope))?.get(index) {
                scene.replace(id, kind)?;
            } else {
                scene.insert(Some(scope), index, kind)?;
            }
            index += 1;
            Ok(())
        };
        match self {
            Self::Uniform {
                center,
                radii,
                width,
            } => draw(Primitive::Stroke(*center, *radii, *width, ink)),
            Self::Ring { path, .. } => {
                draw(Primitive::FillPath(path.clone(), FillRule::EvenOdd, ink))
            }
            Self::Strips { inner } => {
                let [l, t, r, b] = rect.edges();
                let [il, it, ir, ib] = inner.edges();
                for strip in [
                    Rect::new(l, t, r, it),
                    Rect::new(l, ib, r, b),
                    Rect::new(l, it, il, ib),
                    Rect::new(ir, it, r, ib),
                ] {
                    if strip.size().width() > 0.0 && strip.size().height() > 0.0 {
                        draw(Primitive::Fill(strip, CornerRadii::default(), ink.clone()))?;
                    }
                }
                Ok(())
            }
        }
    }
}
