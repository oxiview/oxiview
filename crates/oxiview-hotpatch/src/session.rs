//! Background WebSocket session, listener registry, and guarded patch application.

use crate::{
    HotPatchError,
    protocol::{
        BUILD_ID_ENV, DEVSERVER_IP_ENV, DEVSERVER_PORT_ENV, HotReloadPatch, ParsedDevserverMessage,
        build_id_from_var, build_ws_uri, devserver_ws_endpoint_from_vars, parse_message,
        validate_patch_target,
    },
};
use std::{
    env,
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread::{self, JoinHandle},
};

type PatchListener = Arc<dyn Fn() + Send + Sync>;

struct ListenerRegistry {
    next_id: AtomicU64,
    entries: Mutex<Vec<(u64, PatchListener)>>,
}

impl ListenerRegistry {
    const fn new() -> Self {
        Self {
            next_id: AtomicU64::new(1),
            entries: Mutex::new(Vec::new()),
        }
    }

    fn register(&self, listener: PatchListener) -> u64 {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let mut entries = self
            .entries
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        entries.push((id, listener));
        id
    }

    fn unregister(&self, id: u64) {
        let mut entries = self
            .entries
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        entries.retain(|(entry_id, _)| *entry_id != id);
    }

    fn notify_all(&self) {
        let listeners: Vec<PatchListener> = {
            let entries = self
                .entries
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            entries
                .iter()
                .map(|(_, listener)| Arc::clone(listener))
                .collect()
        };
        for listener in listeners {
            listener();
        }
    }
}

fn registry() -> &'static ListenerRegistry {
    static REGISTRY: OnceLock<ListenerRegistry> = OnceLock::new();
    REGISTRY.get_or_init(ListenerRegistry::new)
}

/// Active listener subscription returned by [`on_patch`].
///
/// Dropping this guard unregisters the listener.
#[must_use = "dropping the guard unregisters the patch listener immediately"]
pub struct PatchListenerGuard {
    id: u64,
}

impl Drop for PatchListenerGuard {
    fn drop(&mut self) {
        registry().unregister(self.id);
    }
}

/// Registers a callback invoked after every applied hot patch.
///
/// Listeners run on the background WebSocket thread (or the caller's thread for
/// simulated patches) and should only wake window threads without blocking.
pub fn on_patch(listener: impl Fn() + Send + Sync + 'static) -> PatchListenerGuard {
    let id = registry().register(Arc::new(listener));
    PatchListenerGuard { id }
}

/// Invokes `f` through the active subsecond jump table when debug assertions are enabled.
pub fn hot_call<R>(f: impl FnMut() -> R) -> R {
    subsecond::call(f)
}

/// Triggers all registered patch listeners without loading a binary jump table.
///
/// Intended for deterministic headless tests and developer-tool exercises.
#[doc(hidden)]
pub fn simulate_patch() {
    registry().notify_all();
}

/// Running devserver WebSocket session created by [`connect_from_env`].
pub struct HotPatchSession {
    endpoint: String,
    build_id: u64,
    shutdown: Arc<AtomicBool>,
    _worker: Option<JoinHandle<()>>,
}

impl HotPatchSession {
    /// Returns the WebSocket endpoint URL resolved from the environment.
    pub fn endpoint(&self) -> &str {
        &self.endpoint
    }

    /// Returns the build identifier resolved from the environment.
    pub const fn build_id(&self) -> u64 {
        self.build_id
    }
}

impl Drop for HotPatchSession {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Release);
    }
}

/// Connects to the local `dx` devserver when its environment variables are present.
///
/// Returns `Ok(None)` when the process was not launched by `dx serve` (either
/// `DIOXUS_DEVSERVER_IP` or `DIOXUS_DEVSERVER_PORT` is unset).
///
/// # Errors
/// Returns [`HotPatchError::InvalidEndpoint`] or [`HotPatchError::InvalidBuildId`]
/// when the environment variables are present but malformed, or
/// [`HotPatchError::ThreadSpawnFailed`] if the background thread cannot be created.
pub fn connect_from_env() -> Result<Option<HotPatchSession>, HotPatchError> {
    let ip = env::var(DEVSERVER_IP_ENV).ok();
    let port = env::var(DEVSERVER_PORT_ENV).ok();
    let Some(endpoint) = devserver_ws_endpoint_from_vars(ip.as_deref(), port.as_deref())? else {
        return Ok(None);
    };
    let build_id_raw = env::var(BUILD_ID_ENV).ok();
    let build_id = build_id_from_var(build_id_raw.as_deref())?;
    let pid = std::process::id();
    let uri = build_ws_uri(&endpoint, subsecond::aslr_reference(), build_id, pid);
    let shutdown = Arc::new(AtomicBool::new(false));
    let worker_shutdown = Arc::clone(&shutdown);
    let worker = thread::Builder::new()
        .name("oxiview-hotpatch".into())
        .spawn(move || run_session_loop(&uri, pid, build_id, &worker_shutdown))
        .map_err(|error| HotPatchError::ThreadSpawnFailed(error.to_string()))?;
    Ok(Some(HotPatchSession {
        endpoint,
        build_id,
        shutdown,
        _worker: Some(worker),
    }))
}

fn run_session_loop(uri: &str, pid: u32, build_id: u64, shutdown: &AtomicBool) {
    let (mut socket, _) = match tungstenite::connect(uri) {
        Ok(connection) => connection,
        Err(error) => {
            tracing::warn!(%error, "hot-patch devserver connection failed");
            return;
        }
    };
    while !shutdown.load(Ordering::Acquire) {
        let message = match socket.read() {
            Ok(message) => message,
            Err(error) => {
                if !shutdown.load(Ordering::Acquire) {
                    tracing::debug!(%error, "hot-patch devserver connection closed");
                }
                break;
            }
        };
        if let tungstenite::Message::Text(text) = message {
            handle_text_frame(text.as_str(), pid, build_id);
        }
    }
}

fn handle_text_frame(text: &str, pid: u32, build_id: u64) {
    match parse_message(text) {
        Ok(ParsedDevserverMessage::HotReload(patch)) => {
            match apply_verified_patch(patch, pid, build_id) {
                Ok(true) => registry().notify_all(),
                Ok(false) => {}
                Err(error) => {
                    tracing::warn!(%error, "hot-patch jump table skipped");
                }
            }
        }
        Ok(ParsedDevserverMessage::Shutdown) => {
            tracing::debug!("hot-patch devserver signaled shutdown");
        }
        Ok(_) => {}
        Err(error) => {
            tracing::warn!(%error, "ignored malformed hot-patch devserver message");
        }
    }
}

pub(crate) fn apply_verified_patch(
    patch: HotReloadPatch,
    expected_pid: u32,
    expected_build_id: u64,
) -> Result<bool, HotPatchError> {
    if !validate_patch_target(&patch, expected_pid, expected_build_id)? {
        return Ok(false);
    }
    let Some(jump_table) = patch.into_jump_table() else {
        return Ok(false);
    };
    // SAFETY: `jump_table` was decoded from the local `dx` devserver bound to
    // this executable's ASLR reference, and both `for_pid` and `for_build_id`
    // matched `expected_pid` and `expected_build_id` in `validate_patch_target`
    // immediately above. This runs on the background WebSocket thread, never in
    // a signal handler.
    unsafe { subsecond::apply_patch(jump_table) }
        .map_err(|error| HotPatchError::ApplyFailed(error.to_string()))?;
    Ok(true)
}
