use crate::{Error, FrameDemand, FrameTiming};
use oxiview_base::Point;
use oxiview_platform::{PlatformCommand, PointerCursor, WindowEvent, WindowWaker};
use oxiview_reactive::{LocalExecutor, Scope};
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
    sync::atomic::{AtomicUsize, Ordering},
};

const LOCAL_TASK_BUDGET: usize = 256;

/// One retained tree's frame demand and pointer cursor for the current window.
#[derive(Default)]
pub struct WindowFrameSlot {
    demand: Cell<FrameDemand>,
    cursor: Cell<PointerCursor>,
}

impl WindowFrameSlot {
    /// Creates an idle slot with the default cursor.
    #[inline]
    pub fn new() -> Self {
        Self::default()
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
    trees: RefCell<Vec<Weak<WindowFrameSlot>>>,
    pointer: RefCell<Option<WindowPointer>>,
    sent_cursor: Cell<PointerCursor>,
}

impl WindowFrames {
    fn register(&self, frame: &Rc<WindowFrameSlot>) {
        let token = Rc::downgrade(frame);
        let mut trees = self.trees.borrow_mut();
        trees.retain(|tree| !tree.ptr_eq(&token));
        trees.push(token);
    }

    fn demand(&self) -> FrameDemand {
        let mut demand = FrameDemand::default();
        self.trees.borrow_mut().retain(|tree| {
            let Some(tree) = tree.upgrade() else {
                return false;
            };
            let tree = tree.demand.get();
            demand.needs_paint |= tree.needs_paint;
            demand.style_animation |= tree.style_animation;
            demand.scroll_animation |= tree.scroll_animation;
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
}

struct FrameScope {
    window: Rc<WindowFrames>,
    timing: Option<FrameTiming>,
}

static ACTIVE_PAINT_SCOPES: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    static FRAME_SCOPE: RefCell<Option<FrameScope>> = const { RefCell::new(None) };
}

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

fn is_current_window(window: &Rc<WindowFrames>) -> bool {
    FRAME_SCOPE.with_borrow(|scope| {
        scope
            .as_ref()
            .is_some_and(|scope| Rc::ptr_eq(&scope.window, window))
    })
}

pub(crate) fn with_frame_timing<T>(timing: FrameTiming, paint: impl FnOnce() -> T) -> T {
    let window = FRAME_SCOPE.with_borrow(|scope| scope.as_ref().map(|s| Rc::clone(&s.window)));
    let _scope = window.map(|window| {
        // Only trees painted by this application callback contribute further demand.
        window.trees.borrow_mut().clear();
        FrameScope {
            window,
            timing: Some(timing),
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

    /// Window and timing of the active paint callback.
    #[inline]
    pub fn current_paint() -> Option<(Self, FrameTiming)> {
        current_paint_frame().map(|(frames, timing)| (Self(frames), timing))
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
        with_frame_timing(timing, paint)
    }

    /// Enters a window frame scope that is not attached to a platform endpoint.
    pub fn enter_standalone<T>(callback: impl FnOnce(&Self) -> T) -> T {
        let context = Self(Rc::new(WindowFrames::default()));
        let _guard = FrameScope {
            window: Rc::clone(&context.0),
            timing: None,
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
    pub(crate) fn cursor_command(&self, closing: bool) -> Option<PlatformCommand> {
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
mod slot_tests {
    use super::{WindowFrameContext, WindowFrameSlot};
    use crate::{FrameDemand, FrameKind, FrameTiming};
    use oxiview_platform::PointerCursor;
    use std::{rc::Rc, time::Duration};

    fn timing() -> FrameTiming {
        FrameTiming {
            predicted_presentation_timestamp: Duration::from_millis(16),
            refresh_interval: Duration::from_millis(16),
            kind: FrameKind::Vsync,
        }
    }

    #[test]
    fn registered_slots_aggregate_only_while_their_window_is_alive() {
        let slot = Rc::new(WindowFrameSlot::new());
        assert_eq!(slot.demand(), FrameDemand::default());
        assert!(!slot.demand().needs_frame());
        slot.update_demand(|demand| demand.needs_paint = true);
        slot.set_demand(FrameDemand {
            style_animation: true,
            ..FrameDemand::default()
        });
        assert!(slot.demand().needs_frame());
        slot.set_demand(FrameDemand {
            scroll_animation: true,
            ..FrameDemand::default()
        });
        assert!(slot.demand().needs_frame());
        slot.set_cursor(PointerCursor::Text);
        assert_eq!(slot.cursor(), PointerCursor::Text);

        let link = WindowFrameContext::enter_standalone(|context| {
            assert!(context.is_current());
            assert!(context.pointer_position().is_none());
            assert_eq!(context.demand(), FrameDemand::default());
            {
                let temporary = Rc::new(WindowFrameSlot::new());
                temporary.set_demand(FrameDemand {
                    needs_paint: true,
                    ..FrameDemand::default()
                });
                context.register(&temporary);
                assert!(context.demand().needs_paint);
            }
            assert_eq!(context.demand(), FrameDemand::default());
            context.register(&slot);
            let other = Rc::new(WindowFrameSlot::new());
            other.set_demand(FrameDemand {
                needs_paint: true,
                ..FrameDemand::default()
            });
            context.register(&other);
            let demand = context.demand();
            assert!(demand.scroll_animation);
            assert!(demand.needs_paint);
            assert!(WindowFrameContext::current_paint().is_none());
            let seen = WindowFrameContext::with_frame_timing(timing(), || {
                WindowFrameContext::current_paint().map(|(current, frame)| {
                    assert!(current.is_current());
                    assert!(current.ptr_eq(context));
                    frame
                })
            });
            assert_eq!(seen, Some(timing()));
            assert!(WindowFrameContext::current_paint().is_none());
            assert_eq!(context.demand(), FrameDemand::default());
            let nested = WindowFrameContext::enter_standalone(|inner| {
                assert!(inner.is_current());
                assert!(!context.is_current());
                assert!(!inner.ptr_eq(context));
                inner.downgrade()
            });
            assert!(context.is_current());
            assert!(nested.upgrade().is_none());
            context.downgrade()
        });
        assert!(link.upgrade().is_none());
    }
}
