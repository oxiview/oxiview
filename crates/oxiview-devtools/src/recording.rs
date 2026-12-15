//! Versioned JSON event recording (`.oxirec.json`), live event capture, and deterministic
//! scene digests ([ADR-0076](../../../docs/adr/0076-event-recording-and-deterministic-replay.md)).

mod convert;
mod recorder;
mod schema;

pub use recorder::EventRecorder;
pub use schema::{
    RecordedClipboardResult, RecordedEditAction, RecordedEvent, RecordedEventEntry,
    RecordedFilePanelResult, RecordedKeyModifiers, RecordedLogicalKey, RecordedPointerButton,
    RecordedRange, RecordedScrollMomentum, RecordedScrollPhase, RecordedSize,
    RecordedSystemAppearance, RecordedSystemPreferences, RecordedTextCommitKind,
    RecordedTextEditingCommand, RecordedTextInputEdit, RecordedWindow,
};

use oxiview_base::RgbaImage;
use serde::{Deserialize, Serialize};
use std::fmt;

/// Current `.oxirec.json` recording schema version.
pub const FORMAT_VERSION: u32 = 1;

/// Canonical file suffix for serialized event recordings.
pub const FILE_SUFFIX: &str = ".oxirec.json";

/// Default refresh interval in microseconds (16 ms) when a recording did not observe a vsync.
pub const DEFAULT_REFRESH_INTERVAL_US: u64 = 16_000;

const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

/// Failures when serializing or deserializing an [`EventRecording`].
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum RecordingError {
    /// Recording carries an unsupported `format_version`.
    #[error("unsupported recording format version {found} (expected {expected})")]
    UnsupportedVersion {
        /// Version number present in the input JSON.
        found: u32,
        /// Version number supported by this build.
        expected: u32,
    },
    /// JSON parsing or serialization failed.
    #[error("recording JSON error: {0}")]
    Json(String),
}

/// Complete versioned event recording for deterministic headless replay.
///
/// Timestamps (`duration_us` and each entry's `timestamp_us`) are integer microseconds
/// on the backend monotonic clock domain.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EventRecording {
    /// Schema version; must equal [`FORMAT_VERSION`].
    pub format_version: u32,
    /// Virtual display refresh interval in microseconds observed during capture.
    #[serde(default = "default_refresh_interval_us")]
    pub refresh_interval_us: u64,
    /// Highest monotonic timestamp in microseconds observed during capture (including frames).
    #[serde(default)]
    pub duration_us: u64,
    /// Initial metadata for each recorded window.
    pub windows: Vec<RecordedWindow>,
    /// Chronological list of timestamped window events.
    pub events: Vec<RecordedEventEntry>,
}

impl EventRecording {
    /// Serializes this recording into pretty-printed `.oxirec.json`.
    ///
    /// # Errors
    /// Returns [`RecordingError::Json`] if serialization fails.
    pub fn to_json(&self) -> Result<String, RecordingError> {
        to_json(self)
    }

    /// Parses and version-checks an `.oxirec.json` string.
    ///
    /// # Errors
    /// Returns [`RecordingError::UnsupportedVersion`] if `format_version != FORMAT_VERSION`,
    /// or [`RecordingError::Json`] if the JSON is malformed.
    pub fn from_json(json: &str) -> Result<Self, RecordingError> {
        from_json(json)
    }

    /// Counts [`RecordedEvent::Unsupported`] entries in this recording.
    pub fn unsupported_count(&self) -> usize {
        self.events
            .iter()
            .filter(|entry| matches!(entry.event, RecordedEvent::Unsupported { .. }))
            .count()
    }
}

/// Serializes an [`EventRecording`] into pretty-printed `.oxirec.json`.
///
/// # Errors
/// Returns [`RecordingError::Json`] if serialization fails.
pub fn to_json(recording: &EventRecording) -> Result<String, RecordingError> {
    serde_json::to_string_pretty(recording).map_err(|error| RecordingError::Json(error.to_string()))
}

/// Parses an `.oxirec.json` string and verifies [`FORMAT_VERSION`] before decoding events.
///
/// Checking the version header first guarantees a typed [`RecordingError::UnsupportedVersion`]
/// even if a newer schema adds incompatible event fields.
///
/// # Errors
/// Returns [`RecordingError::UnsupportedVersion`] on version mismatch or
/// [`RecordingError::Json`] if the JSON is invalid.
pub fn from_json(json: &str) -> Result<EventRecording, RecordingError> {
    #[derive(Deserialize)]
    struct VersionHeader {
        format_version: u32,
    }

    let header: VersionHeader =
        serde_json::from_str(json).map_err(|error| RecordingError::Json(error.to_string()))?;
    if header.format_version != FORMAT_VERSION {
        return Err(RecordingError::UnsupportedVersion {
            found: header.format_version,
            expected: FORMAT_VERSION,
        });
    }
    serde_json::from_str(json).map_err(|error| RecordingError::Json(error.to_string()))
}

/// Deterministic 64-bit FNV-1a digest of a rendered scene image.
///
/// Hashes physical pixel dimensions (`width`, `height`) and straight-sRGB RGBA8 pixel bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct SceneDigest(u64);

impl SceneDigest {
    /// Computes the deterministic digest of a rendered [`RgbaImage`].
    pub fn from_rgba_image(image: &RgbaImage) -> Self {
        let mut hash = FNV_OFFSET_BASIS;
        hash = fnv1a_update(hash, &image.width().to_le_bytes());
        hash = fnv1a_update(hash, &image.height().to_le_bytes());
        hash = fnv1a_update(hash, image.pixels());
        Self(hash)
    }

    /// Returns the raw 64-bit digest value.
    #[inline]
    pub const fn as_u64(self) -> u64 {
        self.0
    }

    /// Formats the digest as a 16-character lowercase hexadecimal string.
    pub fn to_hex(self) -> String {
        format!("{:016x}", self.0)
    }
}

impl fmt::Display for SceneDigest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:016x}", self.0)
    }
}

const fn default_refresh_interval_us() -> u64 {
    DEFAULT_REFRESH_INTERVAL_US
}

fn fnv1a_update(mut hash: u64, bytes: &[u8]) -> u64 {
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash
}

#[cfg(test)]
mod tests;
