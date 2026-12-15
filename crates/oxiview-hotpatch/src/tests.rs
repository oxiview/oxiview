//! Unit tests for devserver protocol parsing, env constants, target guards, and listeners.

use crate::{
    BUILD_ID_ENV, DEVSERVER_IP_ENV, DEVSERVER_PORT_ENV, HotPatchError, ParsedDevserverMessage,
    build_ws_uri, hot_call, on_patch, parse_message,
    protocol::{build_id_from_var, devserver_ws_endpoint_from_vars, validate_patch_target},
    session::apply_verified_patch,
    simulate_patch,
};
use std::{
    fs,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

fn hot_reload_fixture(for_pid: Option<u32>, for_build_id: Option<u64>, with_table: bool) -> String {
    let jump_table = if with_table {
        r#"{
            "lib": "/tmp/patch.dylib",
            "map": {"4096": 8192},
            "aslr_reference": 4294967296,
            "new_base_address": 4294967296,
            "ifunc_count": 0
        }"#
    } else {
        "null"
    };
    let pid_json = for_pid.map_or_else(|| "null".into(), |value| value.to_string());
    let build_json = for_build_id.map_or_else(|| "null".into(), |value| value.to_string());
    format!(
        r#"{{
            "HotReload": {{
                "templates": [],
                "assets": ["/assets/icon.png"],
                "ms_elapsed": 42,
                "jump_table": {jump_table},
                "for_build_id": {build_json},
                "for_pid": {pid_json}
            }}
        }}"#
    )
}

#[test]
fn env_constants_match_dioxus_cli_config_v0_7_10() {
    assert_eq!(DEVSERVER_IP_ENV, "DIOXUS_DEVSERVER_IP");
    assert_eq!(DEVSERVER_PORT_ENV, "DIOXUS_DEVSERVER_PORT");
    assert_eq!(BUILD_ID_ENV, "DIOXUS_BUILD_ID");
}

#[test]
fn devserver_endpoint_and_uri_format_match_dx_protocol() -> Result<(), HotPatchError> {
    assert_eq!(devserver_ws_endpoint_from_vars(None, Some("8080"))?, None);
    assert_eq!(
        devserver_ws_endpoint_from_vars(Some("127.0.0.1"), None)?,
        None
    );
    let endpoint = devserver_ws_endpoint_from_vars(Some("127.0.0.1"), Some("8080"))?
        .ok_or_else(|| HotPatchError::InvalidEndpoint("missing".into()))?;
    assert_eq!(endpoint, "ws://127.0.0.1:8080/_dioxus");
    assert_eq!(
        build_ws_uri(&endpoint, 0x1000, 77, 1234),
        "ws://127.0.0.1:8080/_dioxus?aslr_reference=4096&build_id=77&pid=1234"
    );
    assert_eq!(build_id_from_var(None)?, 0);
    assert_eq!(build_id_from_var(Some("987654321"))?, 987_654_321);
    assert!(matches!(
        devserver_ws_endpoint_from_vars(Some("not-an-ip"), Some("8080")),
        Err(HotPatchError::InvalidEndpoint(_))
    ));
    assert!(matches!(
        build_id_from_var(Some("abc")),
        Err(HotPatchError::InvalidBuildId(_))
    ));
    Ok(())
}

#[test]
fn parse_message_decodes_hot_reload_with_and_without_jump_table() -> Result<(), HotPatchError> {
    let raw = hot_reload_fixture(Some(4242), Some(99), true);
    let ParsedDevserverMessage::HotReload(patch) = parse_message(&raw)? else {
        return Err(HotPatchError::MalformedMessage(
            "expected HotReload variant".into(),
        ));
    };
    assert_eq!(patch.ms_elapsed(), 42);
    assert_eq!(patch.for_pid(), Some(4242));
    assert_eq!(patch.for_build_id(), Some(99));
    assert!(patch.has_jump_table());
    assert!(patch.matches_process(4242, 99));
    assert!(!patch.matches_process(4243, 99));
    assert!(!patch.matches_process(4242, 100));

    let empty_raw = hot_reload_fixture(Some(4242), Some(99), false);
    let ParsedDevserverMessage::HotReload(empty_patch) = parse_message(&empty_raw)? else {
        return Err(HotPatchError::MalformedMessage(
            "expected HotReload variant".into(),
        ));
    };
    assert!(!empty_patch.has_jump_table());
    assert!(!validate_patch_target(&empty_patch, 1, 2)?);
    Ok(())
}

#[test]
fn parse_message_classifies_lifecycle_and_unknown_variants() -> Result<(), HotPatchError> {
    assert_eq!(
        parse_message(r#""HotPatchStart""#)?,
        ParsedDevserverMessage::HotPatchStart
    );
    assert_eq!(
        parse_message(r#""FullReloadStart""#)?,
        ParsedDevserverMessage::FullReloadStart
    );
    assert_eq!(
        parse_message(r#""FullReloadFailed""#)?,
        ParsedDevserverMessage::FullReloadFailed
    );
    assert_eq!(
        parse_message(r#""FullReloadCommand""#)?,
        ParsedDevserverMessage::FullReloadCommand
    );
    assert_eq!(
        parse_message(r#""Shutdown""#)?,
        ParsedDevserverMessage::Shutdown
    );
    assert_eq!(
        parse_message(r#""FutureDevserverEvent""#)?,
        ParsedDevserverMessage::Other
    );
    assert_eq!(
        parse_message(r#"{"FuturePayload":{"version":2}}"#)?,
        ParsedDevserverMessage::Other
    );
    Ok(())
}

#[test]
fn parse_message_rejects_malformed_json_and_envelopes() {
    assert!(matches!(
        parse_message("not json"),
        Err(HotPatchError::MalformedMessage(_))
    ));
    assert!(matches!(
        parse_message("42"),
        Err(HotPatchError::MalformedMessage(_))
    ));
    assert!(matches!(
        parse_message(r#"{"HotReload":{},"Extra":1}"#),
        Err(HotPatchError::MalformedMessage(_))
    ));
    assert!(matches!(
        parse_message(r#"{"HotReload":{"for_pid":"not-a-number"}}"#),
        Err(HotPatchError::MalformedMessage(_))
    ));
}

#[test]
fn apply_verified_patch_rejects_mismatched_pid_or_build_id() -> Result<(), HotPatchError> {
    let ParsedDevserverMessage::HotReload(wrong_pid) =
        parse_message(&hot_reload_fixture(Some(999), Some(7), true))?
    else {
        return Err(HotPatchError::MalformedMessage("expected HotReload".into()));
    };
    assert_eq!(
        apply_verified_patch(wrong_pid, 1000, 7),
        Err(HotPatchError::PidMismatch {
            expected: 1000,
            actual: Some(999),
        })
    );

    let ParsedDevserverMessage::HotReload(missing_pid) =
        parse_message(&hot_reload_fixture(None, Some(7), true))?
    else {
        return Err(HotPatchError::MalformedMessage("expected HotReload".into()));
    };
    assert_eq!(
        apply_verified_patch(missing_pid, 1000, 7),
        Err(HotPatchError::PidMismatch {
            expected: 1000,
            actual: None,
        })
    );

    let ParsedDevserverMessage::HotReload(wrong_build) =
        parse_message(&hot_reload_fixture(Some(1000), Some(8), true))?
    else {
        return Err(HotPatchError::MalformedMessage("expected HotReload".into()));
    };
    assert_eq!(
        apply_verified_patch(wrong_build, 1000, 7),
        Err(HotPatchError::BuildIdMismatch {
            expected: 7,
            actual: Some(8),
        })
    );
    Ok(())
}

#[test]
fn listener_guard_receives_simulated_patches_until_dropped() {
    let hits = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&hits);
    let guard = on_patch(move || {
        counter.fetch_add(1, Ordering::Relaxed);
    });
    simulate_patch();
    assert_eq!(hits.load(Ordering::Relaxed), 1);
    drop(guard);
    simulate_patch();
    assert_eq!(hits.load(Ordering::Relaxed), 1);
}

#[test]
fn hot_call_executes_closure_and_returns_value() {
    let value = hot_call(|| 21 * 2);
    assert_eq!(value, 42);
}

#[test]
fn crate_contains_exactly_one_unsafe_block() -> std::io::Result<()> {
    let src_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut unsafe_blocks = 0usize;
    for entry in fs::read_dir(&src_dir)? {
        let path = entry?.path();
        if path.file_name().and_then(|n| n.to_str()) == Some("tests.rs") {
            continue;
        }
        if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            let source = fs::read_to_string(&path)?;
            let compact: String = source.chars().filter(|ch| !ch.is_whitespace()).collect();
            unsafe_blocks += compact.matches("unsafe{").count();
        }
    }
    assert_eq!(unsafe_blocks, 1);
    Ok(())
}
