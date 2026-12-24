//! Main-thread underlay host and the handoff of a scheduled UI drawable into its geometry transaction.

mod frames;
pub(super) use frames::Frames;

use super::{Native, failure, presentation_probe};
use objc2::{MainThreadOnly, rc::Retained, runtime::ProtocolObject};
use objc2_app_kit::{NSView, NSViewLayerContentsPlacement, NSViewLayerContentsRedrawPolicy};
use objc2_foundation::{MainThreadMarker, NSPoint, NSRect, NSSize};
use objc2_metal::MTLDrawable;
use objc2_quartz_core::{CAMetalDrawable, CAMetalLayer, CATransaction};
use oxiview_base::{NativeSurfaceHandle, Rect};
use oxiview_platform::Error;
use std::{
    cell::Cell,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU8, Ordering},
        mpsc,
    },
};

pub(super) struct Host {
    pub(super) view: Retained<NSView>,
    pub(super) layer: Retained<CAMetalLayer>,
    pub(super) handle: NativeSurfaceHandle,
    rect: Cell<Option<Rect>>,
    #[cfg(feature = "diagnostics")]
    pub(super) feedback: Arc<presentation_probe::Feedback>,
}

impl Host {
    pub(super) fn new(
        mtm: MainThreadMarker,
        ui: &presentation_probe::Feedback,
    ) -> Result<Self, Error> {
        let feedback = Arc::new(presentation_probe::Feedback::default());
        feedback
            .diagnostics
            .store(ui.diagnostics.load(Ordering::Relaxed), Ordering::Relaxed);
        #[cfg(feature = "diagnostics")]
        let diagnostics = Arc::clone(&feedback);
        let (layer, handle) = presentation_probe::layer(feedback)?;
        layer.setOpaque(false);
        // SAFETY: QuartzCore's constant gravity string has process lifetime, and
        // this layer is still confined to its constructing main thread.
        unsafe {
            layer.setContentsGravity(objc2_quartz_core::kCAGravityTopLeft);
        }
        layer.setPresentsWithTransaction(false);
        let view = NSView::initWithFrame(NSView::alloc(mtm), NSRect::default());
        view.setHidden(true);
        view.setLayer(Some(&layer));
        view.setWantsLayer(true);
        view.setLayerContentsPlacement(NSViewLayerContentsPlacement::TopLeft);
        view.setLayerContentsRedrawPolicy(NSViewLayerContentsRedrawPolicy::DuringViewResize);
        Ok(Self {
            view,
            layer,
            handle,
            rect: Cell::new(None),
            #[cfg(feature = "diagnostics")]
            feedback: diagnostics,
        })
    }

    pub(super) fn active(&self) -> bool {
        self.rect.get().is_some()
    }

    pub(super) fn detach(&self) {
        self.view.removeFromSuperview();
        self.view.setWantsLayer(false);
        self.view.setLayer(None);
    }
}

type Drawable = Retained<ProtocolObject<dyn CAMetalDrawable>>;
struct Transfer(Drawable);
// SAFETY: This retain transfers only a Metal drawable for scheduling/presentation.
// It never transfers its hosting NSView, and the layer's delegate is thread-independent.
unsafe impl Send for Transfer {}

struct Submission {
    drawable: Transfer,
    done: mpsc::Sender<bool>,
}

#[derive(Default)]
struct Pending {
    views: Arc<oxiview_platform::NativeChildViews>,
    committed_views: Arc<oxiview_platform::NativeChildViews>,
    committed: Option<Rect>,
    rect: Option<Rect>,
    submission: Option<Submission>,
    epoch: u64,
    closed: bool,
}

#[derive(Default)]
pub(super) struct Geometry {
    pending: Mutex<Pending>,
    changed: AtomicBool,
    resize_mode: AtomicU8,
}

#[repr(u8)]
#[derive(Clone, Copy)]
pub(super) enum ResizeMode {
    Ordinary,
    Transaction,
    FullscreenTransition,
}

impl Geometry {
    fn needs_transaction(&self) -> bool {
        match self.resize_mode.load(Ordering::Acquire) {
            mode if mode == ResizeMode::Transaction as u8 => true,
            // Underlay-only fullscreen transitions keep asynchronous presentation.
            // Attaching or moving an AppKit view still needs the matching UI drawable.
            mode if mode == ResizeMode::FullscreenTransition as u8 => {
                self.changed.load(Ordering::Acquire)
                    && self
                        .pending
                        .lock()
                        .is_ok_and(|p| p.views != p.committed_views)
            }
            _ => self.changed.load(Ordering::Acquire),
        }
    }

    fn take_geometry(
        &self,
        pending: &mut Pending,
    ) -> (Option<Rect>, Arc<oxiview_platform::NativeChildViews>) {
        pending.committed_views = pending.views.clone();
        pending.committed = pending.rect;
        self.changed.store(false, Ordering::Release);
        (pending.committed, pending.views.clone())
    }

    // A click changes AppKit focus before the window thread accepts or rejects the handoff.
    pub(super) fn observe_responder(&self, focused: Option<oxiview_base::NativeViewId>) {
        if let Ok(mut pending) = self.pending.lock() {
            Arc::make_mut(&mut pending.committed_views).focused = focused;
        }
    }

    pub(super) fn stage_views(
        &self,
        views: &oxiview_platform::NativeChildViews,
    ) -> Result<(), Error> {
        let mut pending = self
            .pending
            .lock()
            .map_err(|_| failure("native geometry poisoned"))?;
        if pending.closed {
            return Err(Error::WindowDestroyed);
        }
        if views.placements.iter().any(|p| {
            [p.frame, p.clip].iter().any(|r| {
                !r.edges().into_iter().all(f64::is_finite)
                    || !r.size().width().is_finite()
                    || !r.size().height().is_finite()
            })
        }) {
            return Err(failure("invalid native child rectangle"));
        }
        if *pending.views != *views {
            pending.views = Arc::new(views.clone());
        }
        self.update_changed(&pending);
        Ok(())
    }

    fn update_changed(&self, pending: &Pending) {
        self.changed.store(
            pending.rect != pending.committed || pending.views != pending.committed_views,
            Ordering::Release,
        );
    }

    pub(super) fn stage(&self, rect: Option<Rect>) -> Result<(), Error> {
        let mut pending = self
            .pending
            .lock()
            .map_err(|_| failure("underlay geometry poisoned"))?;
        if pending.closed {
            return Err(Error::WindowDestroyed);
        }
        if rect.is_some_and(|r| {
            !r.edges().into_iter().all(f64::is_finite)
                || !r.size().width().is_finite()
                || !r.size().height().is_finite()
        }) {
            return Err(failure("invalid underlay rectangle"));
        }
        pending.rect = rect.filter(|r| r.size().width() > 0.0 && r.size().height() > 0.0);
        self.update_changed(&pending);
        Ok(())
    }

    pub(super) fn begin_resize(&self, mode: ResizeMode) {
        if let Ok(mut pending) = self.pending.lock() {
            pending.epoch = pending.epoch.wrapping_add(1);
            pending.submission.take();
            self.resize_mode.store(mode as u8, Ordering::Release);
        }
    }

    pub(super) fn detach(&self) {
        if let Ok(mut pending) = self.pending.lock() {
            pending.epoch = pending.epoch.wrapping_add(1);
            pending.submission.take();
        }
    }

    pub(super) fn cancel(&self) {
        if let Ok(mut pending) = self.pending.lock() {
            pending.closed = true;
            pending.views = Default::default();
            pending.committed_views = Default::default();
            pending.submission.take();
        }
    }
}

impl Native {
    pub(super) fn refresh_underlay(&self) {
        let host = &self.chrome.underlay;
        let Some(rect) = host.rect.get() else {
            host.view.setHidden(true);
            return;
        };
        let [x, y, _, _] = rect.edges();
        let size = NSSize::new(rect.size().width(), rect.size().height());
        let logical = NSRect::new(NSPoint::new(x, y), size);
        let frame = self
            .view
            .convertRect_toView(logical, self.window.contentView().as_deref());
        let scale = self.window.backingScaleFactor();
        host.view.setFrame(frame);
        let layer_frame = host.layer.superlayer().map_or(frame, |parent| {
            self.layer
                .convertRect_toLayer(self.view.convertRectToLayer(logical), Some(&parent))
        });
        host.layer.setFrame(layer_frame);
        host.layer.setContentsScale(scale);
        let pixels = super::resize::physical(size, scale);
        host.layer.setDrawableSize(NSSize::new(
            f64::from(pixels.width),
            f64::from(pixels.height),
        ));
        host.view.setHidden(false);
    }

    // A suspended or fullscreen-transition frame can acknowledge without an explicit native
    // drawable lease. Publish its staged geometry inside the enclosing resize transaction.
    pub(super) fn finish_underlay_resize(&self, acknowledged: bool) {
        let geometry = &self.shared.geometry;
        if acknowledged
            && geometry.changed.load(Ordering::Acquire)
            && let Ok(mut pending) = geometry.pending.lock()
            && !pending.closed
        {
            let (rect, views) = geometry.take_geometry(&mut pending);
            drop(pending);
            self.chrome.underlay.rect.set(rect);
            self.refresh_underlay();
            self.chrome.children.apply(self, &views);
        }
        geometry.begin_resize(ResizeMode::Ordinary);
    }

    pub(super) fn service_underlay(&self) {
        let geometry = &self.shared.geometry;
        let Ok(mut pending) = geometry.pending.lock() else {
            return;
        };
        let Some(submission) = pending.submission.take() else {
            return;
        };
        let (rect, views) = geometry.take_geometry(&mut pending);
        drop(pending);
        let previous = self.layer.presentsWithTransaction();
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        self.layer.setPresentsWithTransaction(true);
        self.chrome.underlay.rect.set(rect);
        self.refresh_underlay();
        self.chrome.children.apply(self, &views);
        submission.drawable.0.present();
        CATransaction::commit();
        self.layer.setPresentsWithTransaction(previous);
        let _ = submission.done.send(true);
    }
}
