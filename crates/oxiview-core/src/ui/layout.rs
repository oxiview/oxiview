//! Layout projection and spatial invalidation.

mod observers;
pub(super) use observers::LayoutObserver;

use super::{NodeId, UiError, UiTree, commands, pointer, validate_viewport};
use oxiview_base::{Point, Rect, Size};
use oxiview_layout::{
    AvailableSpace, Dimensions, LayoutBox, LayoutChange, LayoutEngine, LayoutInput, LayoutStats,
    LayoutTree,
};
use std::collections::HashMap;

impl UiTree {
    /// Prepares logical geometry without submitting a frame.
    pub fn layout(&mut self, viewport: Size) -> Result<(), UiError> {
        if self.layout_is_current(viewport) {
            return Ok(());
        }
        self.layout_for_input(viewport, &mut |_, _, _| {}, &mut commands::Work::default())
    }

    pub(super) fn layout_is_current(&self, viewport: Size) -> bool {
        // The committed viewport was validated when layout ran.
        !self.arena.closed
            && !self.spatial.layout_dirty
            && !self.spatial.overlays.dirty
            && self.spatial.viewport == viewport
            && !self.visual.theme.has_pending_styles()
    }

    pub(super) fn layout_for_input(
        &mut self,
        viewport: Size,
        handler: &mut pointer::Handler<'_>,
        work: &mut commands::Work,
    ) -> Result<(), UiError> {
        validate_viewport(viewport)?;
        if self.arena.closed {
            return Err(UiError::Closed);
        }
        if self.visual.theme.has_pending_styles() {
            self.settle_interaction_styles(handler, work)?;
        }
        if !self.spatial.layout_dirty
            && !self.spatial.overlays.dirty
            && self.spatial.viewport == viewport
        {
            return Ok(());
        }
        self.prepare_layout_motion()?;
        self.settle_layout(viewport, handler, work, |tree, handler, work| {
            tree.run_base_and_overlay_layout(viewport, handler, work)
        })?;
        self.commit_layout_motion()?;
        self.invalidate_paint_geometry();
        Ok(())
    }

    fn settle_layout(
        &mut self,
        viewport: Size,
        handler: &mut pointer::Handler<'_>,
        work: &mut commands::Work,
        mut layout: impl FnMut(
            &mut Self,
            &mut pointer::Handler<'_>,
            &mut commands::Work,
        ) -> Result<(), UiError>,
    ) -> Result<(), UiError> {
        // Callbacks can change child sizes. Bound the feedback loop and never
        // publish mismatched layout and paint geometry to the same frame.
        for _ in 0..8 {
            layout(self, handler, work)?;
            if self.spatial.scroll_input.auto_viewports != 0 {
                self.sync_auto_scroll_extents()?;
            }
            self.notify_changed_scroll_viewports()?;
            if !self.spatial.layout_observers.is_empty() {
                self.notify_layout_observers()?;
            }
            if self.visual.theme.has_pending_styles() {
                self.settle_interaction_styles(handler, work)?;
            }
            if self.layout_is_current(viewport) {
                return Ok(());
            }
        }
        Err(UiError::BudgetExceeded)
    }

    fn run_base_and_overlay_layout(
        &mut self,
        viewport: Size,
        handler: &mut pointer::Handler<'_>,
        work: &mut commands::Work,
    ) -> Result<(), UiError> {
        let inlines = self.measure_inline_paragraphs(viewport)?;
        if self.spatial.layout_dirty || self.spatial.viewport != viewport {
            let mut engine = std::mem::take(&mut self.spatial.engine);
            let mut output = Vec::new();
            let result = {
                let mut adapter = TreeLayout {
                    tree: self,
                    output: &mut output,
                    viewport,
                };
                engine.compute(
                    &mut adapter,
                    self.arena.root,
                    viewport,
                    &self.spatial.layout_changes,
                )
            };
            self.spatial.engine = engine;
            let stats = result.map_err(|error| UiError::Layout(error.to_string()))?;
            if self.spatial.scroll_input.viewports != 0
                && (!output.is_empty() || self.spatial.viewport != viewport)
            {
                self.spatial.scroll_input.hover_pending = true;
            }
            for (id, layout) in output {
                self.commit_scroll_layout(id, layout)?;
            }
            self.spatial.viewport = viewport;
            self.spatial.layout_dirty = false;
            self.spatial.layout_changes = HashMap::new();
            self.commands.diagnostics.record_layout(stats);
            if !self.spatial.overlays.is_empty() {
                self.layout_active_overlays(viewport)?;
            }
        } else if !self.spatial.overlays.is_empty() {
            self.layout_active_overlays(viewport)?;
        } else {
            self.spatial.overlays.dirty = false;
        }
        self.place_inline_paragraphs(inlines, handler, work)
    }

    /// Prepares geometry with a caller-selected owned layout implementation.
    /// The caller-selected engine owns its reuse policy and supplies complete
    /// geometry. A successful pass supersedes the default engine's cached
    /// geometry. The next dirty default pass starts from the live tree.
    pub fn layout_with(
        &mut self,
        engine: &mut impl LayoutEngine<NodeId>,
        viewport: Size,
    ) -> Result<LayoutStats, UiError> {
        validate_viewport(viewport)?;
        if self.arena.closed {
            return Err(UiError::Closed);
        }
        if self.visual.theme.has_pending_styles() {
            self.settle_interaction_styles(&mut |_, _, _| {}, &mut commands::Work::default())?;
        }
        self.prepare_layout_motion()?;
        let mut stats = None;
        self.settle_layout(
            viewport,
            &mut |_, _, _| {},
            &mut commands::Work::default(),
            |tree, handler, work| {
                if stats.is_none() || tree.spatial.layout_dirty {
                    let latest = tree.run_external_layout(engine, viewport)?;
                    stats.get_or_insert(latest);
                } else if !tree.spatial.overlays.is_empty() {
                    let inlines = tree.measure_inline_paragraphs(viewport)?;
                    tree.layout_active_overlays(viewport)?;
                    tree.place_inline_paragraphs(inlines, handler, work)?;
                } else {
                    tree.spatial.overlays.dirty = false;
                }
                Ok(())
            },
        )?;
        self.commit_layout_motion()?;
        self.invalidate_paint_geometry();
        stats.ok_or(UiError::BudgetExceeded)
    }

    fn run_external_layout(
        &mut self,
        engine: &mut impl LayoutEngine<NodeId>,
        viewport: Size,
    ) -> Result<LayoutStats, UiError> {
        let inlines = self.measure_inline_paragraphs(viewport)?;
        let mut output = Vec::new();
        let mut adapter = TreeLayout {
            tree: self,
            output: &mut output,
            viewport,
        };
        let stats = engine
            .compute(&mut adapter, self.arena.root, viewport)
            .map_err(|error| UiError::Layout(error.to_string()))?;
        for &(id, _) in &output {
            self.node(id)?;
        }
        if self.spatial.scroll_input.viewports != 0
            && (!output.is_empty() || self.spatial.viewport != viewport)
        {
            self.spatial.scroll_input.hover_pending = true;
        }
        for (id, layout) in output {
            self.commit_scroll_layout(id, layout)?;
        }
        self.spatial.viewport = viewport;
        self.spatial.layout_dirty = false;
        self.spatial.layout_changes = HashMap::new();
        self.spatial.engine.clear_cache();
        if !self.spatial.overlays.is_empty() {
            self.layout_active_overlays(viewport)?;
        }
        self.commands.diagnostics.record_layout(stats);
        self.place_inline_paragraphs(inlines, &mut |_, _, _| {}, &mut commands::Work::default())?;
        Ok(stats)
    }

    /// Returns the committed border box after enclosing scroll offsets, in
    /// logical window coordinates before composition.
    pub fn bounds(&self, id: NodeId) -> Result<Rect, UiError> {
        self.bounds_with_scroll(id, true)
    }

    /// Returns the committed border box before scroll offsets and composition.
    pub fn layout_bounds(&self, id: NodeId) -> Result<Rect, UiError> {
        self.bounds_with_scroll(id, false)
    }

    pub(super) fn bounds_with_scroll(&self, id: NodeId, translated: bool) -> Result<Rect, UiError> {
        let path = self.surface_path(id)?;
        let mut x = 0.0;
        let mut y = 0.0;
        for ancestor in path {
            let node = self.node(ancestor)?;
            let p = node.layout.location;
            x += p.x();
            y += p.y();
            if translated && ancestor != id {
                let offset = self
                    .spatial
                    .viewports
                    .get(ancestor.slot)
                    .map(|viewport| viewport.offset);
                if let Some(offset) = offset {
                    x -= offset.x();
                    y -= offset.y();
                }
            }
        }
        Ok(Rect::from_origin_size(
            Point::new(x, y),
            self.node(id)?.layout.size,
        ))
    }

    pub(super) fn dirty_layout(
        &mut self,
        id: NodeId,
        style: bool,
        children: bool,
    ) -> Result<(), UiError> {
        let parent = self.node(id)?.parent;
        if self.has_overlay_ancestor(id)? {
            self.spatial.overlays.dirty = true;
            self.invalidate_paint_geometry();
            return Ok(());
        }
        if self.is_overlay_node(id) {
            self.spatial.overlays.dirty = true;
        }
        let change = self
            .spatial
            .layout_changes
            .entry(id)
            .or_insert(LayoutChange::Update {
                parent,
                style: false,
                children: false,
            });
        if let LayoutChange::Update {
            style: old_style,
            children: old_children,
            ..
        } = *change
        {
            *change = LayoutChange::Update {
                parent,
                style: style || old_style,
                children: children || old_children,
            };
        }
        self.spatial.layout_dirty = true;
        self.invalidate_paint_geometry();
        Ok(())
    }
}

pub(super) struct TreeLayout<'a, Root = Size> {
    pub(super) tree: &'a UiTree,
    pub(super) output: &'a mut Vec<(NodeId, LayoutBox)>,
    pub(super) viewport: Root,
}

trait RootProjection {
    fn project(&self, id: NodeId, tree: &UiTree, input: &mut LayoutInput);
}

impl RootProjection for Size {
    fn project(&self, id: NodeId, tree: &UiTree, input: &mut LayoutInput) {
        if id == tree.arena.root {
            if input.width == oxiview_layout::Length::Auto {
                input.width = oxiview_layout::Length::Points(self.width());
            }
            if input.height == oxiview_layout::Length::Auto {
                input.height = oxiview_layout::Length::Points(self.height());
            }
        }
    }
}

/// Measures the framework-owned absolute box even when a previous
/// finite-width layout truncated the run. Its descendants retain their styles.
pub(super) struct IntrinsicInlineRoot(pub(super) NodeId);

impl RootProjection for IntrinsicInlineRoot {
    fn project(&self, id: NodeId, tree: &UiTree, input: &mut LayoutInput) {
        if id == self.0 {
            input.display = oxiview_layout::Display::Flex;
        } else if tree.parent(id) == Ok(Some(self.0)) {
            // The paragraph owns the root view's position. Keep its containing
            // block for absolute descendants while measuring the root in flow.
            input.position = oxiview_layout::Position::Relative;
            input.inset = oxiview_layout::Edges::all(oxiview_layout::Length::Auto);
        }
    }
}

impl<Root: RootProjection> LayoutTree for TreeLayout<'_, Root> {
    type NodeId = NodeId;
    fn children(&self, id: NodeId) -> &[NodeId] {
        if self.tree.is_overlay_node(id) {
            return &[];
        }
        self.tree
            .node(id)
            .map_or(&[], |node| node.children.as_slice())
    }
    fn layout_input(&self, id: NodeId) -> LayoutInput {
        if self.tree.is_overlay_node(id) {
            return LayoutInput {
                display: oxiview_layout::Display::None,
                ..LayoutInput::default()
            };
        }
        let mut input = self.tree.node(id).map_or_else(
            |_| LayoutInput::default(),
            |node| {
                let mut input = crate::ui_projection::project_style(&node.style.layout);
                if node.hidden {
                    input.display = oxiview_layout::Display::None;
                }
                input
            },
        );
        self.viewport.project(id, self.tree, &mut input);
        input
    }
    fn set_layout(&mut self, id: NodeId, layout: LayoutBox) {
        self.output.push((id, layout));
    }
    fn contains_node(&self, id: NodeId) -> bool {
        self.tree.contains(id)
    }
    fn content_revision(&self, id: NodeId) -> u64 {
        self.tree.node(id).map_or(0, |node| node.content_revision)
    }
    fn first_baseline(&mut self, id: NodeId, content_width: f64) -> Option<f64> {
        self.tree.node(id).ok()?;
        self.tree
            .arena
            .measures
            .get(id.slot)?
            .first_baseline(content_width)
    }

    fn measure(
        &mut self,
        id: NodeId,
        known: Dimensions<Option<f64>>,
        available: Dimensions<AvailableSpace>,
    ) -> Dimensions<f64> {
        let node = self.tree.node(id).ok();
        if node.is_some()
            && let Some(measure) = self.tree.arena.measures.get(id.slot)
        {
            return measure.measure(known, available);
        }
        let intrinsic = node.map_or(Size::default(), |node| node.intrinsic);
        Dimensions {
            width: known.width.unwrap_or(intrinsic.width()),
            height: known.height.unwrap_or(intrinsic.height()),
        }
    }
}
