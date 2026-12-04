//! Cross-thread layout extent and straight-sRGB fallback for an independently paced underlay.

use crate::{PixelSize, RgbaImage};
use std::sync::{
    Arc, Mutex, Weak,
    atomic::{AtomicU64, Ordering},
};

type Notification = dyn Fn() + Send + Sync;

/// Share between the window's layout node and its producer. Both dimensions publish atomically.
#[derive(Default, Clone)]
pub struct UnderlayContent(Arc<Content>);

#[derive(Default)]
struct Content {
    extent: AtomicU64,
    fallback: Mutex<Fallback>,
}

#[derive(Default)]
struct Fallback {
    sequence: u64,
    image: Option<RgbaImage>,
    observers: Vec<Weak<Notification>>,
}

impl UnderlayContent {
    /// Whether two handles share one producer's size and fallback publications.
    pub fn same_source(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    /// Most recent layout extent in physical pixels. Zero means suspended.
    pub fn physical_size(&self) -> PixelSize {
        let size = self.0.extent.load(Ordering::Acquire);
        PixelSize {
            width: (size >> 32) as u32,
            height: size as u32,
        }
    }

    /// Publishes the mounted node's physical extent from the window thread.
    pub fn set_physical_size(&self, size: PixelSize) {
        self.0.extent.store(
            u64::from(size.width) << 32 | u64::from(size.height),
            Ordering::Release,
        );
    }

    /// Publishes straight-sRGB pixels, or restores the deterministic placeholder.
    pub fn publish_fallback(&self, image: Option<RgbaImage>) {
        let mut frame = self
            .0
            .fallback
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        frame.sequence = frame.sequence.wrapping_add(1);
        frame.image = image;
        frame
            .observers
            .retain(|observer| observer.strong_count() > 0);
        let observers: Vec<_> = frame.observers.iter().filter_map(Weak::upgrade).collect();
        drop(frame);
        for notify in observers {
            notify();
        }
    }

    /// Subscribes for the lifetime of a headless mount. Wakes immediately if publication
    /// raced the paint that supplied the observed sequence.
    pub fn observe_fallback(&self, observed: u64, notify: &Arc<Notification>) {
        let mut frame = self
            .0
            .fallback
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        frame
            .observers
            .retain(|observer| observer.strong_count() > 0);
        frame.observers.push(Arc::downgrade(notify));
        let missed = frame.sequence != observed;
        drop(frame);
        if missed {
            notify();
        }
    }

    /// Samples the publication sequence and immutable pixels together.
    pub fn fallback(&self) -> (u64, Option<RgbaImage>) {
        let frame = self
            .0
            .fallback
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        (frame.sequence, frame.image.clone())
    }
}
