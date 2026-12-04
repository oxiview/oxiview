//! Display-timed scheduling values shared by platform backends and window threads.

use crate::LayerId;

/// When a window produces display-timed frames.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum FramePolicy {
    /// One frame on the next vsync after a request, then silence.
    #[default]
    OnDemand,
    /// A whole-window frame every vsync.
    ContinuousWindow,
    /// Refresh one compositing layer every vsync while other content remains on demand.
    ContinuousLayer(LayerId),
}

impl FramePolicy {
    /// Whether the display clock should supply opportunities without explicit requests.
    pub const fn is_continuous(self) -> bool {
        !matches!(self, Self::OnDemand)
    }

    /// The selected layer when continuous rendering is restricted to one layer.
    pub const fn continuous_layer(self) -> Option<LayerId> {
        if let Self::ContinuousLayer(layer) = self {
            Some(layer)
        } else {
            None
        }
    }

    /// The capability a backend must support to apply this policy.
    pub const fn kind(self) -> FramePolicyKind {
        match self {
            Self::OnDemand => FramePolicyKind::OnDemand,
            Self::ContinuousWindow => FramePolicyKind::ContinuousWindow,
            Self::ContinuousLayer(_) => FramePolicyKind::ContinuousLayer,
        }
    }
}

/// Display scheduling modes supported by a backend.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum FramePolicyKind {
    /// Explicit frame requests.
    #[default]
    OnDemand,
    /// Continuous whole-window rendering.
    ContinuousWindow,
    /// Continuous rendering for a selected compositing layer.
    ContinuousLayer,
}
