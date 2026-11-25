use crate::{Error, FrameDemand, FrameTiming};
use oxiview_platform::WindowWaker;
use oxiview_reactive::{LocalExecutor, Scope};
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
};

const LOCAL_TASK_BUDGET: usize = 256;

#[derive(Default)]
pub(crate) struct WindowFrames(RefCell<Vec<Weak<Cell<FrameDemand>>>>);

impl WindowFrames {
    pub(crate) fn register(&self, demand: &Rc<Cell<FrameDemand>>) {
        let token = Rc::downgrade(demand);
        let mut trees = self.0.borrow_mut();
        if !trees.iter().any(|tree| tree.ptr_eq(&token)) {
            trees.push(token);
        }
    }

    fn demand(&self) -> FrameDemand {
        let mut demand = FrameDemand::default();
        self.0.borrow_mut().retain(|tree| {
            let Some(tree) = tree.upgrade() else {
                return false;
            };
            let tree = tree.get();
            demand.needs_paint |= tree.needs_paint;
            demand.style_animation |= tree.style_animation;
            demand.scroll_animation |= tree.scroll_animation;
            true
        });
        demand
    }
}

struct FrameScope {
    window: Rc<WindowFrames>,
    timing: Option<FrameTiming>,
}

thread_local! {
    static FRAME_SCOPE: RefCell<Option<FrameScope>> = const { RefCell::new(None) };
}

struct FrameScopeGuard(Option<FrameScope>);

impl Drop for FrameScopeGuard {
    fn drop(&mut self) {
        FRAME_SCOPE.replace(self.0.take());
    }
}

impl FrameScope {
    fn enter(self) -> FrameScopeGuard {
        FrameScopeGuard(FRAME_SCOPE.replace(Some(self)))
    }
}

pub(crate) fn current_paint_frame() -> Option<(Rc<WindowFrames>, FrameTiming)> {
    FRAME_SCOPE.with_borrow(|scope| {
        let scope = scope.as_ref()?;
        Some((Rc::clone(&scope.window), scope.timing?))
    })
}

pub(crate) fn with_frame_timing<T>(timing: FrameTiming, paint: impl FnOnce() -> T) -> T {
    let window = FRAME_SCOPE.with_borrow(|scope| scope.as_ref().map(|s| Rc::clone(&s.window)));
    let _scope = window.map(|window| {
        // Only trees painted by this application callback contribute further demand.
        window.0.borrow_mut().clear();
        FrameScope {
            window,
            timing: Some(timing),
        }
        .enter()
    });
    paint()
}

/// One window's lifetime root and wake-driven, thread-local task executor.
/// Field order disposes scoped futures before destroying their executor.
pub(crate) struct WindowRuntime {
    scope: Scope,
    executor: LocalExecutor,
    frames: Rc<WindowFrames>,
}
impl WindowRuntime {
    pub(crate) fn new(waker: WindowWaker) -> Result<Self, Error> {
        let scope = Scope::new()?;
        let executor = LocalExecutor::new(move || match waker.wake() {
            Ok(()) | Err(oxiview_platform::Error::WindowDestroyed) => {}
            Err(error) => tracing::error!(%error, "local task could not wake its window"),
        });
        Ok(Self {
            scope,
            executor,
            frames: Rc::new(WindowFrames::default()),
        })
    }
    pub(crate) fn enter<T>(&self, callback: impl FnOnce() -> Result<T, Error>) -> Result<T, Error> {
        let _frame_scope = FrameScope {
            window: Rc::clone(&self.frames),
            timing: None,
        }
        .enter();
        self.executor.enter(|| self.scope.run(|| Ok(callback())))?
    }
    pub(crate) fn frame_demand(&self) -> FrameDemand {
        self.frames.demand()
    }
    pub(crate) fn poll_ready(&self) -> Result<(), Error> {
        let report = self.executor.poll_ready(LOCAL_TASK_BUDGET)?;
        if report.polled != 0 {
            tracing::trace!(
                polled = report.polled,
                completed = report.completed,
                canceled = report.canceled,
                pending = report.pending,
                more_ready = report.more_ready,
                "window local tasks processed"
            );
        }
        let mut errors = report.errors.into_iter();
        if let Some(error) = errors.next() {
            for remaining in errors {
                tracing::error!(%remaining, "additional window local task failure");
            }
            return Err(Error::Reactive(error));
        }
        // A nonempty ready remainder already schedules a coalesced WindowWake.
        // Sleeping futures create neither polling deadlines nor frame requests.
        Ok(())
    }
    pub(crate) fn finish<T>(&self, result: Result<T, Error>) -> Result<T, Error> {
        let cleanup = self.scope.dispose().map_err(Error::Reactive);
        match (result, cleanup) {
            (Err(error), Err(cleanup)) => {
                tracing::error!(%cleanup,"window runtime cleanup also failed");
                Err(error)
            }
            (Err(error), Ok(())) => Err(error),
            (Ok(value), cleanup) => cleanup.map(|()| value),
        }
    }
}
