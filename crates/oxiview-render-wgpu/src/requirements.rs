//! Device generations, capability negotiation and application-facing GPU errors.

use crate::PixelSize;
use std::{fmt, num::NonZeroU64};

/// Process-wide device identity. The first device has generation one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DeviceGeneration(NonZeroU64);

impl DeviceGeneration {
    pub(crate) fn next(previous: Option<Self>) -> Result<Self, GpuError> {
        match previous {
            None => Ok(Self(NonZeroU64::MIN)),
            Some(previous) => previous
                .0
                .checked_add(1)
                .map(Self)
                .ok_or_else(|| GpuError::DeviceRequest("device generation exhausted".into())),
        }
    }

    /// Returns the monotonically increasing generation number.
    pub fn as_u64(self) -> u64 {
        self.0.get()
    }
}

impl fmt::Display for DeviceGeneration {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// Capabilities required on the shared device. Defaults match wgpu's device defaults.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[must_use]
pub struct GpuRequirements {
    /// Features the application will use.
    pub required_features: wgpu::Features,
    /// Required resource sizes, counts and offset alignments in wgpu units.
    pub required_limits: wgpu::Limits,
}

impl GpuRequirements {
    /// Starts with the renderer's default device capabilities.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the required features for this declaration.
    pub fn with_features(mut self, features: wgpu::Features) -> Self {
        self.required_features = features;
        self
    }

    /// Sets the required limits for this declaration.
    pub fn with_limits(mut self, limits: wgpu::Limits) -> Self {
        self.required_limits = limits;
        self
    }

    /// Combines both feature sets and takes the stricter bound for each limit.
    pub fn merge(&self, other: &Self) -> Self {
        Self {
            required_features: self.required_features | other.required_features,
            required_limits: self
                .required_limits
                .clone()
                .or_better_values_from(&other.required_limits),
        }
    }

    pub(crate) fn validate(&self, adapter: &wgpu::Adapter) -> Result<(), GpuError> {
        // Experimental features require an unsafe opt-in on the device descriptor.
        let available = adapter.features() - wgpu::Features::all_experimental_mask();
        let missing_features = self.required_features - available;
        let mut limit_violations = Vec::new();
        self.required_limits.check_limits_with_fail_fn(
            &adapter.limits(),
            false,
            |name, requested, allowed| {
                limit_violations.push((name, requested, allowed));
            },
        );
        if missing_features.is_empty() && limit_violations.is_empty() {
            Ok(())
        } else {
            Err(GpuError::UnsupportedRequirements {
                missing_features,
                limit_violations,
            })
        }
    }
}

/// Failures negotiating a device or using a generation-stamped texture.
#[derive(Clone, Debug, thiserror::Error)]
pub enum GpuError {
    /// Another presenter holds the window's exclusive underlay lease.
    #[error("underlay surface is already leased")]
    SurfaceInUse,
    /// The native window invalidated its underlay.
    #[error("underlay window is closed")]
    WindowClosed,
    /// Native surface configuration or acquisition failed.
    #[error("underlay surface operation failed: {0}")]
    Surface(String),
    /// No compatible native adapter was available.
    #[error("no GPU adapter available: {0}")]
    NoAdapter(String),
    /// The requested capabilities exceed those available to the renderer.
    #[error(
        "unsupported GPU requirements: missing features {missing_features:?}, limit violations {limit_violations:?}"
    )]
    UnsupportedRequirements {
        /// Requested features unavailable for this device request.
        missing_features: wgpu::Features,
        /// Limit name, requested value and supported value in wgpu units.
        limit_violations: Vec<(&'static str, u64, u64)>,
    },
    /// The adapter supports the declaration, but the active device lacks it.
    #[error("the active GPU device was created without the requested capabilities")]
    DeviceAlreadyInitialized,
    /// Device or renderer initialization failed.
    #[error("GPU device request failed: {0}")]
    DeviceRequest(String),
    /// The held device has been lost.
    #[error("GPU device lost")]
    DeviceLost,
    /// The stamped texture belongs to an earlier device.
    #[error(
        "texture generation {texture_generation} differs from active generation {current_generation}"
    )]
    StaleGeneration {
        /// Device that created the texture.
        texture_generation: DeviceGeneration,
        /// Currently active device.
        current_generation: DeviceGeneration,
    },
    /// A texture dimension or layer count was zero. Size is in physical pixels.
    #[error("invalid GPU texture size: {0:?}")]
    InvalidTextureSize(PixelSize),
    /// wgpu rejected a texture or view descriptor.
    #[error("GPU texture operation failed: {0}")]
    Texture(String),
}
