//! Owns blocking and interleaved execution on the assigned window thread. The
//! reactive runtime shuts down before application state, and the endpoint outlives
//! the presenter even when a turn fails or unwinds.

use crate::{
    Application, Error, Presenter, WindowRunOptions,
    turn::{Turn, WindowLoop},
    window_runtime,
};
use oxiview_platform::{WindowEndpoint, WindowWaker};
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    time::Duration,
};

/// Runs a window thread to destruction, releasing the presenter before the endpoint.
/// The factory constructs thread-local application/presenter state inside the panic
/// boundary, with endpoint access for native surface initialization. Unexpected
/// unwinds terminate the loop; no captured state is reused.
/// As with all unwind boundaries, aborts and double panics cannot be recovered.
pub fn run_window<A: Application, P: Presenter>(
    endpoint: Box<dyn WindowEndpoint>,
    initialize: impl FnOnce(&mut dyn WindowEndpoint) -> Result<(A, P), Error>,
) -> Result<(), Error> {
    run_window_with_options(endpoint, WindowRunOptions::default(), initialize)
}

/// Runs a window thread with the supplied options for new UI trees.
/// See [`run_window`] for the factory and lifetime contract.
pub fn run_window_with_options<A: Application, P: Presenter>(
    endpoint: Box<dyn WindowEndpoint>,
    options: WindowRunOptions,
    initialize: impl FnOnce(&mut dyn WindowEndpoint) -> Result<(A, P), Error>,
) -> Result<(), Error> {
    WindowTask::new_with_options(endpoint, options, |endpoint| {
        let (application, presenter) = initialize(endpoint)?;
        Ok((Box::new(application), Box::new(presenter)))
    })?
    .run()
}

/// A window's application and presentation state, owned by its assigned thread.
/// A shared thread interleaves turns of several tasks and waits on their endpoints.
pub struct WindowTask<'a> {
    state: WindowLoop,
    options: WindowRunOptions,
    // Cancel scoped tasks before releasing application and presentation state.
    runtime: window_runtime::WindowRuntime,
    application: Box<dyn Application + 'a>,
    presenter: Box<dyn Presenter + 'a>,
    waker: WindowWaker,
    // The endpoint must outlive the presenter, including on error or unwind.
    endpoint: Box<dyn WindowEndpoint>,
}

/// The outcome of one nonblocking window turn.
pub enum WindowTurn<'a> {
    /// The terminal event was processed and the window released.
    Finished,
    /// A turn made progress. Check again after other windows have had a turn.
    Progress(WindowTask<'a>),
    /// No event or deadline was ready.
    Idle {
        /// The local state to keep until the next turn.
        window: WindowTask<'a>,
        /// The maximum wall-clock sleep. None relies on endpoint notifications.
        timeout: Option<Duration>,
    },
}

type WindowParts<'a> = (Box<dyn Application + 'a>, Box<dyn Presenter + 'a>);

enum TurnStatus {
    Finished,
    Progress,
    Idle(Option<Duration>),
}

impl<'a> WindowTask<'a> {
    /// Initializes application and presenter state inside the window's reactive scope.
    /// Register a shared-thread endpoint notifier before calling this method.
    pub fn new(
        endpoint: Box<dyn WindowEndpoint>,
        initialize: impl FnOnce(&mut dyn WindowEndpoint) -> Result<WindowParts<'a>, Error>,
    ) -> Result<Self, Error> {
        Self::new_with_options(endpoint, WindowRunOptions::default(), initialize)
    }

    /// Initializes a window with the supplied options for new UI trees.
    /// See [`Self::new`] for the factory and endpoint contract.
    pub fn new_with_options(
        mut endpoint: Box<dyn WindowEndpoint>,
        options: WindowRunOptions,
        initialize: impl FnOnce(&mut dyn WindowEndpoint) -> Result<WindowParts<'a>, Error>,
    ) -> Result<Self, Error> {
        window_boundary(move || {
            let waker = endpoint.waker();
            let runtime = window_runtime::WindowRuntime::new(waker.clone(), options.frame_policy)?;
            runtime.configure_profiling(endpoint.clock(), options.frame_profiling_capacity);
            let (application, presenter, state) = options.scope(|| {
                runtime.enter(|| {
                    let (mut application, presenter) = initialize(&mut *endpoint)?;
                    match WindowLoop::new(&mut *endpoint, &mut *application, &runtime) {
                        Ok(state) => Ok((application, presenter, state)),
                        Err(error) => runtime.finish(Err(error)),
                    }
                })
            })?;
            Ok(Self {
                state,
                options,
                runtime,
                application,
                presenter,
                waker,
                endpoint,
            })
        })
    }

    /// Blocks on this window's endpoint until destruction.
    pub fn run(self) -> Result<(), Error> {
        window_boundary(move || {
            let mut window = self;
            window.runtime.enter(|| {
                let result = window.state.run_blocking(
                    &mut Turn {
                        endpoint: &mut *window.endpoint,
                        application: &mut *window.application,
                        presenter: &mut *window.presenter,
                        runtime: &window.runtime,
                        waker: &window.waker,
                    },
                    window.options,
                );
                window.options.scope(|| window.runtime.finish(result))
            })
        })
    }

    /// Polls one turn without waiting. The task is dropped on failure.
    pub fn poll(mut self) -> Result<WindowTurn<'a>, Error> {
        window_boundary(move || {
            let result = self.runtime.enter(|| {
                let deadline = self.state.schedule(&mut *self.endpoint, &self.runtime)?;
                let event = self.endpoint.poll_event()?;
                let delivered = event.is_some();
                if let Some(event) = event
                    && !self.options.scope(|| {
                        self.state.event(
                            &mut Turn {
                                endpoint: &mut *self.endpoint,
                                application: &mut *self.application,
                                presenter: &mut *self.presenter,
                                runtime: &self.runtime,
                                waker: &self.waker,
                            },
                            event,
                        )
                    })?
                {
                    return Ok(TurnStatus::Finished);
                }
                // Deliver the event first, then advance a due timer even under
                // a continuous stream of events for this window.
                if let Some(deadline) = deadline.filter(|deadline| self.endpoint.now() >= *deadline)
                {
                    self.state.deadline_reached(deadline);
                    return Ok(TurnStatus::Progress);
                }
                if delivered {
                    return Ok(TurnStatus::Progress);
                }
                let timed = deadline.and_then(|at| self.endpoint.deadline_timeout(at));
                Ok(TurnStatus::Idle(
                    timed.into_iter().chain(self.endpoint.frame_timeout()).min(),
                ))
            });
            match result {
                Ok(TurnStatus::Progress) => Ok(WindowTurn::Progress(self)),
                Ok(TurnStatus::Idle(timeout)) => Ok(WindowTurn::Idle {
                    window: self,
                    timeout,
                }),
                result => {
                    self.options.scope(|| {
                        self.runtime
                            .enter(|| self.runtime.finish(result.map(|_| ())))
                    })?;
                    Ok(WindowTurn::Finished)
                }
            }
        })
    }
}

fn window_boundary<T>(callback: impl FnOnce() -> Result<T, Error>) -> Result<T, Error> {
    // Owned window state is dropped inside the boundary when a turn unwinds.
    match catch_unwind(AssertUnwindSafe(callback)) {
        Ok(result) => {
            if let Err(error) = &result {
                tracing::error!(%error, "window loop terminated");
            }
            result
        }
        Err(_) => {
            tracing::error!("unexpected panic terminated window loop");
            Err(Error::Panicked)
        }
    }
}
