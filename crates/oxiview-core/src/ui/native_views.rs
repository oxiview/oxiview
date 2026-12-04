//! Native child mounts, rectangular airspace and responder handoff.

use super::{FocusPolicy, NodeId, UiError, UiTree, View};
use oxiview_base::{NativeViewHandle, NativeViewId, NativeViewLease, Point, Rect};
use oxiview_platform::{NativeChildViewPlacement, NativeChildViews};
use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
    sync::Arc,
};

type Mount = (NodeId, Arc<NativeViewLease>);

#[derive(Default)]
pub(super) struct Mounts {
    ordered: Vec<Mount>,
    overlaps: HashSet<(NodeId, NativeViewId)>,
}

impl Mounts {
    pub(super) fn is_empty(&self) -> bool {
        self.ordered.is_empty()
    }
    pub(super) fn contains(&self, node: Option<NodeId>) -> bool {
        self.ordered.iter().any(|(id, _)| Some(*id) == node)
    }
    pub(super) fn remove(&mut self, slot: usize) {
        self.ordered.retain(|(id, _)| id.slot != slot);
    }
}

impl View {
    /// Embeds a system view at this node's full layout size, with rectangular viewport clipping.
    /// Native views occupy airspace above all self-drawn content. An intersecting self-drawn
    /// overlay cannot cover the native view and emits an airspace overlap diagnostic.
    /// The default focus policy is Tab. Use `focusable` to override it.
    pub fn native_view(mut self, handle: NativeViewHandle) -> Self {
        self.native_view = Some(handle);
        self
    }
}

impl UiTree {
    pub(super) fn mount_native_view(
        &mut self,
        node: NodeId,
        handle: NativeViewHandle,
    ) -> Result<(), UiError> {
        let lease = handle
            .try_acquire()
            .ok_or(UiError::NativeViewUnavailable(handle.id()))?;
        self.change_focus_policy(node, FocusPolicy::Tab)?;
        self.visual
            .native_views
            .ordered
            .push((node, Arc::new(lease)));
        Ok(())
    }

    pub(super) fn native_responder_changed(
        &mut self,
        id: NativeViewId,
        focused: bool,
    ) -> Result<(), UiError> {
        let Some(node) = self
            .visual
            .native_views
            .ordered
            .iter()
            .find_map(|(node, lease)| (lease.handle().id() == id).then_some(*node))
        else {
            return Ok(());
        };
        if focused {
            if self.focus_eligible(node)? && self.native_geometry(node)?.2 {
                self.transition_focus(Some(node), Some(false))?;
            } else {
                // Reconcile a native click that raced visibility or focus eligibility.
                self.set_paint_dirty(true);
            }
        } else if self.focused_node() == Some(node) {
            self.transition_focus(None, None)?;
        }
        Ok(())
    }

    fn native_geometry(&self, node: NodeId) -> Result<(Rect, Rect, bool), UiError> {
        let frame = self.bounds(node)?;
        let mut clip = intersect(
            frame,
            Rect::from_origin_size(Point::default(), self.spatial.viewport),
        );
        let mut visible = !self.suppressed(node)?;
        for id in self.surface_path(node)? {
            visible &= self.composite(self.node(id)?).opacity > 0.0;
            if id != node && self.clips_descendants(id)? {
                clip = intersect(clip, self.padding_clip(id)?.0);
            }
        }
        Ok((frame, clip, visible && positive(clip)))
    }

    fn ordered_mounts(&self, overlays: &[NodeId]) -> Result<Cow<'_, [Mount]>, UiError> {
        let mounts = &self.visual.native_views.ordered;
        if mounts.len() < 2 {
            return Ok(Cow::Borrowed(mounts));
        }
        let mut order = Vec::new();
        self.flatten_context(self.root(), &mut order)?;
        for overlay in overlays {
            self.flatten_context(*overlay, &mut order)?;
        }
        let rank: HashMap<_, _> = order
            .into_iter()
            .enumerate()
            .map(|(i, id)| (id, i))
            .collect();
        let mut ordered = mounts.clone();
        ordered.sort_by_key(|(id, _)| rank.get(id).copied());
        Ok(Cow::Owned(ordered))
    }

    pub(super) fn sample_native_views(&mut self) -> Result<NativeChildViews, UiError> {
        let mut views = NativeChildViews::default();
        if self.visual.native_views.is_empty() {
            self.visual.native_views.overlaps.clear();
            self.commands.diagnostics.native_view_overlay_overlaps = 0;
            return Ok(views);
        }
        let overlays = self.active_overlays();
        let mounts = self.ordered_mounts(&overlays)?;
        let mut overlay_bounds = Vec::with_capacity(overlays.len());
        for overlay in overlays {
            let node = self.node(overlay)?;
            if self.composite(node).opacity > 0.0 {
                overlay_bounds.push((overlay, self.layout_motion_bounds(overlay, true)?));
            }
        }
        let mut overlaps = HashSet::new();
        for (node, lease) in mounts.iter() {
            let id = lease.handle().id();
            let (frame, clip, visible) = self.native_geometry(*node)?;
            let visible = visible && lease.handle().is_valid();
            if self.focused_node() == Some(*node) {
                views.focused = Some(id);
            }
            if visible {
                for &(overlay, rect) in &overlay_bounds {
                    if positive(intersect(clip, rect)) {
                        overlaps.insert((overlay, id));
                    }
                }
            }
            views.placements.push(NativeChildViewPlacement {
                lease: lease.clone(),
                frame,
                clip,
                visible,
            });
        }
        for (overlay, view) in overlaps.difference(&self.visual.native_views.overlaps) {
            tracing::warn!(
                ?overlay,
                ?view,
                "self-drawn overlay intersects native child view"
            );
        }
        self.commands.diagnostics.native_view_overlay_overlaps = overlaps.len();
        self.visual.native_views.overlaps = overlaps;
        Ok(views)
    }
}

fn positive(rect: Rect) -> bool {
    rect.size().width() > 0.0 && rect.size().height() > 0.0
}

fn intersect(a: Rect, b: Rect) -> Rect {
    let [l, t, r, d] = a.edges();
    let [x, y, z, w] = b.edges();
    let left = l.max(x);
    let top = t.max(y);
    Rect::new(left, top, r.min(z).max(left), d.min(w).max(top))
}
