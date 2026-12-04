//! Joins one UI drawable with pending native geometry after the renderer schedules its Metal work.

use super::{Drawable, Submission, Transfer};
use crate::macos::Shared;
use objc2_quartz_core::CAMetalLayer;
use oxiview_base::{
    NativeFrameClaim, NativeFrameLease, NativeFrameSource, NativeRenderObserver,
    NativeSurfaceHandle,
};
use std::{
    any::Any,
    sync::{Arc, Weak, mpsc},
    time::Duration,
};

pub(in crate::macos) struct Frames {
    shared: Weak<Shared>,
    canvas: NativeSurfaceHandle,
}

impl Frames {
    pub(in crate::macos) fn new(shared: &Arc<Shared>, canvas: NativeSurfaceHandle) -> Self {
        Self {
            shared: Arc::downgrade(shared),
            canvas,
        }
    }
}

impl NativeFrameSource for Frames {
    fn display_timed(&self) -> bool {
        self.shared.upgrade().is_some_and(|s| s.metal.is_some())
    }

    fn needs_transaction(&self) -> bool {
        self.shared
            .upgrade()
            .is_some_and(|s| s.geometry.needs_transaction())
    }

    fn take_frame(&self, timestamp: Duration) -> NativeFrameClaim {
        self.shared
            .upgrade()
            .and_then(|s| s.metal.as_ref().map(|frames| frames.take_frame(timestamp)))
            .unwrap_or(NativeFrameClaim::Fallback)
    }

    fn transaction_frame(&self, prepared: Option<Box<dyn NativeFrameLease>>) -> NativeFrameClaim {
        let Some(shared) = self.shared.upgrade() else {
            return NativeFrameClaim::Skipped;
        };
        let Ok(pending) = shared.geometry.pending.lock() else {
            return NativeFrameClaim::Skipped;
        };
        if pending.closed {
            return NativeFrameClaim::Skipped;
        }
        let epoch = pending.epoch;
        drop(pending);
        let drawable = match &prepared {
            Some(lease) => lease.resource().downcast_ref::<Drawable>().cloned(),
            None if self.canvas.is_valid() => {
                let pointer =
                    std::ptr::with_exposed_provenance::<CAMetalLayer>(self.canvas.address().get());
                // SAFETY: Frames retains the UI layer's original owning handle. This method
                // runs under the UI presenter's exclusive lease. nextDrawable is thread-safe.
                unsafe { &*pointer }.nextDrawable()
            }
            None => None,
        };
        drawable.map_or(NativeFrameClaim::Skipped, |drawable| {
            NativeFrameClaim::Lease(Box::new(TransactionFrame {
                shared,
                drawable: Transfer(drawable),
                prepared,
                epoch,
            }))
        })
    }
}

struct TransactionFrame {
    shared: Arc<Shared>,
    drawable: Transfer,
    prepared: Option<Box<dyn NativeFrameLease>>,
    epoch: u64,
}

impl NativeFrameLease for TransactionFrame {
    fn resource(&self) -> &dyn Any {
        &self.drawable.0
    }
    fn observer(&self) -> Option<NativeRenderObserver> {
        self.prepared.as_ref()?.observer()
    }
    fn presents_with_transaction(&self) -> bool {
        true
    }
    fn can_submit(&self) -> bool {
        self.prepared
            .as_ref()
            .is_none_or(|lease| lease.can_submit())
            && self
                .shared
                .geometry
                .pending
                .lock()
                .is_ok_and(|p| !p.closed && p.epoch == self.epoch)
    }
    fn submit(mut self: Box<Self>, schedule: &mut dyn FnMut(&dyn Any) -> bool) -> bool {
        if !self.can_submit() {
            return false;
        }
        let scheduled = match self.prepared.take() {
            Some(lease) => lease.submit(schedule),
            None => schedule(self.resource()),
        };
        if !scheduled {
            return false;
        }
        let (done, result) = mpsc::channel();
        let Ok(mut pending) = self.shared.geometry.pending.lock() else {
            return false;
        };
        if pending.closed || pending.epoch != self.epoch {
            return false;
        }
        pending.submission = Some(Submission {
            drawable: self.drawable,
            done,
        });
        drop(pending);
        self.shared.signal();
        result.recv().unwrap_or(false)
    }
}
