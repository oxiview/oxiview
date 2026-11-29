mod cache;
mod geometry;

use geometry::{
    append, focus_ring_shape, inset, normalized_radii, padding_box, reduce_radii, rounded_contains,
};

use super::{
    MAX_DEPTH, Node, NodeId, UiError, UiTree, composition::place_transform, editable::EditorDraws,
    sparse::SparseColumn, theme::PositionedFocusRing,
};
use oxiview_base::{Affine, Color, CornerRadii, Point, Rect, Size};
use oxiview_layout::LayoutBox;
use oxiview_scene::{Brush, Clip, NodeId as SceneNodeId, NodeKind, Primitive, Scene};
use oxiview_style::{Display, Position};
use oxiview_window::{FrameKind, PaintedScene};
use std::{collections::HashMap, rc::Rc};

struct PaintItem {
    id: NodeId,
    context: bool,
    phase: u8,
    z: i32,
    ordinal: usize,
}

// Prepared drawing is independent of its placement in the stacking order.
pub(super) struct NodePainting {
    rect: Rect,
    text_key: Option<(LayoutBox, f64)>,
    background_radii: Option<CornerRadii>,
    border: Option<BorderPainting>,
    content: Option<ContentPainting>,
}

struct BorderPainting {
    clip: Clip,
    rect: Rect,
    radii: CornerRadii,
    width: f64,
}

struct ContentPainting {
    clip: Option<Clip>,
    transform: Affine,
    glyphs: Vec<Primitive>,
}

#[derive(Default)]
struct PaintFrame {
    scene: Scene,
    prepared: Vec<(NodeId, Box<NodePainting>)>,
    editors: HashMap<NodeId, EditorDraws>,
    groups: SparseColumn<CompositeGroup>,
}

struct CompositeGroup {
    placement: Placement,
    ring: Option<Box<Placement>>,
    draws: DrawHandles,
    origin: Point,
    own_draws: usize,
    context: bool,
    composite_dirty: bool,
}

/// The payload keeps its Scene identity when it changes stacking context.
struct Placement {
    node: SceneNodeId,
    clip_root: Option<SceneNodeId>,
    scope: SceneNodeId,
}

#[derive(Default)]
struct DrawHandles {
    background: Option<SceneNodeId>,
    content_root: Option<SceneNodeId>,
    border: Option<SceneNodeId>,
    custom: Vec<SceneNodeId>,
}

#[derive(Default)]
pub(super) struct DrawChanges {
    pub(super) background: bool,
    pub(super) border: bool,
    pub(super) focus_ring: bool,
    pub(super) custom: bool,
    pub(super) editor: bool,
}

pub(super) struct PaintCache {
    scene: Scene,
    root: SceneNodeId,
    scale: f64,
    geometry_stale: bool,
    editors: HashMap<NodeId, EditorDraws>,
    groups: SparseColumn<CompositeGroup>,
    changes: HashMap<NodeId, DrawChanges>,
    composites: Vec<NodeId>,
}

impl Placement {
    fn move_to(
        &mut self,
        tree: &UiTree,
        scene: &mut Scene,
        id: NodeId,
        context: NodeId,
        parent: SceneNodeId,
    ) -> Result<SceneNodeId, UiError> {
        if self.scope == parent {
            return Ok(self.clip_root.unwrap_or(self.node));
        }
        let index = scene.children(Some(parent))?.len();
        let (scope, clip_root) = tree.ancestor_clips(scene, parent, index, id, Some(context))?;
        let index = scene.children(Some(scope))?.len();
        scene.reparent(self.node, Some(scope), index)?;
        if let Some(old_clip) = self.clip_root {
            scene.remove(old_clip)?;
        }
        self.clip_root = clip_root;
        self.scope = parent;
        Ok(clip_root.unwrap_or(self.node))
    }
}

impl DrawHandles {
    fn replace(
        &self,
        scene: &mut Scene,
        node: &Node,
        ring: Option<SceneNodeId>,
        focus_ring: Option<PositionedFocusRing>,
        changes: DrawChanges,
    ) -> Result<(), UiError> {
        if let Some(painting) = &node.painting {
            if changes.background
                && let Some((id, primitive)) = self
                    .background
                    .zip(painting.background(node.style.background))
            {
                scene.replace(id, NodeKind::Draw(primitive))?;
            }
            if changes.border
                && let Some((id, border)) = self.border.zip(painting.border.as_ref())
            {
                scene.replace(
                    id,
                    NodeKind::Draw(border.primitive(node.style.border_color)),
                )?;
            }
            if changes.focus_ring
                && let Some((id, primitive)) = ring.zip(painting.focus_ring(focus_ring))
            {
                scene.replace(id, NodeKind::Draw(primitive))?;
            }
        }
        if changes.custom {
            // A length change invalidates the Scene and its handles before paint.
            for (&id, primitive) in self.custom.iter().zip(&node.content) {
                scene.replace(id, NodeKind::Draw(primitive.clone()))?;
            }
        }
        Ok(())
    }
}

impl UiTree {
    fn current_paint_cache(&self) -> Option<&PaintCache> {
        self.visual
            .paint_cache
            .as_ref()
            .filter(|cache| !cache.geometry_stale)
    }

    /// Scene transform containing the glyphs and custom draws from the most
    /// recent paint of this node. Inspect it before changing the tree.
    pub fn painted_content_node(&self, id: NodeId) -> Option<SceneNodeId> {
        if !self.contains(id) {
            return None;
        }
        self.current_paint_cache()?
            .groups
            .get(id.slot)?
            .draws
            .content_root
    }

    /// Returns the logical rectangle actually emitted for a node's background.
    /// Inspect the snapshot from the most recent paint before changing the tree.
    pub fn painted_background_bounds(&self, snapshot: &PaintedScene, id: NodeId) -> Option<Rect> {
        if !self.contains(id) {
            return None;
        }
        let draw = self
            .current_paint_cache()?
            .groups
            .get(id.slot)?
            .draws
            .background?;
        match snapshot.scene.content(draw).ok()? {
            NodeKind::Draw(Primitive::Fill(rect, _, _)) => Some(*rect),
            _ => None,
        }
    }

    /// Prepares a complete scene with one logical-to-physical root transform.
    /// Paint-only draw edits reuse the existing Scene structure.
    /// Inside a window's paint callback, retained motion uses that frame's prediction.
    pub fn paint(&mut self, viewport: Size, scale: f64) -> Result<PaintedScene, UiError> {
        if !(scale > 0.0 && scale < f64::INFINITY) {
            return Err(UiError::InvalidViewport);
        }
        if self.visual.frame_clock.has_active_paint_frame() {
            return self.paint_in_window_frame(viewport, scale);
        }
        if self.layout_is_current(viewport)
            && let Some(cache) = self.current_paint_cache()
            && cache.scale == scale
            && cache.changes.is_empty()
            && cache.composites.is_empty()
        {
            let scene = cache.snapshot();
            self.commands.diagnostics.scene_cache_hits =
                self.commands.diagnostics.scene_cache_hits.saturating_add(1);
            self.set_paint_dirty(false);
            return Ok(scene);
        }
        self.paint_dirty_standalone(viewport, scale)
    }

    #[inline(never)]
    fn paint_dirty_standalone(
        &mut self,
        viewport: Size,
        scale: f64,
    ) -> Result<PaintedScene, UiError> {
        if !self.layout_is_current(viewport) {
            self.layout(viewport)?;
        }
        self.paint_scene(scale)
    }

    #[inline(never)]
    fn paint_in_window_frame(
        &mut self,
        viewport: Size,
        scale: f64,
    ) -> Result<PaintedScene, UiError> {
        let frame = self.visual.frame_clock.paint_frame();
        if let Some((_, timing)) = &frame {
            self.advance_style_transitions(timing.predicted_presentation_timestamp)?;
        }
        if !self.layout_is_current(viewport) {
            self.layout(viewport)?;
        }
        if let Some((_, timing)) = &frame
            && timing.kind == FrameKind::Vsync
            && self.scroll_sample_due(timing.predicted_presentation_timestamp)
        {
            self.advance_scroll(timing.predicted_presentation_timestamp)?;
        }
        let scene = self.paint_scene(scale)?;
        if let Some((window, _)) = frame {
            self.register_painted_tree(&window);
        }
        Ok(scene)
    }

    fn paint_scene(&mut self, scale: f64) -> Result<PaintedScene, UiError> {
        if let Some(cache) = self.current_paint_cache()
            && cache.scale == scale
            && cache.changes.is_empty()
            && cache.composites.is_empty()
        {
            let scene = cache.snapshot();
            self.commands.diagnostics.scene_cache_hits =
                self.commands.diagnostics.scene_cache_hits.saturating_add(1);
            self.set_paint_dirty(false);
            return Ok(scene);
        }
        self.repaint(scale)
    }

    fn repaint(&mut self, scale: f64) -> Result<PaintedScene, UiError> {
        if let Some(mut cache) = self.visual.paint_cache.take()
            && cache.scale == scale
            && !cache.geometry_stale
        {
            let draw_changes = cache.changes.len();
            let _span = tracing::info_span!(
                "ui_paint_update",
                draw_changes,
                composite_changes = cache.composites.len()
            )
            .entered();
            // A failed replacement drops this cache. Earlier snapshots are
            // independent, and the next paint rebuilds from the live tree.
            cache.update(self)?;
            self.commands.diagnostics.record_scene_update(draw_changes);
            let painted = cache.snapshot();
            self.visual.paint_cache = Some(cache);
            self.set_paint_dirty(false);
            return Ok(painted);
        }
        self.set_paint_dirty(true);
        self.build_scene(scale)
    }

    pub(super) fn dirty_draws(&mut self, id: NodeId) -> Option<&mut DrawChanges> {
        self.set_paint_dirty(true);
        self.visual
            .paint_cache
            .as_mut()
            .filter(|cache| !cache.geometry_stale)
            .map(|cache| cache.changes.entry(id).or_default())
    }

    pub(super) fn dirty_composite(&mut self, id: NodeId) {
        let mut mark_dirty = false;
        if let Some(cache) = &mut self.visual.paint_cache
            && !cache.geometry_stale
            && let Some(group) = cache.groups.get_mut(id.slot)
        {
            if !group.composite_dirty {
                group.composite_dirty = true;
                cache.composites.push(id);
            }
            mark_dirty = true;
        }
        if mark_dirty {
            self.set_paint_dirty(true);
        }
    }

    pub(super) fn invalidate_paint_geometry(&mut self) {
        // Layout can publish geometry without preparing a frame. Retire the
        // old Scene when a subsequent paint can replace it.
        if let Some(cache) = &mut self.visual.paint_cache {
            cache.geometry_stale = true;
        }
        self.set_paint_dirty(true);
    }

    fn build_scene(&mut self, scale: f64) -> Result<PaintedScene, UiError> {
        let span = tracing::info_span!(
            "ui_paint",
            nodes = self.len(),
            painted_nodes = tracing::field::Empty
        );
        let _entered = span.enter();
        let mut frame = PaintFrame::default();
        let root = frame.scene.insert(
            None,
            0,
            NodeKind::Transform(Affine::new([scale, 0.0, 0.0, scale, 0.0, 0.0])),
        )?;
        if !self.suppressed(self.arena.root)? {
            self.paint_context(&mut frame, root, self.arena.root, None, scale)?;
            if !self.spatial.overlays.is_empty() {
                for overlay_id in self.active_overlays() {
                    if let Some(scrim) = self.overlay_scrim(overlay_id) {
                        let [_, _, _, alpha] = scrim.to_srgb();
                        if alpha > 0.0 {
                            let rect =
                                Rect::from_origin_size(Point::default(), self.spatial.viewport);
                            append(
                                &mut frame.scene,
                                root,
                                NodeKind::Draw(Primitive::Fill(
                                    rect,
                                    CornerRadii::default(),
                                    Brush::Solid(scrim),
                                )),
                            )?;
                        }
                    }
                    self.paint_context(&mut frame, root, overlay_id, None, scale)?;
                }
            }
        }
        let PaintFrame {
            scene,
            prepared,
            editors,
            groups,
        } = frame;
        let painted_nodes = prepared.len();
        for (id, painting) in prepared {
            self.node_mut(id)?.painting = Some(painting);
            if let Some(styles) = self.visual.node_styles.get_mut(id.slot) {
                styles.painted = true;
            }
        }
        span.record("painted_nodes", painted_nodes);
        self.commands
            .diagnostics
            .record_scene_build(groups.len(), painted_nodes);
        self.visual.paint_cache = Some(PaintCache {
            scene: scene.clone(),
            root,
            scale,
            geometry_stale: false,
            editors,
            groups,
            changes: HashMap::new(),
            composites: Vec::new(),
        });
        self.set_paint_dirty(false);
        Ok(PaintedScene { scene, root })
    }

    /// Performs geometric hit testing against committed layout and final paint order.
    /// Opacity and absence of handlers do not affect hit participation.
    pub fn hit_test(&self, position: Point) -> Result<Option<NodeId>, UiError> {
        if !position.x().is_finite() || !position.y().is_finite() {
            return Ok(None);
        }
        let _span = tracing::trace_span!("ui_hit_test").entered();
        if self.suppressed(self.arena.root)? {
            return Ok(None);
        }
        if !self.spatial.overlays.is_empty() {
            for overlay_id in self.active_overlays().into_iter().rev() {
                if let Some(hit) = self.hit_test_context(overlay_id, position)? {
                    return Ok(Some(hit));
                }
                if self.overlay_layer(overlay_id) == Some(super::OverlayLayer::Modal) {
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
            let node = self.node(id)?;
            if !node.style.hit_test {
                continue;
            }
            if let Some((point, origin)) = self.inverse_hit_path(node, position, true, MAX_DEPTH)? {
                let rect = Rect::from_origin_size(origin, node.layout.size);
                if rounded_contains(rect, normalized_radii(rect, node.style.border_radii), point) {
                    return Ok(Some(id));
                }
            }
        }
        Ok(None)
    }

    /// Captured routes can still deliver input when a transform is singular.
    /// In that case the border-box offset supplies coordinates for that delivery.
    pub(super) fn pointer_local_position(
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
                let (clip, radii) = padding_box(rect, radii, parent.style.layout.border_width);
                if !rounded_contains(clip, radii, point) {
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

    fn stacking_context(&self, node: &Node) -> Result<bool, UiError> {
        Ok(self.is_composited(node) || self.effective_z_index(node)?.is_some())
    }

    fn enclosing_context(&self, id: NodeId) -> Result<Option<NodeId>, UiError> {
        if self.is_overlay_node(id) {
            return Ok(None);
        }
        for ancestor in self.ancestors(id).skip(1) {
            let ancestor = ancestor?;
            if ancestor.id == self.arena.root
                || self.is_overlay_node(ancestor.id)
                || self.stacking_context(ancestor)?
            {
                return Ok(Some(ancestor.id));
            }
        }
        Ok(None)
    }

    fn items(&self, root: NodeId) -> Result<Vec<PaintItem>, UiError> {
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
    fn flatten_context(&self, root: NodeId, order: &mut Vec<NodeId>) -> Result<(), UiError> {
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
    fn paint_context(
        &self,
        frame: &mut PaintFrame,
        parent: SceneNodeId,
        id: NodeId,
        clip_from: Option<NodeId>,
        scale: f64,
    ) -> Result<(), UiError> {
        let mut focus_rings = Vec::new();
        let scope = self.paint_node(frame, parent, id, clip_from, scale, &mut focus_rings)?;
        for item in self.items(id)? {
            if item.context {
                self.paint_context(frame, scope, item.id, Some(id), scale)?;
            } else {
                self.paint_node(frame, scope, item.id, Some(id), scale, &mut focus_rings)?;
            }
        }
        for node in focus_rings {
            self.paint_focus_ring(frame, scope, node, id)?;
        }
        Ok(())
    }
    fn ancestor_clips(
        &self,
        scene: &mut Scene,
        mut parent: SceneNodeId,
        mut index: usize,
        id: NodeId,
        clip_from: Option<NodeId>,
    ) -> Result<(SceneNodeId, Option<SceneNodeId>), UiError> {
        let Some(clip_from) = clip_from.filter(|&from| from != id) else {
            return Ok((parent, None));
        };
        let mut ancestors = Vec::new();
        for ancestor in self.ancestors(id).skip(1) {
            let ancestor = ancestor?;
            if self.clips_descendants(ancestor.id)? {
                ancestors.push(ancestor.id);
            }
            if clip_from == ancestor.id || self.is_overlay_node(ancestor.id) {
                break;
            }
        }
        let mut clip_root = None;
        for ancestor in ancestors.into_iter().rev() {
            let (rect, radii) = self.padding_clip(ancestor)?;
            parent = scene.insert(
                Some(parent),
                index,
                NodeKind::Clip(Clip::RoundedRect(rect, radii)),
            )?;
            clip_root.get_or_insert(parent);
            index = 0;
        }
        Ok((parent, clip_root))
    }

    fn mount_placement(
        &self,
        scene: &mut Scene,
        parent: SceneNodeId,
        id: NodeId,
        context: Option<NodeId>,
        kind: NodeKind,
    ) -> Result<Placement, UiError> {
        let index = scene.children(Some(parent))?.len();
        let (scope, clip_root) = self.ancestor_clips(scene, parent, index, id, context)?;
        Ok(Placement {
            node: append(scene, scope, kind)?,
            clip_root,
            scope: parent,
        })
    }

    fn paint_node(
        &self,
        frame: &mut PaintFrame,
        parent: SceneNodeId,
        id: NodeId,
        context: Option<NodeId>,
        scale: f64,
        focus_rings: &mut Vec<NodeId>,
    ) -> Result<SceneNodeId, UiError> {
        let node = self.node(id)?;
        let rect = self.bounds(id)?;
        let origin = rect.origin();
        let placement = self.mount_placement(
            &mut frame.scene,
            parent,
            id,
            context,
            composite_kind(self.composite(node), origin),
        )?;
        let group = placement.node;
        // Absolute logical origin is part of rect. A fractional ancestor
        // translation can change device glyph phase even with a clean local box.
        let text_key = self
            .arena
            .texts
            .contains(node.id.slot)
            .then_some((node.layout, scale));
        let draws = if let Some(painting) = &node.painting
            && painting.rect == rect
            && painting.text_key == text_key
        {
            painting.emit(&mut frame.scene, group, node)?
        } else {
            let painting = Box::new(NodePainting::prepare(
                node,
                rect,
                text_key,
                self.arena.texts.get(node.id.slot),
                self.clips_descendants(node.id)?,
            )?);
            let draws = painting.emit(&mut frame.scene, group, node)?;
            frame.prepared.push((id, painting));
            draws
        };
        if !self.interaction.editors.is_empty()
            && let Some(editor) = self.interaction.editors.get(id.slot)
        {
            let viewport = self.editor_viewport(id)?;
            frame.editors.insert(
                id,
                EditorDraws::mount(&mut frame.scene, group, editor, viewport, scale)?,
            );
        }
        if self
            .visual
            .node_styles
            .get(node.id.slot)
            .and_then(|styles| styles.focus_ring)
            .is_some()
        {
            focus_rings.push(id);
        }
        frame.groups.insert(
            id.slot,
            CompositeGroup {
                placement,
                ring: None,
                draws,
                origin,
                own_draws: frame.scene.children(Some(group))?.len(),
                context: context.is_none() || self.stacking_context(node)?,
                composite_dirty: false,
            },
        );
        Ok(group)
    }

    fn paint_focus_ring(
        &self,
        frame: &mut PaintFrame,
        parent: SceneNodeId,
        id: NodeId,
        context: NodeId,
    ) -> Result<(), UiError> {
        let node = self.node(id)?;
        let rect = self.bounds(id)?;
        let radii = normalized_radii(rect, node.style.border_radii);
        if let Some(ring) = self
            .visual
            .node_styles
            .get(node.id.slot)
            .and_then(|styles| styles.focus_ring)
            .and_then(|ring| focus_ring_shape(rect, radii, ring))
            && let Some(group) = frame.groups.get_mut(id.slot)
        {
            let ring = self.mount_placement(
                &mut frame.scene,
                parent,
                id,
                Some(context),
                NodeKind::Draw(ring),
            )?;
            group.ring = Some(Box::new(ring));
        }
        Ok(())
    }
    pub(super) fn padding_clip(&self, id: NodeId) -> Result<(Rect, CornerRadii), UiError> {
        let node = self.node(id)?;
        let rect = self.bounds(id)?;
        let radii = normalized_radii(rect, node.style.border_radii);
        Ok(padding_box(rect, radii, node.style.layout.border_width))
    }
}

fn composite_kind(composite: super::composition::Composite, origin: Point) -> NodeKind {
    NodeKind::Composite {
        transform: place_transform(composite.transform, origin),
        opacity: composite.opacity,
    }
}

impl NodePainting {
    fn prepare(
        node: &Node,
        rect: Rect,
        text_key: Option<(LayoutBox, f64)>,
        text: Option<&Rc<super::text::TextNode>>,
        clips: bool,
    ) -> Result<Self, UiError> {
        let radii = normalized_radii(rect, node.style.border_radii);
        let border_width = node.style.layout.border_width;
        let size = rect.size();
        let background_radii = (size.width() > 0.0 && size.height() > 0.0).then_some(radii);
        let width = border_width.min(size.width()).min(size.height());
        let border = (background_radii.is_some() && width > 0.0).then(|| BorderPainting {
            clip: Clip::RoundedRect(rect, radii),
            rect: inset(rect, width / 2.0),
            radii: reduce_radii(radii, width / 2.0),
            width,
        });
        let content = if node.content.is_empty() && text.is_none() {
            None
        } else {
            let origin = rect.origin();
            let clip = clips.then(|| {
                let (inner, radii) = padding_box(rect, radii, border_width);
                Clip::RoundedRect(inner, radii)
            });
            let glyphs = match (text, text_key) {
                (Some(text), Some((layout, scale))) => text.primitives(layout, origin, scale)?,
                _ => Vec::new(),
            };
            Some(ContentPainting {
                clip,
                transform: Affine::new([1.0, 0.0, 0.0, 1.0, origin.x(), origin.y()]),
                glyphs,
            })
        };
        Ok(Self {
            rect,
            text_key,
            background_radii,
            border,
            content,
        })
    }

    fn background(&self, color: Color) -> Option<Primitive> {
        self.background_radii
            .map(|radii| Primitive::Fill(self.rect, radii, Brush::Solid(color)))
    }

    fn focus_ring(&self, ring: Option<PositionedFocusRing>) -> Option<Primitive> {
        focus_ring_shape(self.rect, self.background_radii?, ring?)
    }

    fn emit(
        &self,
        scene: &mut Scene,
        parent: SceneNodeId,
        node: &Node,
    ) -> Result<DrawHandles, UiError> {
        let mut draws = DrawHandles::default();
        if let Some(background) = self.background(node.style.background) {
            draws.background = Some(append(scene, parent, NodeKind::Draw(background))?);
        }
        if let Some(border) = &self.border {
            let clip = append(scene, parent, NodeKind::Clip(border.clip.clone()))?;
            let stroke = border.primitive(node.style.border_color);
            draws.border = Some(append(scene, clip, NodeKind::Draw(stroke))?);
        }
        if let Some(content) = &self.content {
            let scope = if let Some(clip) = &content.clip {
                append(scene, parent, NodeKind::Clip(clip.clone()))?
            } else {
                parent
            };
            let scope = append(scene, scope, NodeKind::Transform(content.transform))?;
            draws.content_root = Some(scope);
            for primitive in &content.glyphs {
                append(scene, scope, NodeKind::Draw(primitive.clone()))?;
            }
            for primitive in &node.content {
                draws
                    .custom
                    .push(append(scene, scope, NodeKind::Draw(primitive.clone()))?);
            }
        }
        Ok(draws)
    }
}

impl BorderPainting {
    fn primitive(&self, color: Color) -> Primitive {
        Primitive::Stroke(self.rect, self.radii, self.width, Brush::Solid(color))
    }
}

#[cfg(test)]
#[path = "composition_tests.rs"]
mod composition_tests;
