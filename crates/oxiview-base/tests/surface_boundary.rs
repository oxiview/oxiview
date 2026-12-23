//! Guard the two non-adapter unsafe declarations and the transferable handle.

use oxiview_base::{
    NativeFrameClaim, NativeFrameLease, NativeFrameSource, NativeRenderEvent, NativeRenderObserver,
    NativeSurfaceHandle, NativeSurfaceKeepAlive, NativeSurfaceKind, NativeSurfaceLease,
};
use std::{
    any::Any,
    collections::hash_map::DefaultHasher,
    fs,
    hash::{Hash, Hasher},
    num::NonZeroUsize,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

fn check_source(
    path: &Path,
    declarations: &mut usize,
    allowances: &mut usize,
) -> std::io::Result<()> {
    for entry in fs::read_dir(path)? {
        let path = entry?.path();
        if path.is_dir() {
            check_source(&path, declarations, allowances)?;
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            let source = fs::read_to_string(&path)?;
            // Tokenize punctuation as well as whitespace so line breaks cannot
            // conceal a block or implementation. Conservative about comments.
            let tokens: Vec<_> = source
                .split(|ch: char| !ch.is_alphanumeric() && ch != '_')
                .filter(|token| !token.is_empty())
                .collect();
            for pair in tokens.windows(2) {
                if pair == ["unsafe", "impl"] {
                    return Err(std::io::Error::other(format!(
                        "unsafe impl in {}",
                        path.display()
                    )));
                }
                if pair == ["unsafe", "fn"] {
                    *declarations += 1;
                }
            }
            let compact: String = source.chars().filter(|ch| !ch.is_whitespace()).collect();
            if compact.contains("unsafe{") {
                return Err(std::io::Error::other(format!(
                    "unsafe block in {}",
                    path.display()
                )));
            }
            *allowances += compact.matches("#[expect(unsafe_code,").count();
            if [
                "#[allow(unsafe_code",
                "#![allow(unsafe_code",
                "#![expect(unsafe_code",
            ]
            .iter()
            .any(|attribute| compact.contains(attribute))
            {
                return Err(std::io::Error::other("crate/module unsafe allowance"));
            }
        }
    }
    Ok(())
}

#[test]
fn base_has_only_the_two_native_constructor_declarations() -> std::io::Result<()> {
    let mut declarations = 0;
    let mut allowances = 0;
    check_source(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut declarations,
        &mut allowances,
    )?;
    assert_eq!(declarations, 2);
    assert_eq!(allowances, 2);
    Ok(())
}

#[test]
fn handle_is_transferable_without_native_access() {
    fn transferable<T: Send + Sync>() {}
    fn cloneable<T: Clone>() {}
    struct Owner;
    impl NativeSurfaceKeepAlive for Owner {}
    transferable::<NativeSurfaceHandle>();
    transferable::<NativeSurfaceLease>();
    cloneable::<NativeSurfaceHandle>();
    fn send_sync<T: Send + Sync>() {}
    fn send_only<T: Send>() {}
    fn copyable<T: Copy>() {}
    send_sync::<std::sync::Arc<dyn NativeFrameSource>>();
    send_only::<Box<dyn NativeFrameLease>>();
    send_sync::<NativeRenderObserver>();
    copyable::<NativeRenderEvent>();
    let _: std::sync::Arc<dyn NativeSurfaceKeepAlive> = std::sync::Arc::new(Owner);
}

#[expect(
    unsafe_code,
    reason = "exercises the native surface constructor with opaque addresses"
)]
fn surface_handle(value: usize) -> Result<NativeSurfaceHandle, String> {
    struct Owner;
    impl NativeSurfaceKeepAlive for Owner {}

    let address = NonZeroUsize::new(value).ok_or_else(|| "address is zero".to_owned())?;
    // SAFETY: The opaque address is only stored and compared, never dereferenced.
    Ok(unsafe {
        NativeSurfaceHandle::from_native(
            NativeSurfaceKind::MacosMetalLayer,
            address,
            Arc::new(Owner),
        )
    })
}

fn fingerprint(handle: &impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    handle.hash(&mut hasher);
    hasher.finish()
}

#[test]
fn surface_handle_shares_sources_and_excludes_concurrent_leases() -> Result<(), String> {
    let first = surface_handle(1)?;
    let second = surface_handle(2)?;
    assert!(first.frame_source().is_none());
    assert_ne!(first, second);

    let events = Arc::new(std::sync::Mutex::new(Vec::new()));
    let recording: Arc<dyn NativeFrameSource> = Arc::new(RecordingSource {
        events: Arc::clone(&events),
    });
    let once_flags = Arc::new(AtomicBool::new(false));
    let once: Arc<dyn NativeFrameSource> = Arc::new(OnceSource {
        taken: Arc::clone(&once_flags),
    });
    let sourced = first.clone().with_frame_source(Arc::clone(&recording));
    assert!(first.frame_source().is_none());
    assert!(Arc::ptr_eq(
        sourced.frame_source().ok_or("missing frame source")?,
        &recording
    ));
    assert_eq!(sourced, first);
    assert_eq!(sourced.kind(), first.kind());
    assert_eq!(sourced.address(), first.address());
    assert_eq!(fingerprint(&sourced), fingerprint(&first));
    assert_ne!(fingerprint(&sourced), fingerprint(&second));
    let cloned = sourced.clone();
    assert!(Arc::ptr_eq(
        cloned.frame_source().ok_or("cloned frame source")?,
        &recording
    ));
    let replaced = sourced.with_frame_source(Arc::clone(&once));
    assert!(Arc::ptr_eq(
        replaced.frame_source().ok_or("replaced frame source")?,
        &once
    ));
    assert_eq!(replaced, first);

    let acquired = first.try_acquire().ok_or("missing surface lease")?;
    assert!(first.try_acquire().is_none());
    drop(acquired);
    assert!(first.try_acquire().is_some());

    let invalidated = first.clone().with_frame_source(recording);
    invalidated.invalidate();
    assert!(!first.is_valid());
    assert!(!invalidated.is_valid());
    Ok(())
}

#[test]
fn recording_source_submits_open_frames_and_rejects_closed_frames() -> Result<(), String> {
    let events = Arc::new(std::sync::Mutex::new(Vec::new()));
    let recording = RecordingSource {
        events: Arc::clone(&events),
    };
    assert!(matches!(
        recording.take_frame(Duration::ZERO),
        NativeFrameClaim::Fallback
    ));
    let NativeFrameClaim::Lease(open) = recording.take_frame(Duration::from_millis(1)) else {
        return Err("open timestamp did not yield a lease".to_owned());
    };
    assert!(open.can_submit());
    assert!(open.resource().downcast_ref::<u64>() == Some(&11));
    let observer = open.observer().ok_or("missing observer")?;
    let mut presents = 0;
    let accepted = open.submit(&mut |resource| {
        presents += 1;
        resource.downcast_ref::<u64>() == Some(&11)
    });
    assert!(accepted);
    assert_eq!(presents, 1);
    observer(NativeRenderEvent::Scheduled);
    observer(NativeRenderEvent::Completed {
        start: 3.0,
        end: 4.5,
        status: 2,
    });
    assert_eq!(
        events.lock().map_err(|_| "event log poisoned")?.as_slice(),
        [
            NativeRenderEvent::Scheduled,
            NativeRenderEvent::Completed {
                start: 3.0,
                end: 4.5,
                status: 2,
            },
        ]
    );

    let NativeFrameClaim::Lease(closed) = recording.take_frame(Duration::from_millis(2)) else {
        return Err("closed timestamp did not yield a lease".to_owned());
    };
    assert!(!closed.can_submit());
    let mut rejected = 0;
    assert!(!closed.submit(&mut |_| {
        rejected += 1;
        true
    }));
    assert_eq!(rejected, 0);
    assert!(matches!(
        recording.take_frame(Duration::from_millis(3)),
        NativeFrameClaim::Skipped
    ));

    Ok(())
}

#[test]
fn once_source_claims_only_the_first_live_frame() -> Result<(), String> {
    let once_flags = Arc::new(AtomicBool::new(false));
    let once = OnceSource {
        taken: Arc::clone(&once_flags),
    };
    assert!(matches!(
        once.take_frame(Duration::ZERO),
        NativeFrameClaim::Fallback
    ));
    assert!(!once_flags.load(Ordering::Acquire));
    let NativeFrameClaim::Lease(silent) = once.take_frame(Duration::from_millis(5)) else {
        return Err("first live timestamp did not yield a lease".to_owned());
    };
    assert!(once_flags.load(Ordering::Acquire));
    assert!(NativeFrameLease::observer(silent.as_ref()).is_none());
    assert!(silent.submit(&mut |_| true));
    assert!(matches!(
        once.take_frame(Duration::from_millis(5)),
        NativeFrameClaim::Skipped
    ));

    Ok(())
}

struct RecordingSource {
    events: Arc<std::sync::Mutex<Vec<NativeRenderEvent>>>,
}

impl NativeFrameSource for RecordingSource {
    fn take_frame(&self, timestamp: Duration) -> NativeFrameClaim {
        match timestamp.as_millis() {
            0 => NativeFrameClaim::Fallback,
            1 => NativeFrameClaim::Lease(Box::new(RecordingLease {
                token: 11,
                open: true,
                events: Arc::clone(&self.events),
            })),
            2 => NativeFrameClaim::Lease(Box::new(RecordingLease {
                token: 12,
                open: false,
                events: Arc::clone(&self.events),
            })),
            _ => NativeFrameClaim::Skipped,
        }
    }
}

struct RecordingLease {
    token: u64,
    open: bool,
    events: Arc<std::sync::Mutex<Vec<NativeRenderEvent>>>,
}

impl NativeFrameLease for RecordingLease {
    fn resource(&self) -> &dyn Any {
        &self.token
    }

    fn can_submit(&self) -> bool {
        self.open
    }

    fn observer(&self) -> Option<NativeRenderObserver> {
        let events = Arc::clone(&self.events);
        Some(Arc::new(move |event| {
            if let Ok(mut events) = events.lock() {
                events.push(event);
            }
        }))
    }

    fn submit(self: Box<Self>, present: &mut dyn FnMut(&dyn Any) -> bool) -> bool {
        if !self.open {
            return false;
        }
        present(&self.token)
    }
}

struct OnceSource {
    taken: Arc<AtomicBool>,
}

impl NativeFrameSource for OnceSource {
    fn take_frame(&self, timestamp: Duration) -> NativeFrameClaim {
        if timestamp.is_zero() {
            return NativeFrameClaim::Fallback;
        }
        if self.taken.swap(true, Ordering::AcqRel) {
            NativeFrameClaim::Skipped
        } else {
            NativeFrameClaim::Lease(Box::new(SilentLease { token: 5 }))
        }
    }
}

struct SilentLease {
    token: u64,
}

impl NativeFrameLease for SilentLease {
    fn resource(&self) -> &dyn Any {
        &self.token
    }

    fn can_submit(&self) -> bool {
        true
    }

    fn submit(self: Box<Self>, present: &mut dyn FnMut(&dyn Any) -> bool) -> bool {
        present(&self.token)
    }
}

#[test]
fn native_views_share_identity_and_exclude_concurrent_attachments() -> Result<(), String> {
    use oxiview_base::{NativeViewHandle, NativeViewKind, NativeViewLease};
    fn transferable<T: Send + Sync>() {}
    transferable::<NativeViewHandle>();
    transferable::<NativeViewLease>();
    let handle = NativeViewHandle::placeholder();
    let next = NativeViewHandle::placeholder();
    let copy = handle.clone();
    assert!(handle.id() < next.id());
    assert_ne!(handle, next);
    assert_eq!(handle, copy);
    assert_eq!(fingerprint(&handle), fingerprint(&copy));
    assert_eq!(handle.kind(), NativeViewKind::Placeholder);
    assert_eq!(handle.address(), None);
    let lease = copy.try_acquire().ok_or("missing lease")?;
    assert!(handle.try_acquire().is_none());
    drop(lease);
    let lease = handle.try_acquire().ok_or("lease remained occupied")?;
    copy.invalidate();
    assert!(!lease.handle().is_valid());
    drop(lease);
    assert!(handle.try_acquire().is_none());
    Ok(())
}

#[test]
#[expect(
    unsafe_code,
    reason = "tests lease retirement using opaque Win32 handle identities"
)]
fn win32_surface_invalidation_drains_active_lease_before_retirement() -> Result<(), String> {
    struct Owner(Arc<AtomicBool>);
    impl NativeSurfaceKeepAlive for Owner {
        fn on_owner_thread(&self, operation: Box<dyn FnOnce() + Send>) -> bool {
            operation();
            true
        }

        fn lease_released(&self) {
            self.0.store(true, Ordering::Release);
        }
    }
    let released = Arc::new(AtomicBool::new(false));
    let owner = Arc::new(Owner(released.clone()));
    let address = NonZeroUsize::MIN;
    let kind = NativeSurfaceKind::Win32Hwnd {
        instance: NonZeroUsize::new(2).ok_or("invalid test instance")?,
    };
    // SAFETY: These opaque test identities never enter a native API. Owner
    // operations run synchronously on this test thread while the lease is live.
    let handle = unsafe { NativeSurfaceHandle::from_native(kind, address, owner) };
    let stale = handle.clone();
    assert_eq!(handle.kind(), kind);
    assert_eq!(handle.address(), address);
    let lease = handle.try_acquire().ok_or("claim failed")?;
    assert_eq!(lease.on_owner_thread(|| 42), Some(42));
    handle.invalidate();
    assert_eq!(lease.on_owner_thread(|| 42), None);
    assert!(handle.is_leased());
    assert!(!released.load(Ordering::Acquire));
    assert!(stale.try_acquire().is_none());
    std::thread::spawn(move || drop(lease))
        .join()
        .map_err(|_| "release failed")?;
    assert!(released.load(Ordering::Acquire));
    assert!(!handle.is_leased());
    assert!(stale.try_acquire().is_none());
    Ok(())
}
