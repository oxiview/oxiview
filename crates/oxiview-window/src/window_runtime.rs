//! Owns reactive work and per-tree frame demand on the window thread. Scoped
//! timing and weak frame links prevent work from leaking between windows.

use crate::{
    Error, FrameDemand, FrameKind, FrameProfile, FrameStage, FrameTiming, Scheduler,
    profiling::WindowProfiler, scheduler::WindowPolicy,
};
use oxiview_base::{Clock, Point};
use oxiview_platform::{
    FramePolicy, PlatformCommand, PointerCursor, WindowEvent, WindowId, WindowWaker,
};
use oxiview_reactive::{LocalExecutor, Scope};
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

const LOCAL_TASK_BUDGET: usize = 256;

/// One retained tree's frame demand and pointer cursor for the current window.
#[derive(Default)]
pub struct WindowFrameSlot {
    demand: Cell<FrameDemand>,
    window_policy: RefCell<Weak<WindowPolicy>>,
    detached_policy: Cell<Option<FramePolicy>>,
    cursor: Cell<PointerCursor>,
}

impl WindowFrameSlot {
    /// Creates an idle slot with the default cursor.
    #[inline]
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a slot bound to the window currently running on this thread, if any.
    pub fn for_current_window() -> Option<Self> {
        FRAME_SCOPE.with_borrow(|scope| {
            let policy = &scope.as_ref()?.window.policy;
            Some(Self {
                window_policy: RefCell::new(Rc::downgrade(policy)),
                ..Self::default()
            })
        })
    }

    /// The owning window's requested policy, or this detached tree's initial request.
    pub fn frame_policy(&self) -> FramePolicy {
        self.window_policy.borrow().upgrade().map_or_else(
            || self.detached_policy.get().unwrap_or_default(),
            |policy| policy.requested(),
        )
    }

    /// Publishes a request on the window thread. A detached slot keeps it until first paint.
    pub fn set_frame_policy(&self, policy: FramePolicy) {
        if let Some(window) = self.window_policy.borrow().upgrade() {
            window.request(policy);
        } else {
            self.detached_policy.set(Some(policy));
        }
    }

    /// Demand last published by the tree that owns this slot.
    #[inline]
    pub fn demand(&self) -> FrameDemand {
        self.demand.get()
    }

    /// Replaces the published demand.
    #[inline]
    pub fn set_demand(&self, demand: FrameDemand) {
        self.demand.set(demand);
    }

    /// Updates the published demand in place.
    #[inline]
    pub fn update_demand(&self, update: impl FnOnce(&mut FrameDemand)) {
        let mut demand = self.demand.get();
        update(&mut demand);
        self.demand.set(demand);
    }

    /// Cursor last published by the tree that owns this slot.
    #[inline]
    pub fn cursor(&self) -> PointerCursor {
        self.cursor.get()
    }

    /// Replaces the published cursor.
    #[inline]
    pub fn set_cursor(&self, cursor: PointerCursor) {
        self.cursor.set(cursor);
    }
}

struct WindowPointer {
    active: bool,
    visible: bool,
    position: Option<Point>,
}

#[derive(Default)]
struct WindowFrames {
    window_id: Cell<Option<WindowId>>,
    policy: Rc<WindowPolicy>,
    trees: RefCell<Vec<Weak<WindowFrameSlot>>>,
    pointer: RefCell<Option<WindowPointer>>,
    sent_cursor: Cell<PointerCursor>,
    profiling_enabled: Cell<bool>,
    profiler: RefCell<WindowProfiler>,
}

impl Drop for WindowFrames {
    fn drop(&mut self) {
        if self.profiling_enabled.replace(false) {
            ACTIVE_PROFILERS.fetch_sub(1, Ordering::Relaxed);
        }
    }
}

impl WindowFrames {
    fn register(&self, frame: &Rc<WindowFrameSlot>) {
        if !frame
            .window_policy
            .borrow()
            .ptr_eq(&Rc::downgrade(&self.policy))
        {
            frame.window_policy.replace(Rc::downgrade(&self.policy));
            if let Some(request) = frame.detached_policy.take() {
                self.policy.request(request);
            }
        }
        let token = Rc::downgrade(frame);
        let mut trees = self.trees.borrow_mut();
        trees.retain(|tree| tree.strong_count() != 0 && !tree.ptr_eq(&token));
        trees.push(token);
    }

    fn demand(&self) -> FrameDemand {
        let mut demand = FrameDemand::default();
        for tree in self.trees.borrow().iter().filter_map(Weak::upgrade) {
            demand.include(tree.demand());
        }
        demand
    }

    fn refresh_demand(&self) -> FrameDemand {
        let mut demand = FrameDemand::default();
        // Reclaim dead slots as part of the turn's scan without a second pass.
        self.trees.borrow_mut().retain(|tree| {
            let Some(tree) = tree.upgrade() else {
                return false;
            };
            demand.include(tree.demand());
            true
        });
        demand
    }

    fn pointer_position(&self) -> Option<Point> {
        self.pointer.borrow().as_ref()?.position
    }

    fn observe_pointer(&self, event: &WindowEvent) {
        let mut pointer = self.pointer.borrow_mut();
        let Some(pointer) = pointer.as_mut() else {
            return;
        };
        let previous = pointer.position;
        match event {
            WindowEvent::PointerMoved { position, .. }
            | WindowEvent::PointerButton { position, .. }
                if pointer.active && pointer.visible =>
            {
                pointer.position = Some(*position);
            }
            WindowEvent::ActivationChanged { active, .. } => {
                pointer.active = *active;
                if !active {
                    pointer.position = None;
                }
            }
            WindowEvent::VisibilityChanged { visible, .. } => {
                pointer.visible = *visible;
                if !visible {
                    pointer.position = None;
                }
            }
            WindowEvent::PointerLeft { .. } | WindowEvent::PointerInterrupted { .. } => {
                pointer.position = None;
            }
            WindowEvent::Resized { physical_size, .. }
                if physical_size.width == 0 || physical_size.height == 0 =>
            {
                pointer.position = None;
            }
            _ => {}
        }
        if previous != pointer.position {
            // A tree must sample the new position before its cursor can apply.
            for tree in self.trees.borrow().iter().filter_map(Weak::upgrade) {
                tree.cursor.set(PointerCursor::Default);
            }
        }
    }

    fn cursor(&self) -> PointerCursor {
        // The last retained tree painted in the window callback owns its cursor.
        self.trees
            .borrow()
            .iter()
            .rev()
            .find_map(Weak::upgrade)
            .map_or(PointerCursor::Default, |tree| tree.cursor.get())
    }

    fn set_profiling(&self, capacity: Option<usize>) {
        let now_enabled = self.profiler.borrow_mut().configure(capacity);
        let was_enabled = self.profiling_enabled.replace(now_enabled);
        match (was_enabled, now_enabled) {
            (false, true) => {
                ACTIVE_PROFILERS.fetch_add(1, Ordering::Relaxed);
            }
            (true, false) => {
                ACTIVE_PROFILERS.fetch_sub(1, Ordering::Relaxed);
            }
            _ => {}
        }
    }
}

struct FrameScope {
    window: Rc<WindowFrames>,
    timing: Option<FrameTiming>,
    paint_policy: FramePolicy,
}

static ACTIVE_PAINT_SCOPES: AtomicUsize = AtomicUsize::new(0);
static ACTIVE_PROFILERS: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    static FRAME_SCOPE: RefCell<Option<FrameScope>> = const { RefCell::new(None) };
}

#[must_use]
struct FrameScopeGuard {
    previous_scope: Option<FrameScope>,
    counted_paint: bool,
}

impl Drop for FrameScopeGuard {
    fn drop(&mut self) {
        if self.counted_paint {
            ACTIVE_PAINT_SCOPES.fetch_sub(1, Ordering::Relaxed);
        }
        FRAME_SCOPE.replace(self.previous_scope.take());
    }
}

impl FrameScope {
    fn enter(self) -> FrameScopeGuard {
        let counted_paint = self.timing.is_some();
        if counted_paint {
            ACTIVE_PAINT_SCOPES.fetch_add(1, Ordering::Relaxed);
        }
        FrameScopeGuard {
            previous_scope: FRAME_SCOPE.replace(Some(self)),
            counted_paint,
        }
    }
}

#[inline]
fn current_paint_frame() -> Option<(Rc<WindowFrames>, FrameTiming)> {
    if ACTIVE_PAINT_SCOPES.load(Ordering::Relaxed) == 0 {
        return None;
    }
    current_paint_frame_slow()
}

#[cold]
#[inline(never)]
fn current_paint_frame_slow() -> Option<(Rc<WindowFrames>, FrameTiming)> {
    FRAME_SCOPE.with_borrow(|scope| {
        let scope = scope.as_ref()?;
        Some((Rc::clone(&scope.window), scope.timing?))
    })
}

#[cold]
#[inline(never)]
fn profile_current_stage_slow<T>(stage: FrameStage, work: impl FnOnce() -> T) -> T {
    let window = FRAME_SCOPE.with_borrow(|scope| {
        let scope = scope.as_ref()?;
        scope
            .window
            .profiling_enabled
            .get()
            .then(|| Rc::clone(&scope.window))
    });
    let Some(window) = window else {
        return work();
    };
    let start = window.profiler.borrow().clock_now();
    let result = work();
    if let Some(start) = start {
        let mut profiler = window.profiler.borrow_mut();
        if let Some(end) = profiler.clock_now() {
            profiler.record_stage(stage, start, end.saturating_sub(start));
        }
    }
    result
}

/// Enables or disables per-frame stage profiling on the current window thread.
///
/// Passing `Some(capacity)` with `capacity > 0` enables profiling with a bounded ring
/// holding at most `capacity` recent [`FrameProfile`]s. Passing `None` or `Some(0)`
/// disables profiling and clears buffered profiles. Does nothing outside a window scope.
pub fn set_frame_profiling(capacity: Option<usize>) {
    FRAME_SCOPE.with_borrow(|scope| {
        if let Some(scope) = scope.as_ref() {
            scope.window.set_profiling(capacity);
        }
    });
}

/// Returns whether per-frame stage profiling is enabled for the current window.
/// Returns `false` outside a window scope.
pub fn frame_profiling_enabled() -> bool {
    if ACTIVE_PROFILERS.load(Ordering::Relaxed) == 0 {
        return false;
    }
    FRAME_SCOPE.with_borrow(|scope| {
        scope
            .as_ref()
            .is_some_and(|scope| scope.window.profiling_enabled.get())
    })
}

/// Copies all buffered [`FrameProfile`]s for the current window in chronological order.
/// Returns an empty vector outside a window scope or when profiling is disabled.
pub fn frame_profiles() -> Vec<FrameProfile> {
    FRAME_SCOPE.with_borrow(|scope| {
        scope
            .as_ref()
            .map_or_else(Vec::new, |scope| scope.window.profiler.borrow().snapshot())
    })
}

/// Drains and returns all buffered [`FrameProfile`]s for the current window in chronological
/// order. Leaves profiling enabled or disabled in its current state.
pub fn take_frame_profiles() -> Vec<FrameProfile> {
    FRAME_SCOPE.with_borrow(|scope| {
        scope
            .as_ref()
            .map_or_else(Vec::new, |scope| scope.window.profiler.borrow_mut().drain())
    })
}

/// Returns the current window's identity on the window thread, or `None` outside a window scope.
pub fn current_window_id() -> Option<WindowId> {
    FRAME_SCOPE.with_borrow(|scope| scope.as_ref()?.window.window_id.get())
}

/// Samples the current window endpoint's monotonic backend clock, or `None` outside a window
/// scope or when the endpoint does not expose a shared clock.
pub fn current_window_clock_now() -> Option<Duration> {
    FRAME_SCOPE.with_borrow(|scope| scope.as_ref()?.window.profiler.borrow().clock_now())
}

fn is_current_window(window: &Rc<WindowFrames>) -> bool {
    FRAME_SCOPE.with_borrow(|scope| {
        scope
            .as_ref()
            .is_some_and(|scope| Rc::ptr_eq(&scope.window, window))
    })
}

pub(crate) fn with_frame_timing<T>(
    timing: FrameTiming,
    paint_policy: FramePolicy,
    paint: impl FnOnce() -> T,
) -> T {
    let window = FRAME_SCOPE.with_borrow(|scope| scope.as_ref().map(|s| Rc::clone(&s.window)));
    let _scope = window.map(|window| {
        // Only trees painted by this application callback contribute further demand.
        window.trees.borrow_mut().clear();
        FrameScope {
            window,
            timing: Some(timing),
            paint_policy,
        }
        .enter()
    });
    paint()
}

/// Explicit frame-registry handle shared by a window and the trees it paints.
#[derive(Clone)]
pub struct WindowFrameContext(Rc<WindowFrames>);

impl WindowFrameContext {
    /// Whether any window on any thread is currently inside a timed paint callback.
    #[inline]
    pub fn has_active_paint() -> bool {
        ACTIVE_PAINT_SCOPES.load(Ordering::Relaxed) != 0
    }

    /// Measures `work` as `stage` on the active window's endpoint clock when profiling is
    /// enabled. Costs a single relaxed atomic load when no window has profiling enabled.
    #[inline]
    pub fn profile_current_stage<T>(stage: FrameStage, work: impl FnOnce() -> T) -> T {
        if ACTIVE_PROFILERS.load(Ordering::Relaxed) == 0 {
            return work();
        }
        profile_current_stage_slow(stage, work)
    }

    /// Window and timing of the active paint callback.
    #[inline]
    pub fn current_paint() -> Option<(Self, FrameTiming)> {
        current_paint_frame().map(|(frames, timing)| (Self(frames), timing))
    }

    /// Display policy sampled at entry to this thread's active paint callback.
    pub fn current_frame_policy() -> FramePolicy {
        FRAME_SCOPE.with_borrow(|scope| {
            scope
                .as_ref()
                .map_or(FramePolicy::OnDemand, |s| s.paint_policy)
        })
    }

    /// Whether this registry is the thread's active window scope.
    #[inline]
    pub fn is_current(&self) -> bool {
        is_current_window(&self.0)
    }

    /// Logical pointer position when the window is tracking a visible, active cursor.
    #[inline]
    pub fn pointer_position(&self) -> Option<Point> {
        self.0.pointer_position()
    }

    /// Publishes one tree slot. Repeating a slot replaces its previous registration.
    pub fn register(&self, slot: &Rc<WindowFrameSlot>) {
        self.0.register(slot);
    }

    /// Whether both handles address the same window registry.
    pub fn ptr_eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }

    /// Runs `paint` against the active window using `timing`.
    /// Without an active window scope, `paint` still runs and no timing is published.
    pub fn with_frame_timing<T>(timing: FrameTiming, paint: impl FnOnce() -> T) -> T {
        with_frame_timing(timing, Self::current_frame_policy(), paint)
    }

    /// Enters a window frame scope that is not attached to a platform endpoint.
    pub fn enter_standalone<T>(callback: impl FnOnce(&Self) -> T) -> T {
        let context = Self(Rc::new(WindowFrames::default()));
        let _guard = FrameScope {
            window: Rc::clone(&context.0),
            timing: None,
            paint_policy: FramePolicy::OnDemand,
        }
        .enter();
        callback(&context)
    }

    /// Aggregated demand of the slots currently registered with this window.
    pub fn demand(&self) -> FrameDemand {
        self.0.demand()
    }

    /// Non-owning identity so a retained tree does not keep the registry alive.
    pub fn downgrade(&self) -> WindowFrameLink {
        WindowFrameLink(Rc::downgrade(&self.0))
    }
}

/// Non-owning link to a window frame registry.
/// A retained tree stores this so the registry can drop with its window.
#[derive(Clone, Default)]
pub struct WindowFrameLink(Weak<WindowFrames>);

impl WindowFrameLink {
    /// A link that never resolves.
    pub fn new() -> Self {
        Self::default()
    }

    /// The registry, when its window still owns it.
    pub fn upgrade(&self) -> Option<WindowFrameContext> {
        self.0.upgrade().map(WindowFrameContext)
    }
}

/// One window's lifetime root and wake-driven, thread-local task executor.
/// Field order disposes scoped futures before destroying their executor.
pub(crate) struct WindowRuntime {
    scope: Scope,
    executor: LocalExecutor,
    frames: Rc<WindowFrames>,
}
impl WindowRuntime {
    pub(crate) fn new(waker: WindowWaker, initial_policy: FramePolicy) -> Result<Self, Error> {
        let scope = Scope::new()?;
        let executor = LocalExecutor::new(move || match waker.wake() {
            Ok(()) | Err(oxiview_platform::Error::WindowDestroyed) => {}
            Err(error) => tracing::error!(%error, "local task could not wake its window"),
        });
        let frames = Rc::new(WindowFrames::default());
        frames.policy.request(initial_policy);
        Ok(Self {
            scope,
            executor,
            frames,
        })
    }
    pub(crate) fn set_window_id(&self, window_id: WindowId) {
        self.frames.window_id.set(Some(window_id));
    }
    pub(crate) fn configure_profiling(
        &self,
        clock: Option<Arc<dyn Clock + Send + Sync>>,
        capacity: Option<usize>,
    ) {
        self.frames.profiler.borrow_mut().set_clock(clock);
        self.frames.set_profiling(capacity);
    }
    #[inline]
    pub(crate) fn is_profiling_enabled(&self) -> bool {
        self.frames.profiling_enabled.get()
    }
    pub(crate) fn record_events(&self, duration: Duration) {
        self.frames.profiler.borrow_mut().record_events(duration);
    }
    pub(crate) fn record_stage(&self, stage: FrameStage, start: Duration, duration: Duration) {
        self.frames
            .profiler
            .borrow_mut()
            .record_stage(stage, start, duration);
    }
    pub(crate) fn begin_frame_profile(&self, frame_start: Duration) {
        self.frames.profiler.borrow_mut().begin_frame(frame_start);
    }
    pub(crate) fn finish_paint_fallback(&self, start: Duration, duration: Duration) {
        self.frames
            .profiler
            .borrow_mut()
            .finish_paint_fallback(start, duration);
    }
    pub(crate) fn abort_frame_profile(&self) {
        self.frames.profiler.borrow_mut().abort_frame();
    }
    pub(crate) fn finish_frame_profile(
        &self,
        window_id: WindowId,
        frame_kind: FrameKind,
        frame_end: Duration,
    ) {
        self.frames
            .profiler
            .borrow_mut()
            .finish_frame(window_id, frame_kind, frame_end);
    }
    pub(crate) fn enter<T>(&self, callback: impl FnOnce() -> Result<T, Error>) -> Result<T, Error> {
        let _frame_scope = FrameScope {
            window: Rc::clone(&self.frames),
            timing: None,
            paint_policy: FramePolicy::OnDemand,
        }
        .enter();
        self.executor.enter(|| self.scope.run(|| Ok(callback())))?
    }
    pub(crate) fn scheduler(&self) -> Scheduler {
        Scheduler::for_window(Rc::clone(&self.frames.policy))
    }

    pub(crate) fn refresh_frame_demand(&self) -> FrameDemand {
        self.frames.refresh_demand()
    }
    pub(crate) fn enable_pointer_cursor(&self) {
        self.frames.pointer.replace(Some(WindowPointer {
            active: true,
            visible: true,
            position: None,
        }));
    }
    pub(crate) fn observe_pointer(&self, event: &WindowEvent) {
        self.frames.observe_pointer(event);
    }
    pub(crate) fn take_cursor_command(&self, closing: bool) -> Option<PlatformCommand> {
        let cursor = if closing {
            PointerCursor::Default
        } else {
            self.frames.cursor()
        };
        (self.frames.sent_cursor.replace(cursor) != cursor)
            .then_some(PlatformCommand::SetPointerCursor(cursor))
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

#[cfg(test)]
#[path = "window_runtime_tests.rs"]
mod slot_tests;
