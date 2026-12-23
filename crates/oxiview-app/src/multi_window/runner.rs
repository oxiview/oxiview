//! Starts and joins window workers and schedules shared window turns.

use super::{AppContext, AppWindow, Factory, FactoryResult, OpenRequest, WindowOpenError};
use crate::{AppRunOptions, CpuPresenter, Error, HeadlessOutput};
use oxiview_platform::{EventLoopContext, EventLoopDispatcher, Platform, WindowEndpoint, WindowId};
use oxiview_window::{Presenter, WindowTask, WindowTurn};
use std::{
    cell::RefCell,
    collections::{BTreeMap, VecDeque},
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc, Condvar, Mutex, Weak,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread::{self, JoinHandle, ThreadId},
    time::Duration,
};
type LocalFactory = Box<dyn FnOnce(AppContext) -> FactoryResult>;
type EventNotifier = Arc<dyn Fn() + Send + Sync>;

pub(super) enum Backend {
    Headless,
    Native,
    #[cfg(windows)]
    WindowsCpu,
}

impl Backend {
    fn prepare(self, options: &AppRunOptions) -> Result<Self, Error> {
        match self {
            Self::Headless => options.prepare_gpu(false)?,
            #[cfg(not(windows))]
            Self::Native => options.prepare_gpu(true)?,
            #[cfg(windows)]
            Self::Native if crate::windows::select_cpu(options)? => return Ok(Self::WindowsCpu),
            #[cfg(windows)]
            Self::Native | Self::WindowsCpu => {}
        }
        Ok(self)
    }
}

pub(super) fn run(
    platform: impl Platform,
    backend: Backend,
    options: AppRunOptions,
    windows: Vec<AppWindow>,
    ready: impl FnOnce(
        &mut dyn EventLoopContext,
        &[(WindowId, HeadlessOutput)],
    ) -> Result<(), oxiview_platform::Error>,
) -> Result<(), Error> {
    let backend = backend.prepare(&options)?;
    #[cfg(feature = "hot-patch")]
    let _hot_patch_session = match oxiview_hotpatch::connect_from_env() {
        Ok(session) => session,
        Err(error) => {
            tracing::warn!(%error, "hot-patch devserver connection skipped");
            None
        }
    };
    #[cfg(feature = "devtools")]
    let devtools = options.devtools().cloned();
    let runner = Arc::new(Runner {
        backend,
        options: options.into(),
        #[cfg(feature = "devtools")]
        devtools,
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

pub(super) struct Runner {
    backend: Backend,
    options: oxiview_window::WindowRunOptions,
    #[cfg(feature = "devtools")]
    devtools: Option<crate::DevtoolsOptions>,
    workers: Mutex<Workers>,
    cancelled_open: Arc<AtomicBool>,
}

#[derive(Default)]
pub(super) struct Workers {
    shared: Option<SharedWorker>,
    dedicated: Vec<Worker>,
    error: Option<Error>,
}

impl Runner {
    pub(super) fn workers(&self) -> std::sync::MutexGuard<'_, Workers> {
        self.workers
            .lock()
            .unwrap_or_else(|error| error.into_inner())
    }

    pub(super) fn open(
        self: &Arc<Self>,
        context: &mut dyn EventLoopContext,
        window: AppWindow,
        request: Option<Arc<OpenRequest>>,
    ) -> Result<Option<(WindowId, HeadlessOutput)>, Error> {
        let _span = tracing::debug_span!("app.window_open", shared = window.shared).entered();
        let dispatcher = context.dispatcher()?;
        let created = context.create_window(window.config)?;
        let id = created.main.id();
        let (output, presenter) = match &self.backend {
            Backend::Headless => {
                let output = HeadlessOutput::default();
                (Some(output.clone()), PresenterConfig::Headless(output))
            }
            #[cfg(windows)]
            Backend::WindowsCpu => (None, PresenterConfig::WindowsCpu),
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
            options: oxiview_window::WindowRunOptions {
                frame_policy: window.frame_policy,
                ..self.options
            },
            #[cfg(feature = "devtools")]
            devtools: self.devtools.clone(),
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
            queue.send(SharedMessage::Start(Box::new(job)))?;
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
    pub(super) fn reap_finished(&mut self) {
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

    pub(super) fn record(&mut self, error: Error) {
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
    Native {
        display_sync: bool,
    },
    #[cfg(windows)]
    WindowsCpu,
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
            #[cfg(windows)]
            Self::WindowsCpu => crate::windows::presenter(endpoint, true, false),
            #[cfg(windows)]
            Self::Native { display_sync } => {
                crate::windows::presenter(endpoint, false, display_sync)
            }
            #[cfg(not(windows))]
            Self::Native { display_sync } => Ok(Box::new(crate::SurfacePresenter::new(
                endpoint,
                display_sync,
            )?)),
        }
    }
}

struct Job {
    id: WindowId,
    options: oxiview_window::WindowRunOptions,
    #[cfg(feature = "devtools")]
    devtools: Option<crate::DevtoolsOptions>,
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
                underlay: Default::default(),
                underlay_handle: endpoint.underlay_surface_handle()?,
                id: self.id,
                capabilities: endpoint.capabilities(),
                waker: endpoint.waker(),
                dispatcher: self.dispatcher,
                runner: self.runner,
                cancelled_open: self.cancelled_open,
                output: self.output,
                shared: shared.map(|(shared, _)| shared.clone()),
                #[cfg(feature = "devtools")]
                devtools: self.devtools,
            })?;
            Ok((application, presenter))
        })
    }
}

#[derive(Clone)]
pub(super) struct SharedContext {
    pub(super) thread: ThreadId,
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
pub(super) fn store_local_factory(
    shared: &SharedContext,
    factory: LocalFactory,
) -> Result<LocalTicket, Error> {
    let key = LOCAL_FACTORIES.with(|local| {
        let mut local = local.borrow_mut();
        let key = local.next;
        local.next = key
            .checked_add(1)
            .ok_or_else(|| Error::Operation("shared factory identities exhausted".into()))?;
        local.factories.insert(key, factory);
        Ok::<_, Error>(key)
    })?;
    Ok(LocalTicket {
        key: Some(key),
        queue: shared.queue.clone(),
    })
}

pub(super) struct LocalTicket {
    key: Option<u64>,
    queue: Weak<SharedQueue>,
}

impl LocalTicket {
    pub(super) fn take(mut self) -> Result<LocalFactory, oxiview_window::Error> {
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
    Start(Box<Job>),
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
