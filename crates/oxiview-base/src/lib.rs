//! Owned values and deterministic services for the shared-foundation context (role foundation).
//!
//! System adapters exist only in unit-test builds. No Cargo feature enables them.

mod color;
mod geometry;
mod glyph;
mod image;
mod layer;
mod path;
mod services;
mod surface;
mod view_handle;
pub use view_handle::{
    NativeViewHandle, NativeViewId, NativeViewKeepAlive, NativeViewKind, NativeViewLease,
};
mod underlay;
pub use underlay::UnderlayContent;
mod svg_path;
#[cfg(test)]
mod system;
#[cfg(test)]
mod tests;

pub use color::Color;
pub use geometry::{Affine, CornerRadii, Point, Rect, Size};
pub use glyph::{Glyph, GlyphFont, GlyphKind};
pub use image::{PixelSize, RgbaImage, TextureEncoding};
pub use layer::{ExternalTextureId, LayerId};
pub use path::{BezierPath, PathCommand};
pub use services::{Clock, ManualClock, ManualRng, ManualScheduler, Rng, Scheduler};
pub use surface::{
    NativeFrameClaim, NativeFrameLease, NativeFrameSource, NativeRenderEvent, NativeRenderObserver,
    NativeSurfaceHandle, NativeSurfaceKeepAlive, NativeSurfaceKind, NativeSurfaceLease,
};

/// Sampling policy for backdrop filters. Exact preserves the bounded reference kernel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BlurQuality {
    /// Separable Gaussian with up to 64 neighboring device pixels per side.
    #[default]
    Exact,
    /// Use a reduced-resolution Gaussian for broad filters.
    Adaptive,
    /// Favor throughput with a downsample and upsample pyramid.
    DualKawase,
}

/// System pointer cursor requested for a window's content.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PointerCursor {
    /// Use the platform's default cursor.
    #[default]
    Default,
    /// Indicate that the target does not allow the action.
    NotAllowed,
    /// Indicate a text insertion or selection target.
    Text,
    /// Indicate a target with a primary click Action.
    Hand,
    /// Indicate a divider that can be dragged left or right to resize columns.
    ColResize,
    /// Indicate a divider that can be dragged up or down to resize rows.
    RowResize,
    /// Indicate precise pointing with a crosshair.
    Crosshair,
    /// Show an open hand over a target that can be grabbed.
    Grab,
    /// Show a closed hand while dragging a grabbed target.
    Grabbing,
}

/// Recoverable foundation failures, independent of implementation libraries.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// Image dimensions and RGBA byte length disagree or overflow.
    #[error("invalid image dimensions or RGBA byte length")]
    InvalidImage,
    /// Path data has invalid syntax, command ordering, or non-finite geometry.
    #[error("invalid Bézier path")]
    InvalidPath,
    /// An affine matrix has no finite inverse.
    #[error("affine transform has no finite inverse")]
    NonInvertibleTransform,
    /// The caller must supply more replay values.
    #[error("manual random value stream is exhausted")]
    RandomValuesExhausted,
}

/// Restores the previous thread-local tracing subscriber when dropped.
///
/// Drop nested guards in reverse installation order. This guard does not install
/// a process-global subscriber or propagate a subscriber to other threads.
#[must_use = "keep the guard alive while tracing is needed"]
pub struct TracingGuard {
    _guard: tracing::subscriber::DefaultGuard,
}

/// Installs the supplied subscriber for this thread until the guard is dropped.
///
/// Repeated calls nest without panicking, even when a global subscriber exists.
pub fn init_tracing(subscriber: impl tracing::Subscriber + Send + Sync + 'static) -> TracingGuard {
    TracingGuard {
        _guard: tracing::subscriber::set_default(subscriber),
    }
}
