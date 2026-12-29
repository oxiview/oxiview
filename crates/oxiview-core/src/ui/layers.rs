//! Retained layer membership and display-timed custom content on the window thread.

use super::{NodeId, UiError, UiTree, View, sparse::SparseColumn};
use oxiview_platform::{FramePolicy, LayerId};
use oxiview_scene::Primitive;
use oxiview_window::FrameTiming;

type FramePaint = Box<dyn FnMut(FrameTiming) -> Vec<Primitive>>;

#[derive(Default)]
pub(super) struct Layers {
    pub(super) roots: SparseColumn<LayerId>,
    pub(super) surfaces: SparseColumn<()>,
    callbacks: Vec<(NodeId, FramePaint)>,
}

impl Layers {
    pub(super) fn is_empty(&self) -> bool {
        self.roots.is_empty()
    }

    pub(super) fn remove(&mut self, slot: usize) {
        if self.roots.remove(slot).is_some() {
            self.surfaces.remove(slot);
            self.callbacks.retain(|(id, _)| id.slot != slot);
        }
    }
}

impl View {
    /// Isolates this subtree with a fresh identity when building the view.
    pub fn repaint_boundary(self) -> Self {
        self.layer(LayerId::allocate())
    }

    /// Composites this subtree on a fresh transparent surface, then clips the
    /// result to the node's rectangular border box before compositing it into
    /// the parent. Backdrop effects inside the surface sample only its contents.
    ///
    /// This is a paint boundary. Use `Overflow::Clip` for descendant clipping
    /// and hit testing. The last layer or boundary declaration on a node wins.
    pub fn surface_boundary(self) -> Self {
        self.layer_root(LayerId::allocate(), true)
    }

    /// Marks this node as a compositing layer root when mounted on the window thread.
    pub fn layer(self, layer: LayerId) -> Self {
        self.layer_root(layer, false)
    }

    fn layer_root(self, layer: LayerId, surface: bool) -> Self {
        self.on_setup(move |tree, id| {
            let layers = &mut tree.visual.layers;
            let changed = if surface {
                layers.surfaces.insert(id.slot, ()).is_none()
            } else {
                layers.surfaces.remove(id.slot).is_some()
            };
            if layers.roots.insert(id.slot, layer) != Some(layer) || changed {
                tree.invalidate_paint_geometry();
            }
            Ok(())
        })
    }

    /// Marks a layer root and supplies its node-local primitives on each selected vsync.
    /// The window thread calls `paint` with the display's monotonic presentation prediction.
    pub fn bind_layer_frame(
        self,
        layer: LayerId,
        paint: impl FnMut(FrameTiming) -> Vec<Primitive> + 'static,
    ) -> Self {
        self.layer(layer).on_setup(move |tree, id| {
            let callbacks = &mut tree.visual.layers.callbacks;
            callbacks.retain(|(node, _)| *node != id);
            callbacks.push((id, Box::new(paint)));
            Ok(())
        })
    }
}

impl UiTree {
    /// The compositing layer rooted at this live node, if any.
    pub fn node_layer(&self, id: NodeId) -> Option<LayerId> {
        self.node(id).ok()?;
        self.visual.layers.roots.get(id.slot).copied()
    }

    /// The nearest compositing layer root, including the node itself.
    pub fn enclosing_layer(&self, id: NodeId) -> Option<LayerId> {
        if self.visual.layers.is_empty() {
            return None;
        }
        self.ancestors(id)
            .find_map(|node| self.visual.layers.roots.get(node.ok()?.id.slot).copied())
    }

    pub(super) fn refresh_layer_frames(
        &mut self,
        policy: FramePolicy,
        timing: FrameTiming,
    ) -> Result<(), UiError> {
        if !policy.is_continuous() || self.visual.layers.callbacks.is_empty() {
            return Ok(());
        }
        let mut callbacks = std::mem::take(&mut self.visual.layers.callbacks);
        let result = callbacks.iter_mut().try_for_each(|(node, paint)| {
            if policy
                .continuous_layer()
                .is_none_or(|layer| self.node_layer(*node) == Some(layer))
            {
                let content = paint(timing);
                let count = &mut self.commands.diagnostics.content_paints;
                *count = count.saturating_add(1);
                self.set_content(*node, content)?;
            }
            Ok(())
        });
        self.visual.layers.callbacks = callbacks;
        result
    }
}
