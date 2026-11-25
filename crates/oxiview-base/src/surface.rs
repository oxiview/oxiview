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
}

/// Owns the native resources associated with a surface handle.
///
/// The constructor of the handle establishes how this owner keeps the native
/// object alive and how it may release it across threads.
pub trait NativeSurfaceKeepAlive: Send + Sync + 'static {}

/// An owned, platform-neutral reference to a native presentation object.
///
/// Clones share native ownership and presentation state. Unstable until a
/// second platform implementation validates this boundary.
///
/// ```compile_fail
/// fn require_copy<T: Copy>() {}
/// require_copy::<oxiview_base::NativeSurfaceHandle>();
/// ```
#[non_exhaustive]
#[derive(Clone)]
pub struct NativeSurfaceHandle(Arc<NativeSurface>);

struct NativeSurface {
    kind: NativeSurfaceKind,
    address: NonZeroUsize,
    state: AtomicU8,
    _keepalive: Arc<dyn NativeSurfaceKeepAlive>,
}

const IN_USE: u8 = 1;
const INVALIDATED: u8 = 2;

impl PartialEq for NativeSurfaceHandle {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for NativeSurfaceHandle {}

impl Hash for NativeSurfaceHandle {
    fn hash<H: Hasher>(&self, state: &mut H) {
        Arc::as_ptr(&self.0).hash(state);
    }
}

impl fmt::Debug for NativeSurfaceHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NativeSurfaceHandle")
            .field("kind", &self.kind())
            .field("address", &self.address())
            .finish_non_exhaustive()
    }
}

impl NativeSurfaceHandle {
    /// Wraps a macOS `CAMetalLayer` and its owner.
    ///
    /// # Safety
    ///
    /// `address` must be the exposed address of a live, initialized `CAMetalLayer`
    /// with pointer provenance suitable for reconstruction. Create one handle
    /// per layer and clone it for all consumers of that layer.
    ///
    /// `keepalive` must keep the layer and all objects required for safe native
    /// surface operations (including any weak delegate) alive until its last
    /// owner drops. The layer must support creation, presentation, and teardown
    /// off the main thread. Synchronize native mutations with rendering and
    /// preserve validity for in-flight operations through invalidation and
    /// detachment. The owner must release its resources safely on any thread
    /// where the last reference can drop.
    // ADR-0048 permits this declaration without permitting unsafe operations here.
    #[allow(unsafe_code)]
    pub unsafe fn from_macos_metal_layer(
        address: NonZeroUsize,
        keepalive: Arc<dyn NativeSurfaceKeepAlive>,
    ) -> Self {
        Self(Arc::new(NativeSurface {
            kind: NativeSurfaceKind::MacosMetalLayer,
            address,
            state: AtomicU8::new(0),
            _keepalive: keepalive,
        }))
    }

    /// Returns the object kind. May be called on any thread.
    pub fn kind(&self) -> NativeSurfaceKind {
        self.0.kind
    }

    /// Returns the exposed address. May be called on any thread.
    /// Dereferencing it remains the rendering adapter's unsafe responsibility.
    pub fn address(&self) -> NonZeroUsize {
        self.0.address
    }

    /// Acquires exclusive use for one renderer while the native surface is open.
    /// The renderer holds this lease through destruction of its surface and textures.
    pub fn try_acquire(&self) -> Option<NativeSurfaceLease> {
        self.0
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
        self.0.state.fetch_or(INVALIDATED, Ordering::AcqRel);
    }

    /// Reports whether the platform still accepts new presentation work.
    pub fn is_valid(&self) -> bool {
        self.0.state.load(Ordering::Acquire) & INVALIDATED == 0
    }
}

/// Exclusive renderer access to an owned native surface handle.
pub struct NativeSurfaceLease {
    handle: NativeSurfaceHandle,
}

impl NativeSurfaceLease {
    /// Borrows the owned handle for surface creation and recreation.
    pub fn handle(&self) -> &NativeSurfaceHandle {
        &self.handle
    }
}

impl Drop for NativeSurfaceLease {
    fn drop(&mut self) {
        self.handle.0.state.fetch_and(!IN_USE, Ordering::Release);
    }
}
