//! Scene construction and cache invalidation for the retained UI tree.

mod background;
mod border;
mod cache;
mod drawing;
mod geometry;
mod shadow;
mod stacking;

use border::BorderPainting;
use drawing::composite_kind;
use geometry::append;
pub(super) use geometry::paint_span_box;

use super::{
    Node, NodeId, UiError, UiTree,
    editable::EditorDraws,
    sparse::SparseColumn,
    text::{IDENTITY_LINEAR, TextTransformKey},
    theme::PositionedFocusRing,
};
use oxiview_base::{Affine, CornerRadii, Point, Rect, Size};
use oxiview_layout::LayoutBox;
use oxiview_platform::FramePolicy;
use oxiview_scene::{Brush, NodeId as SceneNodeId, NodeKind, Primitive, Scene};
use oxiview_window::{FrameKind, FrameStage, FrameTiming, PaintedScene, WindowFrameContext};
use std::collections::HashMap;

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
    text_key: Option<(LayoutBox, f64, TextTransformKey)>,
    background_radii: Option<CornerRadii>,
    border: Option<BorderPainting>,
    content: Option<ContentPainting>,
}

struct ContentPainting {
    clips_content: bool,
    transform: Affine,
    glyphs: Vec<Primitive>,
    text_transform: TextTransformKey,
    has_bitmap_glyphs: bool,
}

#[derive(Default)]
struct PaintFrame {
    frosted: Vec<NodeId>,
    scale: f64,
    underlay_rect: Option<Rect>,
    scene: Scene,
    prepared: Vec<(NodeId, Box<NodePainting>)>,
    editors: HashMap<NodeId, EditorDraws>,
    groups: SparseColumn<CompositeGroup>,
}

struct CompositeGroup {
    placement: Placement,
    blur_layer: Option<SceneNodeId>,
    alpha_mask_layer: Option<SceneNodeId>,
    draw_scope: SceneNodeId,
    ring: Option<Box<Placement>>,
    reference: Option<SceneNodeId>,
    draws: DrawHandles,
    origin: Point,
    own_linear: [f64; 4],
    own_draws: usize,
    context: bool,
    composite_dirty: bool,
}

/// The payload keeps its Scene identity when it changes stacking context.
struct Placement {
    // Owned by the clip chain, outside the node's own compositing layer.
    scrolls: Box<[(NodeId, SceneNodeId)]>,
    node: SceneNodeId,
    clip_root: Option<SceneNodeId>,
    scope: SceneNodeId,
}

#[derive(Default)]
struct DrawHandles {
    shadow_layers: usize,
    inset_shadow: Option<shadow::InsetGroup>,
    backdrop: Option<SceneNodeId>,
    background: Option<SceneNodeId>,
    content_root: Option<SceneNodeId>,
    text_draws: Vec<SceneNodeId>,
    text_transform: TextTransformKey,
    has_bitmap_glyphs: bool,
    border: Option<SceneNodeId>,
    custom: Vec<SceneNodeId>,
}

#[derive(Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each retained draw category can be invalidated independently"
)]
pub(super) struct DrawChanges {
    pub(super) box_shadow: bool,
    pub(super) background: bool,
    pub(super) border: bool,
    pub(super) focus_ring: bool,
    pub(super) custom: bool,
    pub(super) editor: bool,
    pub(super) reference: bool,
}

pub(super) struct PaintCache {
    frosted: Vec<NodeId>,
    scene: Scene,
    root: SceneNodeId,
    scale: f64,
    geometry_stale: bool,
    scroll_dirty: bool,
    editors: HashMap<NodeId, EditorDraws>,
    groups: SparseColumn<CompositeGroup>,
    changes: HashMap<NodeId, DrawChanges>,
    composites: Vec<NodeId>,
    inspector_overlay: Option<SceneNodeId>,
    pub(super) inspector_dirty: bool,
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
        let mut scrolls = Vec::new();
        let (scope, clip_root) =
            tree.ancestor_clips(scene, parent, id, Some(context), &mut scrolls)?;
        self.scrolls = scrolls.into_boxed_slice();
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
        &mut self,
        scene: &mut Scene,
        node: &Node,
        ring: Option<SceneNodeId>,
        focus_ring: Option<PositionedFocusRing>,
        changes: DrawChanges,
    ) -> Result<(), UiError> {
        if let Some(painting) = &node.painting {
            if changes.background
                && let Some((id, background)) =
                    self.background.zip(painting.background(&node.style))
            {
                background.replace(scene, id)?;
            }
            if changes.border
                && let Some((id, border)) = self.border.zip(painting.border.as_ref())
            {
                border.paint(
                    scene,
                    id,
                    painting.rect,
                    node.style.border_color,
                    node.style.border_gradient.as_ref(),
                )?;
            }
            if changes.focus_ring
                && let Some((id, primitive)) = ring.zip(painting.focus_ring(focus_ring))
            {
                scene.replace(id, NodeKind::Draw(primitive))?;
            }
        }
        if changes.custom
            && let Some(scope) = self.content_root
        {
            for (index, primitive) in node.content.iter().enumerate() {
                let kind = NodeKind::Draw(primitive.clone());
                if let Some(&draw) = self.custom.get(index) {
                    scene.replace(draw, kind)?;
                } else {
                    self.custom.push(append(scene, scope, kind)?);
                }
            }
            while self.custom.len() > node.content.len() {
                if let Some(draw) = self.custom.pop() {
                    scene.remove(draw)?;
                }
            }
        }
        Ok(())
    }

    fn update_text(
        &mut self,
        scene: &mut Scene,
        glyphs: Vec<Primitive>,
        text_transform: TextTransformKey,
        has_bitmap_glyphs: bool,
    ) -> Result<(), UiError> {
        let Some(scope) = self.content_root else {
            return Ok(());
        };
        let mut count = 0;
        for (index, primitive) in glyphs.into_iter().enumerate() {
            let kind = NodeKind::Draw(primitive);
            if let Some(&draw) = self.text_draws.get(index) {
                scene.replace(draw, kind)?;
            } else {
                self.text_draws
                    .push(scene.insert(Some(scope), index, kind)?);
            }
            count += 1;
        }
        for draw in self.text_draws.drain(count..).rev() {
            scene.remove(draw)?;
        }
        self.text_transform = text_transform;
        self.has_bitmap_glyphs = has_bitmap_glyphs;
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
            NodeKind::Draw(Primitive::Fill(rect, _, _)) if self.retains_scroll() => Some(
                Rect::from_origin_size(self.bounds(id).ok()?.origin(), rect.size()),
            ),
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
        if !self.visual.external.is_empty() {
            self.layout(viewport)?;
            self.prepare_external_textures(scale, None, FramePolicy::OnDemand)?;
            return self.paint_scene(scale);
        }
        if self.visual.native_views.is_empty()
            && self.visual.underlay.is_none()
            && self.layout_is_current(viewport)
            && let Some(cache) = self.current_paint_cache()
            && cache.scale == scale
            && cache.changes.is_empty()
            && cache.composites.is_empty()
            && !cache.scroll_dirty
            && !cache.inspector_dirty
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
        let Some((window, timing)) = self.visual.frame_clock.paint_frame() else {
            return self.paint_dirty_standalone(viewport, scale);
        };
        let scene = self.paint_frame(
            viewport,
            scale,
            timing,
            WindowFrameContext::current_frame_policy(),
        )?;
        self.register_painted_tree(&window);
        Ok(scene)
    }

    /// Paints a display-timed frame for a window or an offscreen caller on the tree's thread.
    /// The viewport is in logical points and scale is physical pixels per point.
    /// Vsync refreshes content selected by the sampled policy at the monotonic prediction.
    ///
    /// # Errors
    /// Returns an error for invalid dimensions or scale, or a failed layout or paint update.
    pub fn paint_frame(
        &mut self,
        viewport: Size,
        scale: f64,
        timing: FrameTiming,
        policy: FramePolicy,
    ) -> Result<PaintedScene, UiError> {
        if !(scale > 0.0 && scale < f64::INFINITY) {
            return Err(UiError::InvalidViewport);
        }
        self.advance_style_transitions(timing.predicted_presentation_timestamp)?;
        if timing.kind == FrameKind::Vsync {
            self.refresh_layer_frames(policy, timing)?;
        }
        if !self.layout_is_current(viewport) {
            WindowFrameContext::profile_current_stage(FrameStage::Layout, || {
                self.layout(viewport)
            })?;
        }
        self.prepare_external_textures(scale, Some(timing), policy)?;
        if timing.kind == FrameKind::Vsync
            && self.scroll_sample_due(timing.predicted_presentation_timestamp)
        {
            self.advance_scroll(timing.predicted_presentation_timestamp)?;
        }
        WindowFrameContext::profile_current_stage(FrameStage::ScenePaint, || {
            self.paint_scene(scale)
        })
    }

    fn paint_scene(&mut self, scale: f64) -> Result<PaintedScene, UiError> {
        let underlay = self.sample_underlay(scale)?;
        let mut scene = self.paint_retained_scene(scale)?;
        scene.native_views = self.sample_native_views()?;
        scene.underlay = underlay;
        Ok(scene)
    }

    fn paint_retained_scene(&mut self, scale: f64) -> Result<PaintedScene, UiError> {
        if let Some(cache) = self.current_paint_cache()
            && cache.scale == scale
            && cache.changes.is_empty()
            && cache.composites.is_empty()
            && !cache.scroll_dirty
            && !cache.inspector_dirty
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
            let _span = tracing::debug_span!(
                "ui.paint_update",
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

    // A reference can project geometry across two distinct viewport paths.
    // Keep its window-space contract and the underlay's overlap checks intact.
    fn retains_scroll(&self) -> bool {
        !self.visual.layers.is_empty()
            && self.visual.subtree_references.is_empty()
            && self.visual.underlay.is_none()
    }

    pub(super) fn dirty_scroll_placement(&mut self) {
        if self.retains_scroll()
            && self.pending_mask.is_none()
            && let Some(cache) = &mut self.visual.paint_cache
            && !cache.geometry_stale
        {
            cache.scroll_dirty = true;
            cache.inspector_dirty |= cache.inspector_overlay.is_some();
            self.set_paint_dirty(true);
        } else {
            self.dirty_paint();
        }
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
        let blur_layer = self.node(id).is_ok_and(|node| node.style.blur > 0.0);
        let has_mask = self.visual.alpha_masks.contains(id.slot);
        let mut mark_dirty = false;
        if let Some(cache) = &mut self.visual.paint_cache
            && !cache.geometry_stale
            && let Some(group) = cache.groups.get_mut(id.slot)
        {
            if group.blur_layer.is_some() != blur_layer
                || group.alpha_mask_layer.is_some() != has_mask
            {
                // Crossing zero changes the owner of every descendant draw and focus ring.
                cache.geometry_stale = true;
            } else if !group.composite_dirty {
                group.composite_dirty = true;
                cache.composites.push(id);
            }
            mark_dirty = true;
        }
        if mark_dirty {
            self.set_paint_dirty(true);
        }
    }

    pub(super) fn repaint_backdrops(&mut self) -> bool {
        if self.current_paint_cache().is_some_and(|cache| {
            !cache.frosted.is_empty()
                || cache
                    .groups
                    .iter()
                    .any(|(_, group)| group.draws.backdrop.is_some())
        }) {
            self.invalidate_paint_geometry();
            return true;
        }
        false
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
        let span = tracing::debug_span!(
            "ui.paint",
            nodes = self.len(),
            painted_nodes = tracing::field::Empty
        );
        let _entered = span.enter();
        let mut frame = PaintFrame {
            scale,
            underlay_rect: self.underlay_rect()?,
            ..PaintFrame::default()
        };
        let root = frame.scene.insert(
            None,
            0,
            NodeKind::Transform(Affine::new([scale, 0.0, 0.0, scale, 0.0, 0.0])),
        )?;
        if !self.suppressed(self.arena.root)? {
            self.paint_context(&mut frame, root, self.arena.root, None, IDENTITY_LINEAR)?;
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
                    self.paint_context(&mut frame, root, overlay_id, None, IDENTITY_LINEAR)?;
                }
            }
        }
        self.mount_subtree_references(&mut frame)?;
        let inspector_overlay = self.paint_inspector_highlight(&mut frame.scene, root, scale)?;
        let PaintFrame {
            frosted,
            scale: _,
            underlay_rect: _,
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
            frosted,
            scene: scene.clone(),
            root,
            scale,
            geometry_stale: false,
            scroll_dirty: false,
            editors,
            groups,
            changes: HashMap::new(),
            composites: Vec::new(),
            inspector_overlay,
            inspector_dirty: false,
        });
        self.set_paint_dirty(false);
        Ok(PaintedScene {
            scene,
            root,
            native_views: Default::default(),
            underlay: None,
        })
    }
}

#[cfg(test)]
#[path = "composition_tests.rs"]
mod composition_tests;
