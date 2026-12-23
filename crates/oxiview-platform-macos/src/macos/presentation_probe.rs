//! Owns the Metal hosting layer and observes presentation feedback. The layer is
//! attached on the main thread, while callbacks update synchronized fields from any thread.

#[cfg(feature = "diagnostics")]
use super::MetalDisplayUpdate;
use super::{boundary, failure, seconds};
use block2::RcBlock;
#[cfg(test)]
use objc2::rc::autoreleasepool;
use objc2::runtime::ProtocolObject;
use objc2::{AnyThread, runtime::AnyObject};
use objc2::{DefinedClass, define_class, msg_send, rc::Retained};
use objc2_foundation::{NSObject, NSObjectProtocol};
use objc2_metal::MTLDrawable;
use objc2_quartz_core::{CAMetalLayer, CATransaction};
use oxiview_base::{NativeSurfaceHandle, NativeSurfaceKeepAlive, NativeSurfaceKind};
use oxiview_platform::Error;
use std::ptr::NonNull;
use std::sync::atomic::AtomicBool;
use std::{
    num::NonZeroUsize,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

// Metal may invoke handlers on arbitrary threads. Every field accessed by
// handlers is atomic or mutex-protected; no AppKit/window-thread state is used.
pub(super) struct Feedback {
    pub(super) completed: Mutex<Vec<(u64, f64, Duration)>>,
    #[cfg(feature = "diagnostics")]
    pub(super) display_updates: Mutex<Vec<MetalDisplayUpdate>>,
    pub(super) acquired: AtomicU64,
    pub(super) acquired_slot: AtomicU64,
    pub(super) slot: AtomicU64,
    pub(super) interval: AtomicU64,
    estimate: AtomicU64,
    pub(super) diagnostics: AtomicBool,
    #[cfg(feature = "presentation-diagnostics")]
    pub(super) key_exposed: AtomicBool,
    pub(super) link_owned: AtomicBool,
}
impl Default for Feedback {
    fn default() -> Self {
        Self {
            completed: Mutex::new(Vec::new()),
            #[cfg(feature = "diagnostics")]
            display_updates: Mutex::new(Vec::new()),
            acquired: AtomicU64::new(0),
            acquired_slot: AtomicU64::new(0),
            slot: AtomicU64::new(0),
            interval: AtomicU64::new(16_666_667),
            estimate: AtomicU64::new(0),
            diagnostics: AtomicBool::new(false),
            #[cfg(feature = "presentation-diagnostics")]
            key_exposed: AtomicBool::new(false),
            link_owned: AtomicBool::new(false),
        }
    }
}
impl Feedback {
    fn acquired(&self, id: u64, slot: u64) {
        self.acquired.store(id, Ordering::Release);
        self.acquired_slot.store(slot, Ordering::Release);
    }
    pub(super) fn reset(&self) {
        self.estimate.store(0, Ordering::Release);
    }
    pub(super) fn offset(&self) -> Duration {
        let interval = self.interval.load(Ordering::Acquire);
        let estimate = self.estimate.load(Ordering::Acquire);
        Duration::from_nanos(if estimate == 0 {
            interval
        } else {
            estimate.min(interval * 4)
        })
    }
    fn presented(&self, id: u64, time: f64, slot: Duration, legacy: bool) {
        // Feedback calibrates the display clock. Surface acquisition supplies backpressure.
        if legacy && time.is_finite() && time > 0.0 {
            let offset = seconds(time).saturating_sub(slot);
            let bound = self.interval.load(Ordering::Acquire).saturating_mul(4);
            let sample = (offset.as_nanos() as u64).clamp(1, bound.max(1));
            // Concurrent callbacks must not overwrite each other's EWMA updates.
            let _ = self
                .estimate
                .try_update(Ordering::AcqRel, Ordering::Acquire, |old| {
                    Some(if old == 0 {
                        sample
                    } else {
                        (old * 7 + sample) / 8
                    })
                });
        }
        if self.diagnostics.load(Ordering::Relaxed)
            && let Ok(mut done) = self.completed.lock()
        {
            // Diagnostics must drain records; bound forgotten consumers.
            if done.len() >= 4096 {
                done.remove(0);
            }
            // Zero explicitly reports not displayed and never changes the estimate.
            done.push((id, time, slot));
        }
    }
}

define_class!(
    // SAFETY: NSObject subclass with no state; window can be queried on any
    // thread and always returns nil.
    #[unsafe(super = NSObject)]
    struct HostingDelegate;
    // SAFETY: NSObjectProtocol adds no invariants.
    unsafe impl NSObjectProtocol for HostingDelegate {}
    impl HostingDelegate {
        #[unsafe(method(window))]
        fn window(&self) -> *mut AnyObject { std::ptr::null_mut() }
    }
);
define_class!(
    // SAFETY: CAMetalLayer supports subclassing and off-main nextDrawable.
    // All added state is synchronized.
    #[unsafe(super = CAMetalLayer)]
    #[ivars = Arc<Feedback>]
    struct ProbeLayer;
    impl ProbeLayer {
        #[unsafe(method_id(nextDrawable))]
        fn next_drawable(&self) -> Option<Retained<ProtocolObject<dyn MTLDrawable>>> {
            boundary(|| {
                // SAFETY: Exact superclass object-returning method signature;
                // CAMetalDrawable conforms to MTLDrawable.
                let drawable: Option<Retained<ProtocolObject<dyn MTLDrawable>>> = unsafe { msg_send![super(self), nextDrawable] };
                if let Some(drawable) = &drawable
                    && !self.ivars().link_owned.load(Ordering::Acquire) {
                    let slot = self.ivars().slot.load(Ordering::Acquire);
                    track(self.ivars(), drawable, Duration::from_nanos(slot), true);
                }
                drawable
            })
        }
    }
);
pub(super) fn track(
    feedback: &Arc<Feedback>,
    drawable: &ProtocolObject<dyn MTLDrawable>,
    slot: Duration,
    legacy: bool,
) {
    feedback.acquired(drawable.drawableID() as u64, slot.as_nanos() as u64);
    let feedback = Arc::clone(feedback);
    // Capture only shared feedback and the acquisition slot, never
    // the drawable: tracking cannot hold the drawable pool hostage.
    let handler = RcBlock::new(move |drawable: NonNull<ProtocolObject<dyn MTLDrawable>>| {
        boundary(|| {
            // SAFETY: Metal supplies a live drawable for the callback.
            let drawable = unsafe { drawable.as_ref() };
            feedback.presented(
                drawable.drawableID() as u64,
                drawable.presentedTime(),
                slot,
                legacy,
            );
        });
    });
    // SAFETY: Valid heap block with the required ABI. Metal copies
    // it for later invocation; its captures are thread-safe and
    // boundary prevents unwinding across the Objective-C boundary.
    unsafe {
        drawable.addPresentedHandler(RcBlock::as_ptr(&handler));
    }
}

struct LayerOwner {
    layer: Retained<CAMetalLayer>,
    _delegate: Retained<HostingDelegate>,
}

// SAFETY: These retains only keep the objects alive. Native holds a
// separate reference to this owner until it invalidates its display links
// and detaches the layer on the main thread. Any later final release is
// for a standalone CAMetalLayer (also owned and released by wgpu-hal's
// Send Metal surface) and a stateless NSObject with no AppKit references.
unsafe impl Send for LayerOwner {}
// SAFETY: Sharing the owner exposes neither retained object. ProbeLayer's
// only Rust ivar is synchronized Feedback and HostingDelegate has no ivars.
unsafe impl Sync for LayerOwner {}
impl NativeSurfaceKeepAlive for LayerOwner {}

pub(super) fn layer(
    feedback: Arc<Feedback>,
) -> Result<(Retained<CAMetalLayer>, NativeSurfaceHandle), Error> {
    // Initialization modifies Core Animation state, including before AppKit
    // starts pumping its run loop.
    CATransaction::begin();
    CATransaction::setDisableActions(true);
    let layer = ProbeLayer::alloc().set_ivars(feedback);
    // SAFETY: Standard superclass initializer for fresh CAMetalLayer allocation.
    let layer: Retained<ProbeLayer> = unsafe { msg_send![super(layer), init] };
    // SAFETY: NSObject initializer on a fresh stateless allocation.
    let delegate: Retained<HostingDelegate> = unsafe { msg_send![HostingDelegate::alloc(), init] };
    // SAFETY: This is an initialized layer and CALayer holds its delegate
    // weakly. LayerOwner retains the delegate until native use ends. Its nil
    // window stops wgpu-hal's hosting_window walk before it reaches AppKit,
    // including during fullscreen reparenting (gfx-rs/wgpu#8309).
    unsafe {
        let _: () = msg_send![&*layer, setDelegate: &*delegate];
    }
    CATransaction::commit();
    let layer = Retained::into_super(layer);
    let owner = Arc::new(LayerOwner {
        layer: layer.clone(),
        _delegate: delegate,
    });
    let address = NonZeroUsize::new(Retained::as_ptr(&owner.layer).expose_provenance())
        .ok_or_else(|| failure("null Metal layer"))?;
    // SAFETY: The owner retains the initialized CAMetalLayer and its
    // delegate. Native keeps the owner through main-thread detachment;
    // consumers serialize wgpu use with a lease. The layer can be used
    // off-main-thread and the delegate short-circuits AppKit lookups.
    let handle = unsafe {
        NativeSurfaceHandle::from_native(NativeSurfaceKind::MacosMetalLayer, address, owner)
    };
    Ok((layer, handle))
}

#[cfg(test)]
#[path = "presentation_probe_tests.rs"]
mod tests;
