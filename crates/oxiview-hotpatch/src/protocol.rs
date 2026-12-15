//! Pure devserver protocol mirror, environment parsing, and target validation.

use crate::HotPatchError;
use serde::Deserialize;
use std::net::SocketAddr;
use subsecond_types::JumpTable;

/// Environment variable set by `dx serve` with the devserver bind IP address.
pub const DEVSERVER_IP_ENV: &str = "DIOXUS_DEVSERVER_IP";

/// Environment variable set by `dx serve` with the devserver bind port.
pub const DEVSERVER_PORT_ENV: &str = "DIOXUS_DEVSERVER_PORT";

/// Environment variable set by `dx serve` with the current build identifier.
pub const BUILD_ID_ENV: &str = "DIOXUS_BUILD_ID";

/// Owned hot-reload payload decoded from a devserver JSON message.
///
/// Wraps any binary jump table privately so third-party types never appear in
/// the public API of `oxiview-hotpatch`.
#[derive(Debug, Clone, PartialEq)]
#[must_use]
pub struct HotReloadPatch {
    ms_elapsed: u64,
    for_build_id: Option<u64>,
    for_pid: Option<u32>,
    jump_table: Option<JumpTable>,
}

impl HotReloadPatch {
    /// Returns the build duration reported by the devserver in milliseconds.
    pub const fn ms_elapsed(&self) -> u64 {
        self.ms_elapsed
    }

    /// Returns the target build identifier carried by this patch, if any.
    pub const fn for_build_id(&self) -> Option<u64> {
        self.for_build_id
    }

    /// Returns the target process identifier carried by this patch, if any.
    pub const fn for_pid(&self) -> Option<u32> {
        self.for_pid
    }

    /// Returns whether this message carries a binary jump table.
    pub const fn has_jump_table(&self) -> bool {
        self.jump_table.is_some()
    }

    /// Returns whether the patch targets `expected_pid` and `expected_build_id`.
    pub const fn matches_process(&self, expected_pid: u32, expected_build_id: u64) -> bool {
        matches!(self.for_pid, Some(pid) if pid == expected_pid)
            && matches!(self.for_build_id, Some(build_id) if build_id == expected_build_id)
    }

    pub(crate) fn into_jump_table(self) -> Option<JumpTable> {
        self.jump_table
    }
}

/// Classified devserver WebSocket message from `dx serve --hotpatch`.
#[derive(Debug, Clone, PartialEq)]
pub enum ParsedDevserverMessage {
    /// A hot-reload payload that may contain a binary jump table.
    HotReload(HotReloadPatch),
    /// Devserver started compiling a hot patch.
    HotPatchStart,
    /// Devserver started a full rebuild.
    FullReloadStart,
    /// Devserver reported that a full rebuild failed.
    FullReloadFailed,
    /// Devserver requested a full reload.
    FullReloadCommand,
    /// Devserver is shutting down.
    Shutdown,
    /// Any other valid JSON devserver variant ignored by this adapter.
    Other,
}

#[derive(Debug, Deserialize)]
struct WireHotReloadMsg {
    #[serde(default)]
    ms_elapsed: u64,
    #[serde(default)]
    jump_table: Option<JumpTable>,
    #[serde(default)]
    for_build_id: Option<u64>,
    #[serde(default)]
    for_pid: Option<u32>,
}

/// Parses one JSON text frame emitted by the `dx` devserver.
///
/// # Errors
/// Returns [`HotPatchError::MalformedMessage`] when `raw` is not valid JSON or
/// does not match the externally-tagged devserver message envelope.
pub fn parse_message(raw: &str) -> Result<ParsedDevserverMessage, HotPatchError> {
    let value: serde_json::Value = serde_json::from_str(raw)
        .map_err(|error| HotPatchError::MalformedMessage(error.to_string()))?;
    match value {
        serde_json::Value::String(tag) => Ok(match tag.as_str() {
            "HotPatchStart" => ParsedDevserverMessage::HotPatchStart,
            "FullReloadStart" => ParsedDevserverMessage::FullReloadStart,
            "FullReloadFailed" => ParsedDevserverMessage::FullReloadFailed,
            "FullReloadCommand" => ParsedDevserverMessage::FullReloadCommand,
            "Shutdown" => ParsedDevserverMessage::Shutdown,
            _ => ParsedDevserverMessage::Other,
        }),
        serde_json::Value::Object(mut map) => {
            if map.len() != 1 {
                return Err(HotPatchError::MalformedMessage(
                    "expected single-key devserver message object".into(),
                ));
            }
            if let Some(payload) = map.remove("HotReload") {
                let wire: WireHotReloadMsg = serde_json::from_value(payload)
                    .map_err(|error| HotPatchError::MalformedMessage(error.to_string()))?;
                Ok(ParsedDevserverMessage::HotReload(HotReloadPatch {
                    ms_elapsed: wire.ms_elapsed,
                    for_build_id: wire.for_build_id,
                    for_pid: wire.for_pid,
                    jump_table: wire.jump_table,
                }))
            } else {
                Ok(ParsedDevserverMessage::Other)
            }
        }
        _ => Err(HotPatchError::MalformedMessage(
            "expected devserver message string or object".into(),
        )),
    }
}

/// Validates whether `patch` carries a jump table targeting this process and build.
///
/// Returns `Ok(false)` when `patch` carries no jump table and `Ok(true)` when
/// both `for_pid` and `for_build_id` match the running process.
///
/// # Errors
/// Returns [`HotPatchError::PidMismatch`] or [`HotPatchError::BuildIdMismatch`]
/// when a jump table targets another process or build.
pub(crate) fn validate_patch_target(
    patch: &HotReloadPatch,
    expected_pid: u32,
    expected_build_id: u64,
) -> Result<bool, HotPatchError> {
    if !patch.has_jump_table() {
        return Ok(false);
    }
    if patch.for_pid != Some(expected_pid) {
        return Err(HotPatchError::PidMismatch {
            expected: expected_pid,
            actual: patch.for_pid,
        });
    }
    if patch.for_build_id != Some(expected_build_id) {
        return Err(HotPatchError::BuildIdMismatch {
            expected: expected_build_id,
            actual: patch.for_build_id,
        });
    }
    Ok(true)
}

/// Formats the devserver WebSocket connection URI with ASLR, build, and process identity.
pub fn build_ws_uri(endpoint: &str, aslr_reference: usize, build_id: u64, pid: u32) -> String {
    format!("{endpoint}?aslr_reference={aslr_reference}&build_id={build_id}&pid={pid}")
}

pub(crate) fn devserver_ws_endpoint_from_vars(
    ip: Option<&str>,
    port: Option<&str>,
) -> Result<Option<String>, HotPatchError> {
    let (Some(ip), Some(port)) = (ip, port) else {
        return Ok(None);
    };
    let raw = format!("{ip}:{port}");
    let addr: SocketAddr = raw
        .parse()
        .map_err(|_| HotPatchError::InvalidEndpoint(raw))?;
    Ok(Some(format!("ws://{addr}/_dioxus")))
}

pub(crate) fn build_id_from_var(raw: Option<&str>) -> Result<u64, HotPatchError> {
    let Some(raw) = raw else {
        return Ok(0);
    };
    raw.parse::<u64>()
        .map_err(|_| HotPatchError::InvalidBuildId(raw.to_owned()))
}
