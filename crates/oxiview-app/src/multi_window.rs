use crate::host::{self, WindowHost};
use crate::{AppRunOptions, CpuPresenter, Error, HeadlessOutput};
use oxiview_core::{UiTree, View};
use oxiview_platform::{
    Capabilities, EventLoopContext, EventLoopDispatcher, Platform, WindowAttributes,
    WindowEndpoint, WindowId, WindowWaker,
};
use oxiview_platform_headless::HeadlessPlatform;
use oxiview_window::{Application, Error as WindowError, Presenter, WindowTask, WindowTurn};
use std::{
    cell::RefCell,
    collections::{BTreeMap, VecDeque},
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc, Condvar, Mutex, OnceLock, Weak,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread::{self, JoinHandle, ThreadId},
    time::Duration,
};

/// The platform-neutral configuration for opening a window.
pub type AppConfig = WindowAttributes;
/// An application runner failure.
pub type AppError = Error;

type FactoryResult = Result<Box<dyn Application>, oxiview_window::Error>;
type Factory = Box<dyn FnOnce(AppContext) -> FactoryResult + Send>;
type LocalFactory = Box<dyn FnOnce(AppContext) -> FactoryResult>;
type EventNotifier = Arc<dyn Fn() + Send + Sync>;

/// Configuration and a factory for a window. Only the factory crosses threads.
pub struct AppWindow {
    config: AppConfig,
    factory: Factory,
    shared: bool,
    display_sync: bool,
}

impl AppWindow {
    /// Runs the factory and application on a dedicated window thread.
    pub fn new<A: Application + 'static>(
        config: AppConfig,
        factory: impl FnOnce(AppContext) -> A + Send + 'static,
    ) -> Self {
        Self::try_new(config, move |context| Ok(factory(context)))
    }

    /// Runs this window on the same thread as the run's other shared windows.
    /// Factories can access the same thread-local state, including `Rc` values.
    /// Use [`AppContext::open_shared_window`] to capture local state directly.
    pub fn shared<A: Application + 'static>(
        config: AppConfig,
        factory: impl FnOnce(AppContext) -> A + Send + 'static,
    ) -> Self {
        Self::try_shared(config, move |context| Ok(factory(context)))
    }

    /// Creates a dedicated window with a fallible factory.
    pub fn try_new<A: Application + 'static>(
        config: AppConfig,
        factory: impl FnOnce(AppContext) -> Result<A, oxiview_window::Error> + Send + 'static,
    ) -> Self {
        Self {
            config,
            factory: Box::new(move |context| Ok(Box::new(factory(context)?))),
            shared: false,
            display_sync: false,
        }
    }

    /// Creates a shared-thread window with a fallible factory.
    pub fn try_shared<A: Application + 'static>(
        config: AppConfig,
        factory: impl FnOnce(AppContext) -> Result<A, oxiview_window::Error> + Send + 'static,
    ) -> Self {
        Self {
            shared: true,
            ..Self::try_new(config, factory)
        }
    }

    /// Synchronizes ordinary windowed presentation to display scanout when supported by the presenter.
    pub fn with_display_sync(mut self) -> Self {
        self.display_sync = true;
        self
    }
    /// Mounts a declarative view on a dedicated window thread.
    pub fn view(
        config: AppConfig,
        build: impl FnOnce(AppContext, &mut UiTree) -> View + Send + 'static,
    ) -> Self {
        Self::try_view(config, move |context, tree| Ok(build(context, tree)))
    }
    /// Mounts a fallible declarative view on a dedicated window thread.
    pub fn try_view(
        config: AppConfig,
        build: impl FnOnce(AppContext, &mut UiTree) -> Result<View, WindowError> + Send + 'static,
    ) -> Self {
        let logical_size = config.logical_size;
        Self::try_new(config, move |context| {
            host::mount_view(logical_size, |tree| build(context, tree))
        })
    }
    /// Mounts a declarative view on the shared window thread.
    pub fn shared_view(
        config: AppConfig,
        build: impl FnOnce(AppContext, &mut UiTree) -> View + Send + 'static,
    ) -> Self {
        Self::try_shared_view(config, move |context, tree| Ok(build(context, tree)))
    }
    /// Mounts a fallible declarative view on the shared window thread.
    pub fn try_shared_view(
        config: AppConfig,
        build: impl FnOnce(AppContext, &mut UiTree) -> Result<View, WindowError> + Send + 'static,
    ) -> Self {
        let logical_size = config.logical_size;
        Self::try_shared(config, move |context| {
            host::mount_view(logical_size, |tree| build(context, tree))
        })
    }
    /// Builds a [`WindowHost`] on a dedicated window thread.
    pub fn hosted<H: WindowHost + 'static>(
        config: AppConfig,
        build: impl FnOnce(AppContext, &mut UiTree) -> H + Send + 'static,
    ) -> Self {
        Self::try_hosted(config, move |context, tree| Ok(build(context, tree)))
    }
    /// Builds a fallible [`WindowHost`] on a dedicated window thread.
    pub fn try_hosted<H: WindowHost + 'static>(
        config: AppConfig,
        build: impl FnOnce(AppContext, &mut UiTree) -> Result<H, WindowError> + Send + 'static,
    ) -> Self {
        let logical_size = config.logical_size;
        Self::try_new(config, move |context| {
            host::mount_host(logical_size, |tree| build(context, tree))
        })
    }
    /// Builds a [`WindowHost`] on the shared window thread.
    pub fn shared_hosted<H: WindowHost + 'static>(
        config: AppConfig,
        build: impl FnOnce(AppContext, &mut UiTree) -> H + Send + 'static,
    ) -> Self {
        Self::try_shared_hosted(config, move |context, tree| Ok(build(context, tree)))
    }
    /// Builds a fallible [`WindowHost`] on the shared window thread.
    pub fn try_shared_hosted<H: WindowHost + 'static>(
        config: AppConfig,
        build: impl FnOnce(AppContext, &mut UiTree) -> Result<H, WindowError> + Send + 'static,
    ) -> Self {
        let logical_size = config.logical_size;
        Self::try_shared(config, move |context| {
            host::mount_host(logical_size, |tree| build(context, tree))
        })
    }
}

/// Window identity, observation, and access to the running application loop.
#[derive(Clone)]
pub struct AppContext {
    id: WindowId,
    capabilities: Capabilities,
    waker: WindowWaker,
    output: Option<HeadlessOutput>,
    dispatcher: EventLoopDispatcher,
    runner: Weak<Runner>,
    cancelled_open: Arc<AtomicBool>,
    shared: Option<SharedContext>,
}

/// An accepted open request. May be inspected from any thread.
#[derive(Clone, Debug)]
pub struct WindowOpen(Arc<OnceLock<Result<WindowId, WindowOpenError>>>);

impl WindowOpen {
    /// Returns the initialization outcome without waiting, or `None` while pending.
    /// Success identifies an initialized window and does not guarantee a first frame.
    pub fn try_result(&self) -> Option<Result<WindowId, WindowOpenError>> {
        self.0.get().cloned()
    }

    fn resolve(&self, result: Result<WindowId, WindowOpenError>) -> bool {
        self.0.set(result).is_ok()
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

    /// Queues creation of another independent window on the main event loop.
    /// Success means the operation was accepted. The runner reports failures
    /// and cancellations at teardown. Existing windows continue running.
    pub fn open_window(&self, window: AppWindow) -> Result<(), AppError> {
        self.open_window_tracked(window).map(drop)
    }

    /// Queues a window and returns a receipt for its initialization outcome.
    /// The runner also reports failures at teardown.
    pub fn open_window_tracked(&self, window: AppWindow) -> Result<WindowOpen, AppError> {
        let outcome = WindowOpen(Arc::new(OnceLock::new()));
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
        config: AppConfig,
        factory: impl FnOnce(AppContext) -> A + 'static,
    ) -> Result<WindowOpen, AppError> {
        self.try_open_shared_window(config, move |context| Ok(factory(context)))
    }

    /// Queues a peer from the shared window thread with a fallible local factory.
    pub fn try_open_shared_window<A: Application + 'static>(
        &self,
        config: AppConfig,
        factory: impl FnOnce(AppContext) -> Result<A, oxiview_window::Error> + 'static,
    ) -> Result<WindowOpen, AppError> {
        let shared = self
            .shared
            .as_ref()
            .filter(|shared| shared.thread == thread::current().id())
            .ok_or_else(|| {
                Error::Operation("shared peer must be opened on its shared window thread".into())
            })?;
        let key = LOCAL_FACTORIES.with(|local| {
            let mut local = local.borrow_mut();
            let key = local.next;
            local.next = key
                .checked_add(1)
                .ok_or_else(|| Error::Operation("shared factory identities exhausted".into()))?;
            local.factories.insert(
                key,
                Box::new(move |context| Ok(Box::new(factory(context)?))),
            );
            Ok::<_, Error>(key)
        })?;
        let ticket = LocalTicket {
            key: Some(key),
            queue: shared.queue.clone(),
        };
        self.open_window_tracked(AppWindow {
            config,
            factory: Box::new(move |context| ticket.take()?(context)),
            shared: true,
            display_sync: false,
        })
    }

    /// Queues a declarative peer on this shared window thread.
    pub fn open_shared_view(
        &self,
        config: AppConfig,
        build: impl FnOnce(AppContext, &mut UiTree) -> View + 'static,
    ) -> Result<WindowOpen, AppError> {
        self.try_open_shared_view(config, move |context, tree| Ok(build(context, tree)))
    }
    /// Queues a fallible declarative peer on this shared window thread.
    pub fn try_open_shared_view(
        &self,
        config: AppConfig,
        build: impl FnOnce(AppContext, &mut UiTree) -> Result<View, WindowError> + 'static,
    ) -> Result<WindowOpen, AppError> {
        let logical_size = config.logical_size;
        self.try_open_shared_window(config, move |context| {
            host::mount_view(logical_size, |tree| build(context, tree))
        })
    }
    /// Queues a hosted peer on this shared window thread.
    pub fn open_shared_hosted<H: WindowHost + 'static>(
        &self,
        config: AppConfig,
        build: impl FnOnce(AppContext, &mut UiTree) -> H + 'static,
    ) -> Result<WindowOpen, AppError> {
        self.try_open_shared_hosted(config, move |context, tree| Ok(build(context, tree)))
    }
    /// Queues a fallible hosted peer on this shared window thread.
    pub fn try_open_shared_hosted<H: WindowHost + 'static>(
        &self,
        config: AppConfig,
        build: impl FnOnce(AppContext, &mut UiTree) -> Result<H, WindowError> + 'static,
    ) -> Result<WindowOpen, AppError> {
        let logical_size = config.logical_size;
        self.try_open_shared_window(config, move |context| {
            host::mount_host(logical_size, |tree| build(context, tree))
        })
    }
}

/// Runs native windows on the process main thread. The default native adapter
/// is currently macOS. Closing the last window ends the run.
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

    #[cfg(not(target_os = "macos"))]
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

enum Backend {
    Headless,
    Native,
}

fn run(
    platform: impl Platform,
    backend: Backend,
    options: AppRunOptions,
    windows: Vec<AppWindow>,
    ready: impl FnOnce(
        &mut dyn EventLoopContext,
        &[(WindowId, HeadlessOutput)],
    ) -> Result<(), oxiview_platform::Error>,
) -> Result<(), Error> {
    let runner = Arc::new(Runner {
        backend,
        options,
        workers: Mutex::new(Workers::default()),
        cancelled_open: Arc::new(AtomicBool::new(false)),
    });
    let platform_result = platform.run(|context| {
        let mut outputs = Vec::new();
        for window in windows {
            match runner.open(context, window, None) {
                Ok(Some(output)) => outputs.push(output),
                Ok(None) => {}
                Err(error) => {
                    runner.workers().record(error);
                    return context.request_exit();
                }
            }
        }
        ready(context, &outputs)
    });
    let state = std::mem::take(&mut *runner.workers());
    let worker_result = state.finish();
    platform_result?;
    worker_result?;
    if runner.cancelled_open.load(Ordering::Relaxed) {
        return Err(Error::Operation(WindowOpenError::Cancelled.to_string()));
    }
    Ok(())
}

type Worker = JoinHandle<Result<(), oxiview_window::Error>>;

struct Runner {
    backend: Backend,
    options: AppRunOptions,
    workers: Mutex<Workers>,
    cancelled_open: Arc<AtomicBool>,
}

#[derive(Default)]
struct Workers {
    shared: Option<SharedWorker>,
    dedicated: Vec<Worker>,
    error: Option<Error>,
}

impl Runner {
    fn workers(&self) -> std::sync::MutexGuard<'_, Workers> {
        self.workers
            .lock()
            .unwrap_or_else(|error| error.into_inner())
    }

    fn open(
        self: &Arc<Self>,
        context: &mut dyn EventLoopContext,
        window: AppWindow,
        request: Option<Arc<OpenRequest>>,
    ) -> Result<Option<(WindowId, HeadlessOutput)>, Error> {
        let dispatcher = context.dispatcher()?;
        let created = context.create_window(window.config)?;
        let id = created.main.id();
        let (output, presenter) = match &self.backend {
            Backend::Headless => {
                let output = HeadlessOutput::default();
                (Some(output.clone()), PresenterConfig::Headless(output))
            }
            Backend::Native => (
                None,
                PresenterConfig::Native {
                    display_sync: window.display_sync,
                },
            ),
        };
        let observed = output.clone().map(|output| (id, output));
        let job = Job {
            id,
            options: self.options,
            dispatcher,
            runner: Arc::downgrade(self),
            cancelled_open: self.cancelled_open.clone(),
            output,
            factory: window.factory,
            presenter,
            endpoint: created.endpoint,
            request,
        };
        if window.shared {
            let queue = {
                let mut workers = self.workers();
                let worker = match &workers.shared {
                    Some(worker) => worker,
                    None => workers.shared.insert(SharedWorker::spawn()?),
                };
                worker.queue.clone()
            };
            queue.send(SharedMessage::Start(job))?;
        } else {
            let worker = thread::Builder::new()
                .name("oxiview-window".into())
                .spawn(move || match job.start(None) {
                    Ok(window) => window.run(),
                    Err(oxiview_window::Error::Platform(
                        oxiview_platform::Error::WindowDestroyed,
                    )) => Ok(()),
                    Err(error) => Err(error),
                })
                .map_err(|error| Error::Operation(error.to_string()))?;
            self.workers().dedicated.push(worker);
        }
        Ok(observed)
    }
}

impl Workers {
    fn reap_finished(&mut self) {
        let mut still_running = Vec::new();
        for worker in std::mem::take(&mut self.dedicated) {
            if worker.is_finished() {
                self.join(worker);
            } else {
                still_running.push(worker);
            }
        }
        self.dedicated = still_running;
    }

    fn record(&mut self, error: Error) {
        self.error.get_or_insert(error);
    }

    fn join(&mut self, worker: Worker) {
        match worker.join() {
            Ok(Ok(())) => {}
            Ok(Err(error)) => self.record(Error::Core(error)),
            Err(_) => self.record(Error::Operation(
                "window thread unwind escaped boundary".into(),
            )),
        }
    }

    fn finish(mut self) -> Result<(), Error> {
        for worker in std::mem::take(&mut self.dedicated) {
            self.join(worker);
        }
        if let Some(shared) = self.shared.take() {
            let SharedWorker { queue, worker } = shared;
            let wake = queue.wake.clone();
            drop(queue);
            wake.notify();
            self.join(worker);
        }
        self.error.map_or(Ok(()), Err)
    }
}

enum PresenterConfig {
    Headless(HeadlessOutput),
    Native { display_sync: bool },
}

impl PresenterConfig {
    fn start(
        self,
        endpoint: &mut dyn WindowEndpoint,
    ) -> Result<Box<dyn Presenter>, oxiview_window::Error> {
        match self {
            Self::Headless(output) => {
                // This endpoint query also detects a close before the worker started.
                endpoint.native_surface_handle()?;
                Ok(Box::new(CpuPresenter::new(output)))
            }
            Self::Native { display_sync } => Ok(Box::new(crate::SurfacePresenter::new(
                endpoint,
                display_sync,
            )?)),
        }
    }
}

struct Job {
    id: WindowId,
    options: AppRunOptions,
    dispatcher: EventLoopDispatcher,
    runner: Weak<Runner>,
    cancelled_open: Arc<AtomicBool>,
    output: Option<HeadlessOutput>,
    factory: Factory,
    presenter: PresenterConfig,
    endpoint: Box<dyn WindowEndpoint>,
    request: Option<Arc<OpenRequest>>,
}

impl Job {
    fn start(
        mut self,
        shared: Option<(&SharedContext, &EventNotifier)>,
    ) -> Result<WindowTask<'static>, oxiview_window::Error> {
        let request = self.request.take();
        let id = self.id;
        let result = self.initialize(shared);
        if let Some(request) = request {
            match &result {
                Ok(_) => {
                    request.outcome.resolve(Ok(id));
                }
                Err(oxiview_window::Error::Platform(oxiview_platform::Error::WindowDestroyed)) => {
                    // A destroyed endpoint leaves the request incomplete for its drop guard.
                }
                Err(error) => {
                    request
                        .outcome
                        .resolve(Err(WindowOpenError::Failed(error.to_string())));
                }
            }
        }
        result
    }

    fn initialize(
        mut self,
        shared: Option<(&SharedContext, &EventNotifier)>,
    ) -> Result<WindowTask<'static>, oxiview_window::Error> {
        if let Some((_, notify)) = shared {
            self.endpoint.set_event_notifier(notify.clone())?;
        }
        WindowTask::new_with_options(self.endpoint, self.options, |endpoint| {
            let presenter = self.presenter.start(endpoint)?;
            let application = (self.factory)(AppContext {
                id: self.id,
                capabilities: endpoint.capabilities(),
                waker: endpoint.waker(),
                dispatcher: self.dispatcher,
                runner: self.runner,
                cancelled_open: self.cancelled_open,
                output: self.output,
                shared: shared.map(|(shared, _)| shared.clone()),
            })?;
            Ok((application, presenter))
        })
    }
}

#[derive(Clone)]
struct SharedContext {
    thread: ThreadId,
    queue: Weak<SharedQueue>,
}

#[derive(Default)]
struct LocalFactories {
    next: u64,
    factories: BTreeMap<u64, LocalFactory>,
}

thread_local! {
    static LOCAL_FACTORIES: RefCell<LocalFactories> = RefCell::default();
}

// Only the key crosses the main thread. The shared worker owns the closure
// and drops it locally when dispatch or endpoint initialization fails.
struct LocalTicket {
    key: Option<u64>,
    queue: Weak<SharedQueue>,
}

impl LocalTicket {
    fn take(mut self) -> Result<LocalFactory, oxiview_window::Error> {
        self.key.take().and_then(take_factory).ok_or_else(|| {
            oxiview_window::Error::Application("shared window factory unavailable".into())
        })
    }
}

impl Drop for LocalTicket {
    fn drop(&mut self) {
        if let Some(key) = self.key
            && let Some(queue) = self.queue.upgrade()
        {
            let _ = queue.send(SharedMessage::Discard(key));
        }
    }
}

fn take_factory(key: u64) -> Option<LocalFactory> {
    LOCAL_FACTORIES.with(|local| local.borrow_mut().factories.remove(&key))
}

enum SharedMessage {
    Start(Job),
    Discard(u64),
}

struct SharedWorker {
    queue: Arc<SharedQueue>,
    worker: Worker,
}

impl SharedWorker {
    fn spawn() -> Result<Self, Error> {
        let wake = Arc::new(WorkerWake::default());
        let (sender, receiver) = mpsc::channel();
        let queue = Arc::new(SharedQueue {
            sender,
            wake: wake.clone(),
        });
        let weak_queue = Arc::downgrade(&queue);
        let worker = thread::Builder::new()
            .name("oxiview-shared-windows".into())
            .spawn(move || run_shared(receiver, wake, weak_queue))
            .map_err(|error| Error::Operation(error.to_string()))?;
        Ok(Self { queue, worker })
    }
}

struct SharedQueue {
    sender: mpsc::Sender<SharedMessage>,
    wake: Arc<WorkerWake>,
}

impl SharedQueue {
    fn send(&self, message: SharedMessage) -> Result<(), Error> {
        self.sender
            .send(message)
            .map_err(|_| Error::Operation("shared window thread disconnected".into()))?;
        self.wake.notify();
        Ok(())
    }
}

#[derive(Default)]
struct WorkerWake {
    notified: Mutex<bool>,
    changed: Condvar,
}

impl WorkerWake {
    fn notify(&self) {
        *self
            .notified
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = true;
        self.changed.notify_one();
    }

    fn wait(&self, timeout: Option<Duration>) {
        let notified = self
            .notified
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let mut notified = match timeout {
            Some(timeout) => {
                self.changed
                    .wait_timeout_while(notified, timeout, |pending| !*pending)
                    .unwrap_or_else(|error| error.into_inner())
                    .0
            }
            None => self
                .changed
                .wait_while(notified, |pending| !*pending)
                .unwrap_or_else(|error| error.into_inner()),
        };
        *notified = false;
    }
}

fn run_shared(
    receiver: mpsc::Receiver<SharedMessage>,
    wake: Arc<WorkerWake>,
    queue: Weak<SharedQueue>,
) -> Result<(), oxiview_window::Error> {
    let shared = SharedContext {
        thread: thread::current().id(),
        queue,
    };
    let signal = wake.clone();
    let notify: EventNotifier = Arc::new(move || signal.notify());
    let mut active = VecDeque::new();
    let mut failure = None;
    loop {
        // Admit one new factory per round so an open request flood cannot starve
        // the application state of windows that are already running.
        let mut progressed = false;
        match receiver.try_recv() {
            Ok(SharedMessage::Start(job)) => {
                progressed = true;
                match job.start(Some((&shared, &notify))) {
                    Ok(window) => active.push_back(window),
                    Err(oxiview_window::Error::Platform(
                        oxiview_platform::Error::WindowDestroyed,
                    )) => {}
                    Err(error) => {
                        failure.get_or_insert(error);
                    }
                }
            }
            Ok(SharedMessage::Discard(key)) => {
                progressed = true;
                if catch_unwind(AssertUnwindSafe(|| drop(take_factory(key)))).is_err() {
                    failure.get_or_insert(oxiview_window::Error::Panicked);
                }
            }
            Err(mpsc::TryRecvError::Disconnected) if active.is_empty() => break,
            Err(_) => {}
        }
        let mut next_timeout = None;
        for _ in 0..active.len() {
            let Some(window) = active.pop_front() else {
                break;
            };
            match window.poll() {
                Ok(WindowTurn::Progress(window)) => {
                    progressed = true;
                    active.push_back(window);
                }
                Ok(WindowTurn::Idle { window, timeout }) => {
                    if let Some(timeout) = timeout {
                        next_timeout =
                            Some(next_timeout.map_or(timeout, |next: Duration| next.min(timeout)));
                    }
                    active.push_back(window);
                }
                Ok(WindowTurn::Finished) => progressed = true,
                Err(error) => {
                    progressed = true;
                    failure.get_or_insert(error);
                }
            }
        }
        if !progressed {
            wake.wait(next_timeout);
        }
    }
    failure.map_or(Ok(()), Err)
}
