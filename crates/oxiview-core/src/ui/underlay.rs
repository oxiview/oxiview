//! Mount lifetime and layout geometry for the one independently paced surface.

use super::{NodeId, UiError, UiTree, View};
use oxiview_base::{PixelSize, Rect, UnderlayContent};
use oxiview_window::PaintedUnderlay;

pub(super) struct Mount {
    pub(super) id: NodeId,
    content: UnderlayContent,
}

impl Drop for Mount {
    fn drop(&mut self) {
        self.content.set_physical_size(PixelSize {
            width: 0,
            height: 0,
        });
    }
}

impl View {
    /// Claims the window's single underlay at this node's logical layout box.
    /// The surface is independent of scene clips, transforms and motion.
    pub fn underlay(self, content: UnderlayContent) -> Self {
        self.on_setup(move |tree, id| {
            if tree.visual.underlay.is_some() {
                return Err(UiError::DuplicateUnderlay);
            }
            tree.visual.underlay = Some(Mount { id, content });
            tree.invalidate_paint_geometry();
            Ok(())
        })
    }
}

impl UiTree {
    pub(super) fn underlay_rect(&self) -> Result<Option<Rect>, UiError> {
        let Some(mount) = &self.visual.underlay else {
            return Ok(None);
        };
        if self.suppressed(mount.id)? {
            return Ok(None);
        }
        let rect = self.layout_bounds(mount.id)?;
        Ok((rect.size().width() > 0.0 && rect.size().height() > 0.0).then_some(rect))
    }

    pub(super) fn sample_underlay(
        &mut self,
        scale: f64,
    ) -> Result<Option<PaintedUnderlay>, UiError> {
        let rect = self.underlay_rect()?;
        let Some(mount) = &mut self.visual.underlay else {
            return Ok(None);
        };
        if let Some(rect) = rect {
            Ok(Some(PaintedUnderlay::sample(rect, scale, &mount.content)))
        } else {
            mount.content.set_physical_size(PixelSize {
                width: 0,
                height: 0,
            });
            Ok(None)
        }
    }
}
