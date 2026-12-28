//! Paint ordering, composed hit geometry, and hit testing in window coordinates.

use super::{
    PaintItem,
    geometry::{normalized_radii, padding_box, rounded_contains},
};
use crate::ui::{MAX_DEPTH, Node, NodeId, UiError, UiTree};
use oxiview_base::{Affine, Point, Rect};
use oxiview_style::{Display, Position};

impl UiTree {
    /// Performs geometric hit testing against committed layout and final paint order.
    /// Opacity and absence of handlers do not affect hit participation.
    pub fn hit_test(&self, position: Point) -> Result<Option<NodeId>, UiError> {
        if !position.x().is_finite() || !position.y().is_finite() {
            return Ok(None);
        }
        let _span = tracing::trace_span!("ui.hit_test").entered();
        if self.suppressed(self.arena.root)? {
            return Ok(None);
        }
        if !self.spatial.overlays.is_empty() {
            for overlay_id in self.active_overlays().into_iter().rev() {
                if let Some(hit) = self.hit_test_context(overlay_id, position)? {
                    return Ok(Some(hit));
                }
                if self.overlay_layer(overlay_id) == Some(crate::ui::OverlayLayer::Modal) {
                    return Ok(None);
                }
            }
        }
        self.hit_test_context(self.arena.root, position)
    }

    fn hit_test_context(
        &self,
        context_root: NodeId,
        position: Point,
    ) -> Result<Option<NodeId>, UiError> {
        let mut order = Vec::new();
        self.flatten_context(context_root, &mut order)?;
        for id in order.into_iter().rev() {
            if !self.node(id)?.style.hit_test {
                continue;
            }
            if self.hit_test_node_geometry(id, position)? {
                return Ok(Some(id));
            }
        }
        Ok(None)
    }

    pub(in crate::ui) fn hit_test_node_geometry(
        &self,
        id: NodeId,
        position: Point,
    ) -> Result<bool, UiError> {
        let node = self.node(id)?;
        let Some((point, origin)) = self.inverse_hit_path(node, position, true, MAX_DEPTH)? else {
            return Ok(false);
        };
        let rect = Rect::from_origin_size(origin, node.layout.size);
        Ok(rounded_contains(
            rect,
            normalized_radii(rect, node.style.border_radii),
            point,
        ))
    }

    /// Captured routes can still deliver input when a transform is singular.
    /// In that case the border-box offset supplies coordinates for that delivery.
    pub(in crate::ui) fn pointer_local_position(
        &self,
        id: NodeId,
        point: Point,
    ) -> Result<Point, UiError> {
        let (point, origin) =
            match self.inverse_hit_path(self.node(id)?, point, false, MAX_DEPTH)? {
                Some(mapped) => mapped,
                None => (point, self.bounds(id)?.origin()),
            };
        Ok(Point::new(point.x() - origin.x(), point.y() - origin.y()))
    }

    fn inverse_hit_path(
        &self,
        node: &Node,
        point: Point,
        clip_ancestors: bool,
        remaining_depth: usize,
    ) -> Result<Option<(Point, Point)>, UiError> {
        let location = node.layout.location;
        let (mut point, origin) = if !self.is_overlay_node(node.id)
            && let Some(parent) = node.parent
        {
            if remaining_depth <= 1 {
                return Err(UiError::DepthLimit);
            }
            let parent = self.node(parent)?;
            let Some((point, origin)) =
                self.inverse_hit_path(parent, point, clip_ancestors, remaining_depth - 1)?
            else {
                return Ok(None);
            };
            if clip_ancestors && self.clips_descendants(parent.id)? {
                let rect = Rect::from_origin_size(origin, parent.layout.size);
                let radii = normalized_radii(rect, parent.style.border_radii);
                let padding = padding_box(rect, radii, parent.style.layout.border_width);
                if !padding.contains(point) {
                    return Ok(None);
                }
            }
            let offset = self
                .spatial
                .viewports
                .get(parent.id.slot)
                .map_or(Point::default(), |view| view.offset);
            (
                point,
                Point::new(
                    origin.x() - offset.x() + location.x(),
                    origin.y() - offset.y() + location.y(),
                ),
            )
        } else {
            (point, location)
        };
        let transform = self.composite(node).transform;
        if transform != Affine::IDENTITY {
            let Ok(inverse) = transform.inverse() else {
                return Ok(None);
            };
            let local =
                inverse.transform_point(Point::new(point.x() - origin.x(), point.y() - origin.y()));
            point = Point::new(local.x() + origin.x(), local.y() + origin.y());
            if !point.x().is_finite() || !point.y().is_finite() {
                return Ok(None);
            }
        }
        Ok(Some((point, origin)))
    }

    fn z_eligible(&self, node: &Node) -> Result<bool, UiError> {
        if node.style.layout.position != Position::Static {
            return Ok(true);
        }
        if let Some(parent) = node.parent {
            return Ok(matches!(
                self.node(parent)?.style.layout.display,
                Display::Flex | Display::Grid
            ));
        }
        Ok(false)
    }
    fn effective_z_index(&self, node: &Node) -> Result<Option<i32>, UiError> {
        match node.style.z_index {
            Some(z) if self.z_eligible(node)? => Ok(Some(z)),
            _ => Ok(None),
        }
    }

    pub(super) fn stacking_context(&self, node: &Node) -> Result<bool, UiError> {
        Ok(self.is_composited(node) || self.effective_z_index(node)?.is_some())
    }

    // A mask or reference needs every descendant inside one retained group.
    // Grouping alone must not lift an ordinary box above later siblings.
    fn groups_subtree(&self, id: NodeId) -> bool {
        self.visual.alpha_masks.contains(id.slot) || self.visual.reference_counts.contains(id.slot)
    }

    pub(super) fn enclosing_context(&self, id: NodeId) -> Result<Option<NodeId>, UiError> {
        if self.is_overlay_node(id) {
            return Ok(None);
        }
        for ancestor in self.ancestors(id).skip(1) {
            let ancestor = ancestor?;
            if ancestor.id == self.arena.root
                || self.is_overlay_node(ancestor.id)
                || self.groups_subtree(ancestor.id)
                || self.stacking_context(ancestor)?
            {
                return Ok(Some(ancestor.id));
            }
        }
        Ok(None)
    }

    pub(super) fn items(&self, root: NodeId) -> Result<Vec<PaintItem>, UiError> {
        let mut items = Vec::new();
        let mut stack = Vec::new();
        for child in self.node(root)?.children.iter().rev() {
            stack.push((*child, false));
        }
        while let Some((id, positioned_ancestor)) = stack.pop() {
            if self.is_overlay_node(id) {
                continue;
            }
            let node = self.node(id)?;
            if node.hidden || node.style.layout.display == Display::None {
                continue;
            }
            let z_index = self.effective_z_index(node)?;
            let context = self.is_composited(node) || z_index.is_some();
            let positioned = positioned_ancestor || node.style.layout.position != Position::Static;
            let z = z_index.unwrap_or(0);
            let phase = if context && z < 0 {
                0
            } else if context && z > 0 {
                3
            } else if context || positioned {
                2
            } else {
                1
            };
            let context = context || self.groups_subtree(id);
            items.push(PaintItem {
                id,
                context,
                phase,
                z,
                ordinal: items.len(),
            });
            if !context {
                for child in node.children.iter().rev() {
                    stack.push((*child, positioned));
                }
            }
        }
        items.sort_by_key(|item| (item.phase, item.z, item.ordinal));
        Ok(items)
    }
    pub(in crate::ui) fn flatten_context(
        &self,
        root: NodeId,
        order: &mut Vec<NodeId>,
    ) -> Result<(), UiError> {
        order.push(root);
        for item in self.items(root)? {
            if item.context {
                self.flatten_context(item.id, order)?;
            } else {
                order.push(item.id);
            }
        }
        Ok(())
    }
}
