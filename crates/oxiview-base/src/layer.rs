//! Stable compositing layer identities shared across window and Scene boundaries.

use std::{
    fmt,
    num::NonZeroU64,
    sync::atomic::{AtomicU64, Ordering},
};

/// An independent process-wide sequence. Zero marks exhaustion after the final identity.
pub(crate) struct IdSequence(AtomicU64);

impl IdSequence {
    pub(crate) const fn new() -> Self {
        Self(AtomicU64::new(1))
    }

    fn try_allocate(&self) -> Option<NonZeroU64> {
        self.0
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| {
                NonZeroU64::new(n).map(|_| n.checked_add(1).unwrap_or(0))
            })
            .ok()
            .and_then(NonZeroU64::new)
    }

    pub(crate) fn allocate(&self) -> NonZeroU64 {
        self.try_allocate().unwrap_or_else(|| {
            loop {
                std::thread::park();
            }
        })
    }
}

macro_rules! identity {
    ($name:ident, $description:literal) => {
        #[doc = $description]
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(NonZeroU64);

        impl $name {
            /// Uses a caller-assigned identity.
            pub const fn new(raw: NonZeroU64) -> Self {
                Self(raw)
            }

            /// Uses a caller-assigned identity when its value is nonzero.
            pub const fn from_raw(raw: u64) -> Option<Self> {
                match NonZeroU64::new(raw) {
                    Some(raw) => Some(Self(raw)),
                    None => None,
                }
            }

            /// Allocates a process-unique identity on any thread, returning `None` if all nonzero
            /// `u64` values have been issued.
            pub fn try_allocate() -> Option<Self> {
                Self::sequence().try_allocate().map(Self)
            }

            /// Allocates a process-unique identity on any thread.
            /// If all nonzero `u64` values have been issued, further callers park permanently.
            /// This infallible API can never return a previously allocated identity.
            pub fn allocate() -> Self {
                Self(Self::sequence().allocate())
            }

            fn sequence() -> &'static IdSequence {
                static IDS: IdSequence = IdSequence::new();
                &IDS
            }

            /// Returns the underlying nonzero identity.
            pub const fn as_u64(self) -> u64 {
                self.0.get()
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                self.0.fmt(f)
            }
        }
    };
}

identity!(LayerId, "A process-wide compositing layer identity.");
identity!(
    ExternalTextureId,
    "A process-wide external texture identity."
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn final_layer_identity_is_issued_once_without_wraparound() {
        let next = IdSequence(AtomicU64::new(u64::MAX));
        assert_eq!(next.try_allocate(), NonZeroU64::new(u64::MAX));
        assert_eq!(next.try_allocate(), None);
    }

    #[test]
    fn allocated_layers_are_ordered_nonzero_and_round_trip() {
        let first = LayerId::allocate();
        let second = LayerId::allocate();
        assert!(first < second);
        assert_eq!(LayerId::from_raw(first.as_u64()), Some(first));
        assert_eq!(LayerId::from_raw(0), None);
        assert_eq!(first.to_string(), first.as_u64().to_string());
    }
}
