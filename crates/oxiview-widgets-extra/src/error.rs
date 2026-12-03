//! Errors shared by extension data models and retained views.

use oxiview_core::UiError;
use oxiview_reactive::ReactiveError;

/// A rejected extension operation.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Invalid bounds, scale or time interval.
    #[error("invalid range: {0}")]
    InvalidRange(String),
    /// Inconsistent input records.
    #[error("invalid data: {0}")]
    InvalidData(String),
    /// Retained tree operation failed.
    #[error(transparent)]
    Ui(#[from] UiError),
    /// Reactive operation failed.
    #[error(transparent)]
    Reactive(#[from] ReactiveError),
}

/// Qualified name for the shared extension error.
pub type ExtraError = Error;

impl Error {
    /// Converts a construction failure for a retained component factory.
    pub fn into_ui_error(self) -> UiError {
        match self {
            Self::Ui(error) => error,
            Self::Reactive(error) => UiError::Reactive(error.to_string()),
            error => UiError::View(error.to_string()),
        }
    }
}
