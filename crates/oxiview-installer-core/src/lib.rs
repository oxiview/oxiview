//! Bounded offline installation packages. Readers and writers are supplied
//! by the caller so the same format can be checked entirely in memory.

mod archive;
mod envelope;
mod manifest;
mod path;
mod proof;

pub use envelope::{
    Bundle, append_payload, check_template, development_bundle, validate_executable,
};
pub use manifest::{
    FileSpec, MAINTENANCE_PATH, MAX_FILES, MAX_MANIFEST_BYTES, MAX_PAYLOAD_BYTES,
    MAX_RETAIN_PREVIOUS, Manifest,
};
pub use path::validate_path;
pub use proof::{Trust, sha256};

/// A format, trust, or I/O failure. Underlying OS errors remain available as sources.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A required field, length or Windows path was rejected.
    #[error("invalid installer data: {0}")]
    Invalid(&'static str),
    /// A signature, checksum or trust policy failed.
    #[error("installer verification failed: {0}")]
    Verification(&'static str),
    /// A reader or writer failed.
    #[error("installer stream: {0}")]
    Io(#[from] std::io::Error),
}

#[cfg(test)]
mod tests;
