//! Mounts external content in node-local layout bounds and routes publication wakes.

use super::{NodeId, UiError, UiTree, View};
use oxiview_base::{PixelSize, Rect, Size};
use oxiview_platform::{FramePolicy, WindowWaker};
use oxiview_scene::{ExternalTexture, Primitive};
use oxiview_window::{FrameKind, FrameTiming};

/// Window-thread port for an external image filling a retained node's layout box.
pub trait ExternalTextureSource {
    /// Attaches publication notifications to the owning window.
    fn bind_window(&mut self, _waker: &WindowWaker) {}
    /// Consumes outstanding publication demand on the window thread.
    fn take_published(&mut self) -> bool {
        false
    }
    /// Returns content for this physical-pixel extent. A window frame supplies
    /// its display prediction. An untimed standalone paint reads existing content.
    ///
    /// # Errors
    /// Returns the producer's failure if it cannot prepare its frame.
    fn prepare(
        &mut self,
        size: PixelSize,
        timing: Option<FrameTiming>,
    ) -> Result<ExternalTexture, UiError>;
}

#[derive(Default)]
pub(super) struct ExternalSources {
    nodes: Vec<Mount>,
    waker: Option<WindowWaker>,
}

struct Mount {
    id: NodeId,
    source: Box<dyn ExternalTextureSource>,
    prepared: Option<(Size, PixelSize)>,
}

impl ExternalSources {
    pub(super) fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub(super) fn contains(&self, id: NodeId) -> bool {
        self.nodes.iter().any(|mount| mount.id == id)
    }

    pub(super) fn remove(&mut self, slot: usize) {
        self.nodes.retain(|mount| mount.id.slot != slot);
    }
}

impl View {
    /// Places external content in a fixed node-local rectangle in logical points.
    pub fn external_texture(self, rect: Rect, texture: ExternalTexture) -> Self {
        self.content(vec![Primitive::ExternalTexture(rect, texture)])
    }

    /// Fills the node's layout box with a display-timed external source.
    pub fn bind_external_texture(self, mut source: impl ExternalTextureSource + 'static) -> Self {
        self.on_setup(move |tree, id| {
            let sources = &mut tree.visual.external;
            if let Some(waker) = &sources.waker {
                source.bind_window(waker);
            }
            sources.remove(id.slot);
            sources.nodes.push(Mount {
                id,
                source: Box::new(source),
                prepared: None,
            });
            Ok(())
        })
    }
}

impl UiTree {
    /// Connects mounted sources to their window and consumes pending publications.
    /// Called by the window host during event dispatch, before publishing frame demand.
    pub fn poll_external_textures(&mut self, waker: &WindowWaker) {
        let sources = &mut self.visual.external;
        if sources.waker.is_none() {
            for mount in &mut sources.nodes {
                mount.source.bind_window(waker);
            }
            sources.waker = Some(waker.clone());
        }
        if sources.nodes.is_empty() {
            return;
        }
        let mut nodes = std::mem::take(&mut sources.nodes);
        for mount in &mut nodes {
            if mount.source.take_published() {
                mount.prepared = None;
                if let Some(draws) = self.dirty_draws(mount.id) {
                    draws.custom = true;
                }
            }
        }
        self.visual.external.nodes = nodes;
    }

    pub(super) fn prepare_external_textures(
        &mut self,
        scale: f64,
        timing: Option<FrameTiming>,
        policy: FramePolicy,
    ) -> Result<(), UiError> {
        if self.visual.external.nodes.is_empty() {
            return Ok(());
        }
        let mut nodes = std::mem::take(&mut self.visual.external.nodes);
        let result = nodes.iter_mut().try_for_each(|mount| {
            let id = mount.id;
            if self.suppressed(id)? {
                return Ok(());
            }
            let bounds = self.node(id)?.layout.size;
            let size = PixelSize {
                width: (bounds.width() * scale).ceil() as u32,
                height: (bounds.height() * scale).ceil() as u32,
            };
            if timing.is_some_and(|frame| frame.kind == FrameKind::Vsync)
                && mount.prepared == Some((bounds, size))
                && policy
                    .continuous_layer()
                    .is_some_and(|layer| self.enclosing_layer(id) != Some(layer))
                && !mount.source.take_published()
            {
                return Ok(());
            }
            if size.width == 0 || size.height == 0 {
                mount.prepared = None;
                return self.set_content(id, Vec::new());
            }
            let draw = Primitive::ExternalTexture(
                Rect::new(0.0, 0.0, bounds.width(), bounds.height()),
                mount.source.prepare(size, timing)?,
            );
            if self.node(id)?.content.as_slice() != std::slice::from_ref(&draw) {
                self.set_content(id, vec![draw])?;
            }
            mount.prepared = timing.map(|_| (bounds, size));
            Ok(())
        });
        self.visual.external.nodes = nodes;
        result
    }
}
