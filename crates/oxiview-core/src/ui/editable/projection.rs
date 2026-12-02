//! Projects editor and ancestor geometry into the window space used by native IME clients.

use super::{NodeId, UiError, UiTree, intersect};
use crate::ui::{MAX_DEPTH, composition::place_transform};
use oxiview_base::{Affine, Point, Rect};

pub(super) struct EditorProjection {
    pub(super) transform: Affine,
    pub(super) visible: Rect,
}

impl UiTree {
    pub(super) fn editor_projection(
        &self,
        id: NodeId,
        viewport: Rect,
    ) -> Result<EditorProjection, UiError> {
        let mut projection = EditorProjection {
            transform: Affine::IDENTITY,
            visible: Rect::from_origin_size(Point::default(), self.spatial.viewport),
        };
        self.project_editor_ancestors(id, id, MAX_DEPTH, &mut projection)?;
        projection.visible = intersect(
            projection.visible,
            projected_rect(projection.transform, viewport),
        );
        Ok(projection)
    }

    fn project_editor_ancestors(
        &self,
        id: NodeId,
        editor: NodeId,
        depth: usize,
        projection: &mut EditorProjection,
    ) -> Result<(), UiError> {
        let node = self.node(id)?;
        if !self.is_overlay_node(id)
            && let Some(parent) = node.parent
        {
            if depth <= 1 {
                return Err(UiError::DepthLimit);
            }
            self.project_editor_ancestors(parent, editor, depth - 1, projection)?;
        }
        let local = self.composite(node).transform;
        if local != Affine::IDENTITY {
            let placed = place_transform(local, self.bounds(id)?.origin());
            projection.transform = placed.then(projection.transform);
        }
        if id != editor && self.clips_descendants(id)? {
            let (clip, _) = self.padding_clip(id)?;
            projection.visible = intersect(
                projection.visible,
                projected_rect(projection.transform, clip),
            );
        }
        Ok(())
    }
}

/// Native IME geometry uses axis-aligned bounding boxes in logical window points.
pub(super) fn projected_rect(transform: Affine, rect: Rect) -> Rect {
    if transform == Affine::IDENTITY {
        return rect;
    }
    let [x0, y0, x1, y1] = rect.edges();
    let [a, b, c, d, tx, ty] = transform.coefficients();
    let (ax0, ax1, cy0, cy1) = (a * x0, a * x1, c * y0, c * y1);
    let (bx0, bx1, dy0, dy1) = (b * x0, b * x1, d * y0, d * y1);
    Rect::new(
        ax0.min(ax1) + cy0.min(cy1) + tx,
        bx0.min(bx1) + dy0.min(dy1) + ty,
        ax0.max(ax1) + cy0.max(cy1) + tx,
        bx0.max(bx1) + dy0.max(dy1) + ty,
    )
}
