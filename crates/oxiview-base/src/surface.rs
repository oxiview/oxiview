//! Defines transferable native surface handles and exclusive presentation leases. Adapters own
//! and access the underlying native resources.

use std::{
    fmt,
    hash::{Hash, Hasher},
    num::NonZeroUsize,
    sync::{
        Arc,
        atomic::{AtomicU8, Ordering},
    },
};

/// The native presentation object described by a [`NativeSurfaceHandle`].
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NativeSurfaceKind {
    /// A macOS Core Animation Metal layer.
    MacosMetalLayer,
    /// A Win32 window owned by its creating thread.
    Win32Hwnd {
        /// The module instance associated with this window.
        instance: NonZeroUsize,
    },
}

/// Owns the native resources associated with a surface handle.
///
/// The constructor of the handle establishes how this owner keeps the native
/// object alive and how it may release it across threads.
pub trait NativeSurfaceKeepAlive: Send + Sync + 'static {
    /// Runs a native operation on the thread that created the presentation object.
    ///
    /// Called from the renderer. Return true after the operation completes, or
    /// false after discarding it. The operation must never outlive this call.
    /// The default rejects operations for objects without a thread dispatcher.
    fn on_owner_thread(&self, _operation: Box<dyn FnOnce() + Send>) -> bool {
        false
    }

    /// Signals a possible retirement after a renderer relinquishes its lease.
    /// May run on any thread. The owner must check invalidation and lease state
    /// before retiring the object, since another renderer may have acquired it.
    fn lease_released(&self) {}
}

/// A stage of synchronized native presentation, reported to an optional observer.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NativeRenderEvent {
    /// Application paint and CPU scene encoding completed.
    SceneEncoded,
    /// Scene GPU commands were submitted.
    SceneSubmitted,
    /// The native output command was scheduled.
    Scheduled,
    /// The native output command completed on the GPU.
    Completed {
        /// Host-clock GPU start time in seconds.
        start: f64,
        /// Host-clock GPU end time in seconds.
        end: f64,
        /// Native completion status value.
        status: usize,
    },
}

/// Retained stage observer for one native frame.
///
/// Scheduling and completion can run on a native callback thread after the
/// frame lease has been consumed. The renderer keeps this handle alive across
/// that callback.
pub type NativeRenderObserver = Arc<dyn Fn(NativeRenderEvent) + Send + Sync>;

/// One synchronized native target, claimed for a single presentation attempt.
///
/// A compatible renderer downcasts [`Self::resource`] with its own platform
/// bindings. [`Self::submit`] consumes the lease and is the only presentation path.
pub trait NativeFrameLease: Send {
    /// Borrows the retained native target object for downcast by a compatible renderer.
    fn resource(&self) -> &dyn std::any::Any;

    /// Reports whether this frame still belongs to the active surface generation and deadline.
    fn can_submit(&self) -> bool;

    /// Whether submission schedules GPU work and the platform presents the drawable in a native transaction.
    fn presents_with_transaction(&self) -> bool {
        false
    }

    /// Returns stage telemetry that remains valid after [`Self::submit`] consumes the lease.
    ///
    /// The default reports nothing. Native scheduling and completion can arrive
    /// after the lease is gone, so the observer is an owned handle rather than a
    /// borrow of this lease.
    fn observer(&self) -> Option<NativeRenderObserver> {
        None
    }

    /// Consumes the lease, invoking `present` only while the lease remains valid.
    fn submit(self: Box<Self>, present: &mut dyn FnMut(&dyn std::any::Any) -> bool) -> bool;
}

/// The platform's answer to one predicted presentation timestamp.
pub enum NativeFrameClaim {
    /// The platform supplied the exact target lease for this timestamp.
    Lease(Box<dyn NativeFrameLease>),
    /// The platform opportunity expired, was canceled, or was already consumed.
    Skipped,
    /// The regular renderer surface path drives this frame, including resize retries.
    Fallback,
}

/// Supplies at most one native target lease for a predicted presentation time.
pub trait NativeFrameSource: Send + Sync + 'static {
    /// Whether ordinary opportunities carry a platform drawable. Otherwise the renderer may pre-acquire.
    fn display_timed(&self) -> bool {
        true
    }
    /// Whether the next UI presentation must accompany pending native geometry.
    fn needs_transaction(&self) -> bool {
        false
    }
    /// Claims a transaction-synchronized target after painting, preserving a prepared display lease.
    fn transaction_frame(&self, prepared: Option<Box<dyn NativeFrameLease>>) -> NativeFrameClaim {
        prepared.map_or(NativeFrameClaim::Skipped, NativeFrameClaim::Lease)
    }
    /// Claims the target lease matching `predicted_presentation_timestamp` at most once.
    fn take_frame(&self, predicted_presentation_timestamp: std::time::Duration)
    -> NativeFrameClaim;
}

/// An owned, platform-neutral reference to a native presentation object.
///
/// Clones share native ownership and presentation state. An optional frame
/// source supplies synchronized target leases to a compatible renderer.
/// Unstable until a second platform implementation validates this boundary.
///
/// ```compile_fail
/// fn require_copy<T: Copy>() {}
/// require_copy::<oxiview_base::NativeSurfaceHandle>();
/// ```
#[non_exhaustive]
#[derive(Clone)]
pub struct NativeSurfaceHandle {
    surface: Arc<NativeSurface>,
    frames: Option<Arc<dyn NativeFrameSource>>,
}

struct NativeSurface {
    kind: NativeSurfaceKind,
    address: NonZeroUsize,
    state: AtomicU8,
    keepalive: Arc<dyn NativeSurfaceKeepAlive>,
}

const IN_USE: u8 = 1;
const INVALIDATED: u8 = 2;

impl PartialEq for NativeSurfaceHandle {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.surface, &other.surface)
    }
}

impl Eq for NativeSurfaceHandle {}

impl Hash for NativeSurfaceHandle {
    fn hash<H: Hasher>(&self, state: &mut H) {
        Arc::as_ptr(&self.surface).hash(state);
    }
}

impl fmt::Debug for NativeSurfaceHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NativeSurfaceHandle")
            .field("kind", &self.kind())
            .field("address", &self.address())
            .field("frame_source", &self.frames.is_some())
            .finish_non_exhaustive()
    }
}

impl NativeSurfaceHandle {
    /// Wraps a native presentation object with its platform-owned lifetime.
    ///
    /// # Safety
    ///
    /// The platform must supply a live, initialized object of exactly `kind`.
    /// Create one handle per object and clone it for all consumers. Synchronize
    /// native mutations with rendering and keep in-flight operations valid
    /// through invalidation and detachment. The keepalive may drop on any thread.
    ///
    /// For Metal, `address` must expose the pointer provenance of a CAMetalLayer.
    /// Retain the layer and any weak delegate until the last owner drops. The
    /// layer must support off-main-thread creation of a rendering surface,
    /// presentation and teardown.
    ///
    /// For Win32, `address` and `instance` must be the paired HWND and HINSTANCE.
    /// The keepalive must run accepted operations synchronously on the HWND's
    /// creator thread. Protect both handles against destruction or reuse until
    /// invalidation and the end of any lease. Only that thread may destroy
    /// the HWND. Rendering and presentation may occur on a different thread.
    // ADR-0077 permits this declaration without permitting unsafe operations here.
    #[expect(
        unsafe_code,
        reason = "sole native surface constructor declaration outside an adapter"
    )]
    pub unsafe fn from_native(
        kind: NativeSurfaceKind,
        address: NonZeroUsize,
        keepalive: Arc<dyn NativeSurfaceKeepAlive>,
    ) -> Self {
        Self {
            surface: Arc::new(NativeSurface {
                kind,
                address,
                state: AtomicU8::new(0),
                keepalive,
            }),
            frames: None,
        }
    }

    /// Returns a handle carrying a synchronized native frame source for compatible renderers.
    #[must_use]
    pub fn with_frame_source(mut self, source: Arc<dyn NativeFrameSource>) -> Self {
        self.frames = Some(source);
        self
    }

    /// Returns the optional synchronized native frame source attached to this handle.
    pub fn frame_source(&self) -> Option<&Arc<dyn NativeFrameSource>> {
        self.frames.as_ref()
    }

    /// Returns the object kind. May be called on any thread.
    pub fn kind(&self) -> NativeSurfaceKind {
        self.surface.kind
    }

    /// Returns the exposed address. May be called on any thread.
    /// Dereferencing it remains the rendering adapter's unsafe responsibility.
    pub fn address(&self) -> NonZeroUsize {
        self.surface.address
    }

    /// Acquires exclusive use for one renderer while the native surface is open.
    /// The renderer holds this lease through destruction of its surface and textures.
    pub fn try_acquire(&self) -> Option<NativeSurfaceLease> {
        self.surface
            .state
            .compare_exchange(0, IN_USE, Ordering::AcqRel, Ordering::Acquire)
            .ok()?;
        Some(NativeSurfaceLease {
            handle: self.clone(),
        })
    }

    /// Permanently closes this handle to new renderers.
    /// Existing leases continue to keep native resources alive through cleanup.
    pub fn invalidate(&self) {
        self.surface.state.fetch_or(INVALIDATED, Ordering::AcqRel);
    }

    /// Whether a renderer holds a lease, including through native teardown.
    /// After invalidation, observing false on the owner thread establishes that
    /// no renderer can still use the native object or acquire a new lease.
    pub fn is_leased(&self) -> bool {
        self.surface.state.load(Ordering::Acquire) & IN_USE != 0
    }

    /// Reports whether the platform still accepts new presentation work.
    pub fn is_valid(&self) -> bool {
        self.surface.state.load(Ordering::Acquire) & INVALIDATED == 0
    }
}

/// Exclusive renderer access to an owned native surface handle.
#[must_use]
pub struct NativeSurfaceLease {
    handle: NativeSurfaceHandle,
}

impl NativeSurfaceLease {
    /// Runs an operation synchronously on the native owner thread from the
    /// renderer. Returns None if dispatch is unavailable or the handle closed.
    /// The lease keeps the object alive if invalidation races the operation.
    pub fn on_owner_thread<T: Send + 'static>(
        &self,
        operation: impl FnOnce() -> T + Send + 'static,
    ) -> Option<T> {
        if !self.handle.is_valid() {
            return None;
        }
        let (sender, receiver) = std::sync::mpsc::channel();
        let accepted = self
            .handle
            .surface
            .keepalive
            .on_owner_thread(Box::new(move || {
                let _ = sender.send(operation());
            }));
        if accepted {
            receiver.try_recv().ok()
        } else {
            None
        }
    }

    /// Borrows the owned handle for surface creation and recreation.
    pub fn handle(&self) -> &NativeSurfaceHandle {
        &self.handle
    }
}

impl Drop for NativeSurfaceLease {
    fn drop(&mut self) {
        self.handle
            .surface
            .state
            .fetch_and(!IN_USE, Ordering::Release);
        self.handle.surface.keepalive.lease_released();
    }
}
