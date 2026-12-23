//! Application window factories and requests spanning event loop and window threads.

mod runner;

use self::runner::{Backend, Runner, SharedContext, run, store_local_factory};
use crate::{
    AppRunOptions, Error, HeadlessOutput,
    host::{self, WindowHost},
};
use oxiview_core::{UiTree, View};
use oxiview_platform::{
    Capabilities, EventLoopContext, EventLoopDispatcher, WindowAttributes, WindowId, WindowWaker,
};
use oxiview_platform_headless::HeadlessPlatform;
use oxiview_window::{Application, Error as WindowError};
use std::{
    sync::{
        Arc, Condvar, Mutex, OnceLock, Weak,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

/// An application runner failure.
pub type AppError = Error;

type FactoryResult = Result<Box<dyn Application>, oxiview_window::Error>;
type Factory = Box<dyn FnOnce(AppContext) -> FactoryResult + Send>;
#[cfg(feature = "hot-patch")]
type HotHostedSetup<H, B> =
    Arc<dyn Fn(AppContext, &mut UiTree) -> Result<(H, B), WindowError> + Send + Sync + 'static>;

/// Configuration and a factory for a window. Only the factory crosses threads.
#[must_use]
pub struct AppWindow {
    config: WindowAttributes,
    factory: Factory,
    shared: bool,
    display_sync: bool,
    frame_policy: oxiview_platform::FramePolicy,
}

impl AppWindow {
    /// Runs the factory and application on a dedicated window thread.
    pub fn new<A: Application + 'static>(
        config: WindowAttributes,
        factory: impl FnOnce(AppContext) -> A + Send + 'static,
    ) -> Self {
        Self::try_new(config, move |context| Ok(factory(context)))
    }

    /// Runs this window on the same thread as the run's other shared windows.
    /// Factories can access the same thread-local state, including `Rc` values.
    /// Use [`AppContext::open_shared_window`] to capture local state directly.
    pub fn shared<A: Application + 'static>(
        config: WindowAttributes,
        factory: impl FnOnce(AppContext) -> A + Send + 'static,
    ) -> Self {
        Self::try_shared(config, move |context| Ok(factory(context)))
    }

    /// Creates a dedicated window with a fallible factory.
    pub fn try_new<A: Application + 'static>(
        config: WindowAttributes,
        factory: impl FnOnce(AppContext) -> Result<A, oxiview_window::Error> + Send + 'static,
    ) -> Self {
        Self {
            config,
            factory: Box::new(move |context| Ok(Box::new(factory(context)?))),
            shared: false,
            display_sync: false,
            frame_policy: Default::default(),
        }
    }

    /// Creates a shared-thread window with a fallible factory.
    pub fn try_shared<A: Application + 'static>(
        config: WindowAttributes,
        factory: impl FnOnce(AppContext) -> Result<A, oxiview_window::Error> + Send + 'static,
    ) -> Self {
        Self {
            shared: true,
            ..Self::try_new(config, factory)
        }
    }

    /// Selects the initial display policy before the window factory runs.
    pub fn with_frame_policy(mut self, policy: oxiview_platform::FramePolicy) -> Self {
        self.frame_policy = policy;
        self
    }

    /// Synchronizes ordinary windowed presentation to display scanout when supported by the presenter.
    pub fn with_display_sync(mut self) -> Self {
        self.display_sync = true;
        self
    }
    /// Mounts a declarative view on a dedicated window thread.
    pub fn view(
        config: WindowAttributes,
        build: impl FnOnce(AppContext, &mut UiTree) -> View + Send + 'static,
    ) -> Self {
        Self::try_view(config, move |context, tree| Ok(build(context, tree)))
    }
    /// Mounts a fallible declarative view on a dedicated window thread.
    pub fn try_view(
        config: WindowAttributes,
        build: impl FnOnce(AppContext, &mut UiTree) -> Result<View, WindowError> + Send + 'static,
    ) -> Self {
        let logical_size = config.logical_size;
        Self::try_new(config, move |context| {
            host::mount_view_with_context(logical_size, context, build)
        })
    }
    /// Mounts a declarative view on the shared window thread.
    pub fn shared_view(
        config: WindowAttributes,
        build: impl FnOnce(AppContext, &mut UiTree) -> View + Send + 'static,
    ) -> Self {
        Self::try_shared_view(config, move |context, tree| Ok(build(context, tree)))
    }
    /// Mounts a fallible declarative view on the shared window thread.
    pub fn try_shared_view(
        config: WindowAttributes,
        build: impl FnOnce(AppContext, &mut UiTree) -> Result<View, WindowError> + Send + 'static,
    ) -> Self {
        let logical_size = config.logical_size;
        Self::try_shared(config, move |context| {
            host::mount_view_with_context(logical_size, context, build)
        })
    }
    /// Builds a [`WindowHost`] on a dedicated window thread.
    pub fn hosted<H: WindowHost + 'static>(
        config: WindowAttributes,
        build: impl FnOnce(AppContext, &mut UiTree) -> H + Send + 'static,
    ) -> Self {
        Self::try_hosted(config, move |context, tree| Ok(build(context, tree)))
    }
    /// Builds a fallible [`WindowHost`] on a dedicated window thread.
    pub fn try_hosted<H: WindowHost + 'static>(
        config: WindowAttributes,
        build: impl FnOnce(AppContext, &mut UiTree) -> Result<H, WindowError> + Send + 'static,
    ) -> Self {
        let logical_size = config.logical_size;
        Self::try_new(config, move |context| {
            host::mount_host_with_context(logical_size, context, build)
        })
    }
    /// Builds a [`WindowHost`] on the shared window thread.
    pub fn shared_hosted<H: WindowHost + 'static>(
        config: WindowAttributes,
        build: impl FnOnce(AppContext, &mut UiTree) -> H + Send + 'static,
    ) -> Self {
        Self::try_shared_hosted(config, move |context, tree| Ok(build(context, tree)))
    }
    /// Builds a fallible [`WindowHost`] on the shared window thread.
    pub fn try_shared_hosted<H: WindowHost + 'static>(
        config: WindowAttributes,
        build: impl FnOnce(AppContext, &mut UiTree) -> Result<H, WindowError> + Send + 'static,
    ) -> Self {
        let logical_size = config.logical_size;
        Self::try_shared(config, move |context| {
            host::mount_host_with_context(logical_size, context, build)
        })
    }

    /// Mounts a hot-patchable declarative view on a dedicated window thread.
    ///
    /// `setup` runs once per window instance in the window's root reactive
    /// scope so host/app-owned signals survive hot patches, and returns a view
    /// builder re-run inside a fresh child scope through `hot_call` on every
    /// patch. If the builder returns an error or panics during a patch, the
    /// window is closed and reopened from `setup`, resetting state and emitting
    /// a `hot_patch.window_rebuilt` tracing event.
    #[cfg(feature = "hot-patch")]
    pub fn hot_view<B>(
        config: WindowAttributes,
        setup: impl Fn(AppContext, &mut UiTree) -> Result<B, WindowError> + Send + Sync + 'static,
    ) -> Self
    where
        B: FnMut(&mut UiTree) -> Result<View, WindowError> + 'static,
    {
        let setup = Arc::new(setup);
        Self::hot_hosted(config, move |context, tree| {
            let mut build = setup(context, tree)?;
            Ok(((), move |_: &mut (), tree: &mut UiTree| build(tree)))
        })
    }

    /// Mounts a hot-patchable hosted window on a dedicated window thread.
    ///
    /// `setup` runs once per window instance in the window's root reactive
    /// scope and returns `(host, build_view)`. On each hot patch, `build_view`
    /// runs inside a fresh child scope through `hot_call` while `host` and
    /// root-scoped signals remain intact. If `build_view` returns an error or
    /// panics, the window is closed and reopened from `setup` with a
    /// `hot_patch.window_rebuilt` tracing event.
    #[cfg(feature = "hot-patch")]
    pub fn hot_hosted<H, B>(
        config: WindowAttributes,
        setup: impl Fn(AppContext, &mut UiTree) -> Result<(H, B), WindowError> + Send + Sync + 'static,
    ) -> Self
    where
        H: WindowHost + 'static,
        B: FnMut(&mut H, &mut UiTree) -> Result<View, WindowError> + 'static,
    {
        let setup = Arc::new(setup);
        Self::hot_hosted_arc(config, setup)
    }

    #[cfg(feature = "hot-patch")]
    fn hot_hosted_arc<H, B>(config: WindowAttributes, setup: HotHostedSetup<H, B>) -> Self
    where
        H: WindowHost + 'static,
        B: FnMut(&mut H, &mut UiTree) -> Result<View, WindowError> + 'static,
    {
        let logical_size = config.logical_size;
        let rebuild_config = config.clone();
        let rebuild_setup = Arc::clone(&setup);
        let rebuild_window: Arc<dyn Fn() -> Self + Send + Sync> = Arc::new(move || {
            Self::hot_hosted_arc(rebuild_config.clone(), Arc::clone(&rebuild_setup))
        });
        Self::try_new(config, move |context| {
            crate::hot_patch::mount_hot_hosted(
                logical_size,
                context,
                Some(rebuild_window),
                move |context, tree| setup(context, tree),
            )
        })
    }
}

/// Window identity, observation, and access to the running application loop.
#[derive(Clone)]
pub struct AppContext {
    underlay: oxiview_base::UnderlayContent,
    underlay_handle: Option<oxiview_base::NativeSurfaceHandle>,
    id: WindowId,
    capabilities: Capabilities,
    waker: WindowWaker,
    output: Option<HeadlessOutput>,
    dispatcher: EventLoopDispatcher,
    runner: Weak<Runner>,
    cancelled_open: Arc<AtomicBool>,
    shared: Option<SharedContext>,
    #[cfg(feature = "devtools")]
    devtools: Option<crate::DevtoolsOptions>,
}

/// An accepted open request. May be inspected from any thread.
#[derive(Clone, Debug)]
pub struct WindowOpen(Arc<OpenOutcome>);

#[derive(Debug, Default)]
struct OpenOutcome {
    result: OnceLock<Result<WindowId, WindowOpenError>>,
    wait_lock: Mutex<()>,
    resolved: Condvar,
}

impl WindowOpen {
    /// Returns the initialization outcome without waiting, or `None` while pending.
    /// Success identifies an initialized window and does not guarantee a first frame.
    pub fn try_result(&self) -> Option<Result<WindowId, WindowOpenError>> {
        self.0.result.get().cloned()
    }

    /// Waits at most `timeout` for initialization and returns `None` if still pending.
    /// Use from an observing thread. The requesting loop must be able to process the open.
    pub fn wait_timeout(&self, timeout: Duration) -> Option<Result<WindowId, WindowOpenError>> {
        let wait = self
            .0
            .wait_lock
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        drop(
            self.0
                .resolved
                .wait_timeout_while(wait, timeout, |_| self.0.result.get().is_none()),
        );
        self.try_result()
    }

    fn resolve(&self, result: Result<WindowId, WindowOpenError>) -> bool {
        // Publish while holding the wait lock so waiters cannot miss the notification.
        let wait = self
            .0
            .wait_lock
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let resolved = self.0.result.set(result).is_ok();
        drop(wait);
        if resolved {
            self.0.resolved.notify_all();
        }
        resolved
    }
}

/// Why an accepted window request did not initialize.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum WindowOpenError {
    /// The request was discarded or the window was destroyed during initialization.
    #[error("window open cancelled before initialization")]
    Cancelled,
    /// Diagnostic from platform creation or window-thread initialization.
    /// The runner retains the original error type for teardown.
    #[error("{0}")]
    Failed(String),
}

struct OpenRequest {
    outcome: WindowOpen,
    cancelled: Arc<AtomicBool>,
}

impl Drop for OpenRequest {
    fn drop(&mut self) {
        if self.outcome.resolve(Err(WindowOpenError::Cancelled)) {
            self.cancelled.store(true, Ordering::Relaxed);
        }
    }
}

impl AppContext {
    /// Content to mount with View::underlay. Producers may publish fallback pixels from any thread.
    pub fn underlay_content(&self) -> oxiview_base::UnderlayContent {
        self.underlay.clone()
    }

    /// Window-owned independent native surface, when available.
    pub fn underlay_surface_handle(&self) -> Option<oxiview_base::NativeSurfaceHandle> {
        self.underlay_handle.clone()
    }

    /// Acquires the shared GPU device on any application thread.
    ///
    /// # Errors
    /// Returns the adapter, requirement, or device initialization failure.
    #[cfg(feature = "gpu")]
    pub fn gpu_context(&self) -> Result<crate::gpu::GpuContext, crate::gpu::GpuError> {
        crate::gpu::GpuContext::acquire()
    }

    /// Returns the identity of the window receiving this context.
    pub fn window_id(&self) -> WindowId {
        self.id
    }

    /// Returns the capabilities reported by the window endpoint at initialization.
    pub fn capabilities(&self) -> &Capabilities {
        &self.capabilities
    }

    /// Returns a wake handle for this window.
    pub fn waker(&self) -> WindowWaker {
        self.waker.clone()
    }

    /// Returns the output observation handle for a headless window.
    pub fn headless_output(&self) -> Option<HeadlessOutput> {
        self.output.clone()
    }

    #[cfg(feature = "devtools")]
    pub(crate) fn devtools(&self) -> Option<&crate::DevtoolsOptions> {
        self.devtools.as_ref()
    }

    #[cfg(feature = "hot-patch")]
    pub(crate) fn rebuild_window(
        &self,
        window: AppWindow,
        old_waker: WindowWaker,
        pending_close: Arc<AtomicBool>,
    ) {
        let runner = self.runner.clone();
        let close_flag = Arc::clone(&pending_close);
        let wake_on_done = old_waker.clone();
        let operation = move |context: &mut dyn EventLoopContext| {
            if let Some(owner) = runner.upgrade() {
                owner.workers().reap_finished();
                if let Err(error) = owner.open(context, window, None) {
                    owner.workers().record(error);
                }
            }
            close_flag.store(true, Ordering::Release);
            let _ = wake_on_done.wake();
        };
        if self.dispatcher.try_dispatch(operation).is_err() {
            pending_close.store(true, Ordering::Release);
            let _ = old_waker.wake();
        }
    }

    /// Queues creation of another independent window on the main event loop.
    /// Success means the operation was accepted. The runner reports failures
    /// and cancellations at teardown. Existing windows continue running.
    pub fn open_window(&self, window: AppWindow) -> Result<(), AppError> {
        self.open_window_tracked(window).map(drop)
    }

    /// Queues a window and returns a receipt for its initialization outcome.
    /// The runner also reports failures at teardown.
    pub fn open_window_tracked(&self, window: AppWindow) -> Result<WindowOpen, AppError> {
        let outcome = WindowOpen(Arc::default());
        let request = Arc::new(OpenRequest {
            outcome: outcome.clone(),
            cancelled: self.cancelled_open.clone(),
        });
        let runner = self.runner.clone();
        let operation = move |context: &mut dyn EventLoopContext| {
            if let Some(owner) = runner.upgrade() {
                owner.workers().reap_finished();
                if let Err(error) = owner.open(context, window, Some(request.clone())) {
                    request
                        .outcome
                        .resolve(Err(WindowOpenError::Failed(error.to_string())));
                    owner.workers().record(error);
                }
            }
        };
        if let Err((error, rejected)) = self.dispatcher.try_dispatch(operation) {
            // The queue returned the operation. Its drop must leave the run's
            // cancellation report alone because the request was never accepted.
            outcome.resolve(Err(WindowOpenError::Failed(error.to_string())));
            drop(rejected);
            return Err(error.into());
        }
        Ok(outcome)
    }

    /// Queues a peer from the shared window thread, allowing the factory to
    /// capture local state such as `Rc`. The factory runs in the peer's scope.
    /// Calling from a different thread or a dedicated window returns an error.
    pub fn open_shared_window<A: Application + 'static>(
        &self,
        config: WindowAttributes,
        factory: impl FnOnce(AppContext) -> A + 'static,
    ) -> Result<WindowOpen, AppError> {
        self.try_open_shared_window(config, move |context| Ok(factory(context)))
    }

    /// Queues a peer from the shared window thread with a fallible local factory.
    pub fn try_open_shared_window<A: Application + 'static>(
        &self,
        config: WindowAttributes,
        factory: impl FnOnce(AppContext) -> Result<A, oxiview_window::Error> + 'static,
    ) -> Result<WindowOpen, AppError> {
        let shared = self
            .shared
            .as_ref()
            .filter(|shared| shared.thread == thread::current().id())
            .ok_or_else(|| {
                Error::Operation("shared peer must be opened on its shared window thread".into())
            })?;
        let ticket = store_local_factory(
            shared,
            Box::new(move |context| Ok(Box::new(factory(context)?))),
        )?;
        self.open_window_tracked(AppWindow {
            config,
            factory: Box::new(move |context| ticket.take()?(context)),
            shared: true,
            display_sync: false,
            frame_policy: Default::default(),
        })
    }

    /// Queues a declarative peer on this shared window thread.
    pub fn open_shared_view(
        &self,
        config: WindowAttributes,
        build: impl FnOnce(AppContext, &mut UiTree) -> View + 'static,
    ) -> Result<WindowOpen, AppError> {
        self.try_open_shared_view(config, move |context, tree| Ok(build(context, tree)))
    }
    /// Queues a fallible declarative peer on this shared window thread.
    pub fn try_open_shared_view(
        &self,
        config: WindowAttributes,
        build: impl FnOnce(AppContext, &mut UiTree) -> Result<View, WindowError> + 'static,
    ) -> Result<WindowOpen, AppError> {
        let logical_size = config.logical_size;
        self.try_open_shared_window(config, move |context| {
            host::mount_view_with_context(logical_size, context, build)
        })
    }
    /// Queues a hosted peer on this shared window thread.
    pub fn open_shared_hosted<H: WindowHost + 'static>(
        &self,
        config: WindowAttributes,
        build: impl FnOnce(AppContext, &mut UiTree) -> H + 'static,
    ) -> Result<WindowOpen, AppError> {
        self.try_open_shared_hosted(config, move |context, tree| Ok(build(context, tree)))
    }
    /// Queues a fallible hosted peer on this shared window thread.
    pub fn try_open_shared_hosted<H: WindowHost + 'static>(
        &self,
        config: WindowAttributes,
        build: impl FnOnce(AppContext, &mut UiTree) -> Result<H, WindowError> + 'static,
    ) -> Result<WindowOpen, AppError> {
        let logical_size = config.logical_size;
        self.try_open_shared_window(config, move |context| {
            host::mount_host_with_context(logical_size, context, build)
        })
    }
}

/// Runs native windows on the process main thread. Selects AppKit on macOS and Win32 on Windows.
/// Closing the last window ends the run.
pub fn run_multi_window(windows: Vec<AppWindow>) -> Result<(), AppError> {
    run_multi_window_with_options(AppRunOptions::default(), windows)
}

/// Runs native windows with options inherited by every window opened during the run.
/// See [`run_multi_window`] for the platform and threading contract.
pub fn run_multi_window_with_options(
    options: AppRunOptions,
    windows: Vec<AppWindow>,
) -> Result<(), AppError> {
    #[cfg(target_os = "macos")]
    {
        run_macos_multi_window_with_options(
            oxiview_platform_macos::MacOsPlatform::default(),
            options,
            windows,
        )
    }

    #[cfg(windows)]
    {
        run_windows_multi_window_with_options(
            oxiview_platform_windows::WindowsPlatform,
            options,
            windows,
        )
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = options;
        drop(windows);
        // Keep the platform-neutral backend live where no native runner exists.
        let _native = Backend::Native;
        Err(oxiview_platform::Error::OperationFailed(
            "native multi-window runner is unavailable on this platform".into(),
        )
        .into())
    }
}

/// Runs native windows with an explicitly configured macOS platform.
#[cfg(target_os = "macos")]
pub fn run_macos_multi_window(
    platform: oxiview_platform_macos::MacOsPlatform,
    windows: Vec<AppWindow>,
) -> Result<(), AppError> {
    run_macos_multi_window_with_options(platform, AppRunOptions::default(), windows)
}

/// Runs native macOS windows with options inherited by every window opened during the run.
#[cfg(target_os = "macos")]
pub fn run_macos_multi_window_with_options(
    platform: oxiview_platform_macos::MacOsPlatform,
    options: AppRunOptions,
    windows: Vec<AppWindow>,
) -> Result<(), AppError> {
    let backend = Backend::Native;
    run(platform, backend, options, windows, |_, _| Ok(()))
}

/// Runs Win32 windows on the process main thread with the default options.
///
/// # Errors
/// Reports platform, renderer or window thread failure.
#[cfg(windows)]
pub fn run_windows_multi_window(
    platform: oxiview_platform_windows::WindowsPlatform,
    windows: Vec<AppWindow>,
) -> Result<(), AppError> {
    run_windows_multi_window_with_options(platform, AppRunOptions::default(), windows)
}

/// Runs Win32 windows on the process main thread. Ordinary windows may
/// fall back to CPU presentation before the first GPU submission.
///
/// # Errors
/// Reports unmet GPU requirements, platform, renderer or window thread failure.
#[cfg(windows)]
pub fn run_windows_multi_window_with_options(
    platform: oxiview_platform_windows::WindowsPlatform,
    options: AppRunOptions,
    windows: Vec<AppWindow>,
) -> Result<(), AppError> {
    run(platform, Backend::Native, options, windows, |_, _| Ok(()))
}

/// Runs multiple CPU-rendered windows on a deterministic headless event loop.
/// `ready` runs on the main thread before initial resizes, with identities and
/// observation handles in the same order as the supplied window specifications.
pub fn run_headless_multi_window(
    platform: HeadlessPlatform,
    windows: Vec<AppWindow>,
    ready: impl FnOnce(
        &mut dyn EventLoopContext,
        &[(WindowId, HeadlessOutput)],
    ) -> Result<(), oxiview_platform::Error>,
) -> Result<(), AppError> {
    run_headless_multi_window_with_options(platform, AppRunOptions::default(), windows, ready)
}

/// Runs headless windows with options inherited by every window opened during the run.
/// See [`run_headless_multi_window`] for the readiness contract.
pub fn run_headless_multi_window_with_options(
    platform: HeadlessPlatform,
    options: AppRunOptions,
    windows: Vec<AppWindow>,
    ready: impl FnOnce(
        &mut dyn EventLoopContext,
        &[(WindowId, HeadlessOutput)],
    ) -> Result<(), oxiview_platform::Error>,
) -> Result<(), AppError> {
    run(platform, Backend::Headless, options, windows, ready)
}
