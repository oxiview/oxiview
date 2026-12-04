//! Transferable ownership and exclusive attachment of a main-thread system view.

use crate::layer::IdSequence;
use std::{
    fmt,
    hash::{Hash, Hasher},
    num::{NonZeroU64, NonZeroUsize},
    sync::{
        Arc,
        atomic::{AtomicU8, Ordering},
    },
};

/// Process-unique identity shared by clones of one handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NativeViewId(NonZeroU64);

/// Native object represented by a child-view handle.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NativeViewKind {
    /// An AppKit view owned and accessed on the main thread.
    MacosNsView,
    /// A logical child view for replay and window-free layout.
    Placeholder,
}

/// Owner retaining the native object until all handles and leases retire.
pub trait NativeViewKeepAlive: Send + Sync + 'static {}

/// An owned reference to one system view. Clones share validity and attachment.
#[derive(Clone)]
pub struct NativeViewHandle(Arc<View>);

struct View {
    id: NativeViewId,
    address: Option<NonZeroUsize>,
    _owner: Option<Arc<dyn NativeViewKeepAlive>>,
    state: AtomicU8,
}

const ATTACHED: u8 = 1;
const INVALID: u8 = 2;

impl NativeViewHandle {
    /// Wraps one retained AppKit view.
    ///
    /// # Safety
    /// The exposed address must identify an initialized NSView with provenance
    /// suitable for reconstruction. Create exactly one handle per view. Its owner
    /// must retain it through every attachment and release it on the main thread
    /// even if the last handle drops elsewhere. All view access is main-thread only.
    #[expect(
        unsafe_code,
        reason = "native view handle constructor declaration permitted by ADR-0072"
    )]
    pub unsafe fn from_macos_ns_view(
        address: NonZeroUsize,
        keepalive: Arc<dyn NativeViewKeepAlive>,
    ) -> Self {
        Self::new(Some(address), Some(keepalive))
    }

    /// Creates a fresh logical view without a native object.
    pub fn placeholder() -> Self {
        Self::new(None, None)
    }

    fn new(address: Option<NonZeroUsize>, owner: Option<Arc<dyn NativeViewKeepAlive>>) -> Self {
        static IDS: IdSequence = IdSequence::new();
        Self(Arc::new(View {
            id: NativeViewId(IDS.allocate()),
            address,
            _owner: owner,
            state: AtomicU8::new(0),
        }))
    }

    /// Returns the stable identity.
    pub fn id(&self) -> NativeViewId {
        self.0.id
    }
    /// Returns the kind of hosted content.
    pub fn kind(&self) -> NativeViewKind {
        if self.0.address.is_some() {
            NativeViewKind::MacosNsView
        } else {
            NativeViewKind::Placeholder
        }
    }
    /// Returns the exposed NSView address for main-thread adapters.
    pub fn address(&self) -> Option<NonZeroUsize> {
        self.0.address
    }

    /// Claims the sole attachment until the returned lease drops.
    pub fn try_acquire(&self) -> Option<NativeViewLease> {
        self.0
            .state
            .compare_exchange(0, ATTACHED, Ordering::AcqRel, Ordering::Acquire)
            .ok()?;
        Some(NativeViewLease {
            handle: self.clone(),
        })
    }
    /// Permanently prevents new attachments. Existing leases retain the view.
    pub fn invalidate(&self) {
        self.0.state.fetch_or(INVALID, Ordering::AcqRel);
    }
    /// Reports whether this view remains open.
    pub fn is_valid(&self) -> bool {
        self.0.state.load(Ordering::Acquire) & INVALID == 0
    }
}

impl PartialEq for NativeViewHandle {
    fn eq(&self, other: &Self) -> bool {
        self.id() == other.id()
    }
}
impl Eq for NativeViewHandle {}
impl Hash for NativeViewHandle {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.id().hash(state);
    }
}
impl fmt::Debug for NativeViewHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NativeViewHandle")
            .field("id", &self.id())
            .field("kind", &self.kind())
            .finish()
    }
}

/// Exclusive attachment held through main-thread detachment.
#[must_use]
#[derive(Debug, PartialEq, Eq)]
pub struct NativeViewLease {
    handle: NativeViewHandle,
}

impl NativeViewLease {
    /// Borrows the owning handle.
    pub fn handle(&self) -> &NativeViewHandle {
        &self.handle
    }
}
impl Drop for NativeViewLease {
    fn drop(&mut self) {
        self.handle.0.state.fetch_and(!ATTACHED, Ordering::Release);
    }
}
