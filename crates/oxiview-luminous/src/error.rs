//! Recoverable error types for Luminous Precision geometry, optics, and controls.

/// Errors returned by Luminous Precision geometry, optics, and control builders.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// A rectangle or corner radius was non-finite or had non-positive extent.
    #[error("invalid luminous geometry: non-finite or non-positive extent")]
    InvalidGeometry,
    /// A color or OKLCH parameter was non-finite.
    #[error("invalid optical color parameter")]
    InvalidColor,
    /// A control received too few options or an out-of-range selection.
    #[error("luminous control requires at least {minimum} options")]
    TooFewOptions {
        /// Minimum required number of options.
        minimum: usize,
    },
    /// A command or dock item identifier was empty or duplicated.
    #[error("duplicate or empty luminous item identifier")]
    InvalidItemId,
    /// A reactive signal or UI tree operation failed.
    #[error("luminous UI operation failed: {0}")]
    Ui(String),
}

impl From<oxiview_base::Error> for Error {
    fn from(_: oxiview_base::Error) -> Self {
        Self::InvalidGeometry
    }
}

impl From<oxiview_core::UiError> for Error {
    fn from(error: oxiview_core::UiError) -> Self {
        Self::Ui(error.to_string())
    }
}

impl From<oxiview_reactive::ReactiveError> for Error {
    fn from(error: oxiview_reactive::ReactiveError) -> Self {
        Self::Ui(error.to_string())
    }
}
