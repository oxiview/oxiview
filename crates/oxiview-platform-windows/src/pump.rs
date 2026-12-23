//! The HWND owner dispatches system messages and creates windows. Thread-local
//! lookups clone the Rc before Win32 calls, which may synchronously reenter Rust.

mod mailbox;
pub(crate) use mailbox::Mailbox;

use crate::{desktop, native::Native};
use oxiview_base::Clock;
use oxiview_platform::*;
use std::{
    cell::{Cell, RefCell},
    panic::{AssertUnwindSafe, catch_unwind},
    ptr::null_mut,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::{
        Foundation::{ERROR_CLASS_ALREADY_EXISTS, GetLastError, HWND},
        System::{LibraryLoader::GetModuleHandleW, Threading::GetCurrentThreadId},
        UI::{HiDpi::*, WindowsAndMessaging::*},
    },
    core::w,
};

/// Native Win32 event loop. Call `Platform::run` on the process main thread.
#[derive(Default)]
pub struct WindowsPlatform;

static MAIN: AtomicU32 = AtomicU32::new(0);

// SAFETY: The native executable's CRT runs this C initializer on its startup
// thread before main. It uses only an atomic store and a kernel32 leaf call.
#[used]
#[unsafe(link_section = ".CRT$XCU")]
static RECORD_MAIN: extern "C" fn() = {
    extern "C" fn record() {
        // SAFETY: Thread identity requires no initialized Rust runtime.
        MAIN.store(unsafe { GetCurrentThreadId() }, Ordering::Release);
    }
    record
};

struct Epoch(Instant);
impl Clock for Epoch {
    fn now(&self) -> Duration {
        self.0.elapsed()
    }
}

struct Loop {
    clock: Arc<Epoch>,
    dispatch: EventLoopQueue,
    mailbox: Arc<Mailbox>,
    sink: HWND,
    windows: RefCell<Vec<Rc<Native>>>,
    next_id: Cell<u64>,
    busy: Cell<bool>,
    error: RefCell<Option<Error>>,
}

thread_local! {
    static ACTIVE:RefCell<Option<Rc<Loop>>>=const{RefCell::new(None)};
}

fn active() -> Option<Rc<Loop>> {
    ACTIVE.with_borrow(Clone::clone)
}

pub(crate) fn find(hwnd: HWND) -> Option<Rc<Native>> {
    active()?
        .windows
        .borrow()
        .iter()
        .find(|win| win.hwnd == hwnd)
        .cloned()
}

pub(crate) fn fail(error: Error) {
    if let Some(state) = active() {
        state.error.borrow_mut().get_or_insert(error);
        state.mailbox.signal();
    }
}

pub(crate) fn last_error() -> Error {
    Error::OperationFailed(std::io::Error::last_os_error().to_string())
}

pub(crate) fn capabilities() -> Capabilities {
    use SystemPreference::*;
    Capabilities {
        native_surface: true,
        native_child_views: false,
        underlay_surface: false,
        frame_policies: vec![
            FramePolicyKind::OnDemand,
            FramePolicyKind::ContinuousWindow,
            FramePolicyKind::ContinuousLayer,
        ],
        system_preferences: vec![
            Appearance,
            AccentColor,
            IncreasedContrast,
            ReducedMotion,
            TextScale,
        ],
        desktop: desktop::capabilities(),
    }
}

struct Context<'a>(&'a Loop);

impl EventLoopContext for Context<'_> {
    fn capabilities(&self) -> Capabilities {
        capabilities()
    }
    fn dispatcher(&self) -> Result<EventLoopDispatcher, Error> {
        Ok(self.0.dispatch.dispatcher())
    }
    fn create_window(&mut self, attributes: WindowAttributes) -> Result<CreatedWindow, Error> {
        if !self.0.dispatch.is_open() {
            return Err(Error::OperationFailed("event loop exiting".into()));
        }
        let id = self.0.next_id.get();
        self.0.next_id.set(
            id.checked_add(1)
                .ok_or_else(|| Error::OperationFailed("window identities exhausted".into()))?,
        );
        let (window, created) = Native::create(
            WindowId::new(id),
            attributes,
            self.0.mailbox.clone(),
            self.0.clock.clone(),
        )?;
        self.0.windows.borrow_mut().push(window);
        Ok(created)
    }
    fn request_exit(&mut self) -> Result<(), Error> {
        self.0.dispatch.close();
        for window in self.0.windows.borrow().iter() {
            window.shared.close();
        }
        Ok(())
    }
}

impl Loop {
    fn service(&self) {
        self.mailbox.service();
        if self.busy.replace(true) {
            return;
        }
        let serviced = catch_unwind(AssertUnwindSafe(|| self.service_batch()));
        self.busy.set(false);
        if serviced.is_err() {
            fail(Error::OperationFailed(
                "Win32 event service panicked".into(),
            ));
            let _ = Context(self).request_exit();
        }
    }

    fn service_batch(&self) {
        if self.error.borrow().is_some() {
            let _ = Context(self).request_exit();
        }
        for job in self.dispatch.take_pending() {
            if !self.dispatch.is_open() {
                break;
            }
            if catch_unwind(AssertUnwindSafe(|| job(&mut Context(self)))).is_err() {
                fail(Error::OperationFailed(
                    "main thread dispatch panicked".into(),
                ));
                let _ = Context(self).request_exit();
                break;
            }
        }
        let windows = self.windows.borrow().clone();
        for win in windows {
            if win.service() {
                self.windows.borrow_mut().retain(|w| w.hwnd != win.hwnd);
                win.retire();
            }
        }
    }

    fn drive(&self) {
        loop {
            self.service();
            if self.windows.borrow().is_empty() && self.dispatch.close_if_idle() {
                break;
            }
            let mut msg = MSG::default();
            // SAFETY: The message storage is writable and dispatched on its owning thread.
            if unsafe { PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) } != 0 {
                if msg.message == WM_QUIT {
                    let _ = Context(self).request_exit();
                    continue;
                }
                // SAFETY: The message came directly from this thread's queue.
                unsafe {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            } else if let Err(error) = self.mailbox.wait(None) {
                fail(error);
            }
        }
    }
}

/// # Safety
/// Called by User32 on the HWND thread with the original message arguments.
/// Pointer payloads are valid for their message until this callback returns.
unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, w: usize, l: isize) -> isize {
    let result = catch_unwind(AssertUnwindSafe(|| {
        if msg == mailbox::WORK
            && let Some(state) = active()
            && state.sink == hwnd
        {
            state.mailbox.received();
            state.service();
            return 0;
        }
        if let Some(win) = find(hwnd)
            && let Some(reply) = win.message(msg, w, l)
        {
            return reply;
        }
        // SAFETY: Forward the original arguments from the OS on this HWND's thread.
        unsafe { DefWindowProcW(hwnd, msg, w, l) }
    }));
    match result {
        Ok(reply) => reply,
        Err(_) => {
            if catch_unwind(|| fail(Error::OperationFailed("Win32 callback panicked".into())))
                .is_err()
            {
                std::process::abort();
            }
            0
        }
    }
}

pub(crate) const CLASS: *const u16 = w!("oxiview.NativeWindow");
pub(crate) fn module() -> Result<*mut std::ffi::c_void, Error> {
    // SAFETY: Null selects the running executable and returns a borrowed module.
    let instance = unsafe { GetModuleHandleW(std::ptr::null()) };
    if instance.is_null() {
        return Err(last_error());
    }
    Ok(instance)
}

struct DpiGuard(DPI_AWARENESS_CONTEXT);
impl DpiGuard {
    fn enter() -> Result<Self, Error> {
        // SAFETY: Change only this thread's DPI mode. The previous context is
        // restored after destroying every HWND, including the dispatch sink.
        let old =
            unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        if old.is_null() {
            return Err(last_error());
        }
        Ok(Self(old))
    }
}
impl Drop for DpiGuard {
    fn drop(&mut self) {
        // SAFETY: Restore the exact context previously returned on this thread.
        unsafe {
            SetThreadDpiAwarenessContext(self.0);
        }
    }
}

fn create_sink() -> Result<HWND, Error> {
    let instance = module()?;
    let class = WNDCLASSW {
        lpfnWndProc: Some(procedure),
        hInstance: instance,
        lpszClassName: CLASS,
        ..Default::default()
    };
    // SAFETY: Static class name, permanent callback and executable module.
    if unsafe { RegisterClassW(&class) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS } {
        return Err(last_error());
    }
    // SAFETY: A message-only window with no creation payload or menu.
    let sink = unsafe {
        CreateWindowExW(
            0,
            CLASS,
            CLASS,
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            null_mut(),
            instance,
            std::ptr::null(),
        )
    };
    if sink.is_null() {
        return Err(last_error());
    }
    Ok(sink)
}

impl Platform for WindowsPlatform {
    fn run(
        self,
        initialize: impl FnOnce(&mut dyn EventLoopContext) -> Result<(), Error>,
    ) -> Result<(), Error> {
        // Keep the CRT registration reachable through final executable linking.
        std::hint::black_box(&RECORD_MAIN);
        // SAFETY: Thread identity is a value, not an owned handle.
        if unsafe { GetCurrentThreadId() } != MAIN.load(Ordering::Acquire) {
            return Err(Error::MainThreadRequired);
        }
        if active().is_some() {
            return Err(Error::OperationFailed(
                "Win32 event loop already running".into(),
            ));
        }
        let _dpi = DpiGuard::enter()?;
        let sink = create_sink()?;
        let mailbox = Mailbox::new(sink).inspect_err(|_| {
            // SAFETY: The owner has not published this window yet.
            unsafe {
                DestroyWindow(sink);
            }
        })?;
        let mailbox = Arc::new(mailbox);
        let notify = mailbox.clone();
        let state = Rc::new(Loop {
            dispatch: EventLoopQueue::new(move || notify.signal()),
            clock: Arc::new(Epoch(Instant::now())),
            mailbox,
            sink,
            windows: RefCell::default(),
            next_id: Cell::new(1),
            busy: Cell::new(true),
            error: RefCell::default(),
        });
        ACTIVE.set(Some(state.clone()));
        let init = catch_unwind(AssertUnwindSafe(|| initialize(&mut Context(&state))))
            .unwrap_or_else(|_| {
                Err(Error::OperationFailed(
                    "Win32 initialization panicked".into(),
                ))
            });
        if let Err(error) = init {
            fail(error);
        }
        state.busy.set(false);
        state.drive();
        state.mailbox.disconnect();
        ACTIVE.set(None);
        // SAFETY: The main thread has retired all endpoints and disabled posting.
        unsafe {
            DestroyWindow(sink);
        }
        state.error.take().map_or(Ok(()), Err)
    }
}
