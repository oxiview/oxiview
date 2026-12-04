//! Synchronizes logical layout changes with the endpoint and fallback publications with headless frames.

use oxiview_base::{PixelSize, Rect, RgbaImage, UnderlayContent};
use oxiview_platform::{Error, WindowEndpoint};
use std::sync::Arc;

/// Layout and immutable straight-sRGB fallback sampled for one UI frame.
#[derive(Clone)]
pub struct PaintedUnderlay {
    /// Border box in top-left logical window coordinates, before scene composition.
    pub rect: Rect,
    /// Physical pixels per logical point.
    pub scale: f64,
    /// Frame used by CPU presentation, or None for the shared checkerboard.
    pub fallback: Option<RgbaImage>,
    source: UnderlayContent,
    sequence: u64,
}

impl PaintedUnderlay {
    /// Samples immutable fallback pixels for a logical rectangle and its device scale.
    pub fn sample(rect: Rect, scale: f64, source: &UnderlayContent) -> Self {
        let (sequence, fallback) = source.fallback();
        let frame = Self {
            rect,
            scale,
            fallback,
            source: source.clone(),
            sequence,
        };
        if crate::WindowFrameContext::current_paint().is_none() {
            frame.publish_extent();
        }
        frame
    }

    pub(super) fn publish_extent(&self) {
        self.source.set_physical_size(PixelSize {
            width: (self.rect.size().width() * self.scale).round() as u32,
            height: (self.rect.size().height() * self.scale).round() as u32,
        });
    }
}

#[derive(Default)]
pub(super) struct WindowUnderlay {
    rect: Option<Rect>,
    mount: Option<Mount>,
}

struct Mount {
    source: UnderlayContent,
    observed: u64,
    notification: Option<Arc<dyn Fn() + Send + Sync>>,
}

impl WindowUnderlay {
    pub(super) fn fallback_changed(&self) -> bool {
        self.mount.as_ref().is_some_and(|mount| {
            mount.notification.is_some() && mount.source.fallback().0 != mount.observed
        })
    }

    pub(super) fn sync(
        &mut self,
        endpoint: &mut dyn WindowEndpoint,
        frame: Option<&PaintedUnderlay>,
    ) -> Result<(), Error> {
        let rect = frame.map(|u| u.rect);
        if self.rect != rect {
            endpoint.set_underlay_rect(rect)?;
            self.rect = rect;
        }
        let Some(frame) = frame else {
            if let Some(mount) = self.mount.take() {
                mount.source.set_physical_size(PixelSize {
                    width: 0,
                    height: 0,
                });
            }
            return Ok(());
        };
        if let Some(mount) = &mut self.mount
            && frame.source.same_source(&mount.source)
        {
            mount.observed = frame.sequence;
            if mount.notification.is_some() {
                frame.publish_extent();
            }
            return Ok(());
        }
        let notification = (!endpoint.capabilities().underlay_surface).then(|| {
            frame.publish_extent();
            let waker = endpoint.waker();
            let callback: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
                let _ = waker.wake();
            });
            frame.source.observe_fallback(frame.sequence, &callback);
            callback
        });
        self.mount = Some(Mount {
            source: frame.source.clone(),
            observed: frame.sequence,
            notification,
        });
        Ok(())
    }
}
