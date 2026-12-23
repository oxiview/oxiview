//! Main-thread HWND lifecycle. Construction is hidden until endpoint transfer.
//! Size notifications coalesce across reentrant DPI and resize callbacks.

mod geometry;
use crate::{
    desktop::Desktop,
    endpoint::{Endpoint, Main, Shared},
    input::Input,
    pixels::{self, Bitmap},
    pump::{self, Mailbox},
};
use oxiview_base::{Clock, NativeSurfaceHandle, NativeSurfaceKind};
use oxiview_platform::*;
use std::{
    cell::{Cell, RefCell},
    num::NonZeroUsize,
    ptr::null_mut,
    rc::Rc,
    sync::Arc,
    time::Duration,
};
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Pending,
    Showing,
    Open,
    Closed,
}

pub(crate) struct Native {
    pub(crate) hwnd: HWND,
    pub(crate) shared: Arc<Shared>,
    pub(crate) bitmap: RefCell<Option<Rc<Bitmap>>>,
    mailbox: Arc<Mailbox>,
    handle: NativeSurfaceHandle,
    input: Input,
    desktop: Desktop,
    stage: Cell<Stage>,
    scale: Cell<f64>,
    visible: Cell<bool>,
    resizing: Cell<bool>,
    pending: Cell<bool>,
    sequence: Cell<u64>,
    timeout: Duration,
}

impl Native {
    pub(crate) fn create(
        id: WindowId,
        attributes: WindowAttributes,
        mailbox: Arc<Mailbox>,
        clock: Arc<dyn Clock + Send + Sync>,
    ) -> Result<(Rc<Self>, CreatedWindow), Error> {
        if attributes.title.contains('\0')
            || attributes.resize_timeout.is_zero()
            || clock.now().checked_add(attributes.resize_timeout).is_none()
        {
            return Err(Error::InvalidWindowAttributes(
                "invalid title or timeout".into(),
            ));
        }
        let title: Vec<u16> = attributes.title.encode_utf16().chain([0]).collect();
        let module = pump::module()?;
        let instance =
            NonZeroUsize::new(module.expose_provenance()).ok_or_else(pump::last_error)?;
        // SAFETY: Both strings live through creation, the registered class has
        // a static procedure, and the hidden window has no external owner.
        let hwnd = unsafe {
            CreateWindowExW(
                0,
                pump::CLASS,
                title.as_ptr(),
                WS_OVERLAPPEDWINDOW,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                null_mut(),
                null_mut(),
                module,
                std::ptr::null(),
            )
        };
        let address = NonZeroUsize::new(hwnd.expose_provenance()).ok_or_else(pump::last_error)?;
        let scale = geometry::fit(hwnd, &attributes).inspect_err(|_| {
            // SAFETY: No handle or endpoint has been published.
            unsafe {
                DestroyWindow(hwnd);
            }
        })?;
        let notifier = mailbox.clone();
        let shared = Arc::new(Shared::new(id, clock, Arc::new(move || notifier.signal())));
        // SAFETY: The HWND and HINSTANCE are paired at creation. The owner
        // services mailbox calls throughout resize and teardown. Retirement
        // requires invalidation, lease release and endpoint detach.
        let handle = unsafe {
            NativeSurfaceHandle::from_native(
                NativeSurfaceKind::Win32Hwnd { instance },
                address,
                mailbox.clone(),
            )
        };
        let sender = shared.clone();
        let desktop = Desktop::new(hwnd, Arc::new(move |event| sender.emit(event, false)));
        let created = CreatedWindow {
            main: Box::new(Main(shared.clone())),
            endpoint: Box::new(Endpoint::new(
                shared.clone(),
                Some(handle.clone()),
                pump::capabilities(),
                desktop.preferences(),
            )),
        };
        Ok((
            Rc::new(Self {
                hwnd,
                shared,
                mailbox,
                handle,
                desktop,
                input: Input::default(),
                bitmap: RefCell::default(),
                stage: Cell::new(Stage::Pending),
                scale: Cell::new(scale),
                visible: Cell::new(false),
                resizing: Cell::new(false),
                pending: Cell::new(false),
                sequence: Cell::new(0),
                timeout: attributes.resize_timeout,
            }),
            created,
        ))
    }

    pub(crate) fn service(&self) -> bool {
        if self.stage.get() == Stage::Closed {
            return self.retirable();
        }
        'batch: for flush in self.shared.take_flushes() {
            for command in flush.commands {
                match command {
                    PlatformCommand::TextInput(snapshot) => {
                        self.input.publish(self.hwnd, snapshot, self.scale.get());
                    }
                    PlatformCommand::EditMenuState(_) => {}
                    PlatformCommand::SetPointerCursor(cursor) => {
                        self.input.cursor(self.hwnd, cursor);
                    }
                    PlatformCommand::Close => {
                        self.shared.close();
                        break 'batch;
                    }
                    other => self.desktop.command(other),
                }
            }
            if flush.input {
                self.input.complete(|event| self.shared.emit(event, true));
            }
        }
        if self.shared.closing() {
            self.stage.set(Stage::Closed);
            self.handle.invalidate();
            self.desktop.close();
            self.shared.destroy();
            // SAFETY: Hide immediately but preserve the HWND through all outstanding leases.
            unsafe {
                ShowWindow(self.hwnd, SW_HIDE);
            }
            return self.retirable();
        }
        if self.stage.get() == Stage::Pending {
            self.stage.set(Stage::Showing);
            // SAFETY: The endpoint has transferred. WM_SIZE during ShowWindow
            // is deferred until current geometry can be published once.
            unsafe {
                ShowWindow(self.hwnd, SW_SHOWNORMAL);
            }
            self.stage.set(Stage::Open);
            self.refresh_clock();
            self.resize();
        }
        false
    }

    pub(crate) fn current_size(&self) -> Result<PhysicalSize, Error> {
        geometry::size(self.hwnd)
    }

    fn retirable(&self) -> bool {
        self.shared.detached() && !self.handle.is_leased() && !self.resizing.get()
    }

    pub(crate) fn retire(&self) {
        // SAFETY: The registry no longer exposes this window, the owner
        // invalidated acquisition and observed both detach and lease release.
        if unsafe { DestroyWindow(self.hwnd) } == 0 {
            pump::fail(pump::last_error());
        }
    }

    fn visibility(&self, visible: bool) {
        if self.visible.replace(visible) != visible {
            self.shared.emit(
                WindowEvent::VisibilityChanged {
                    visible,
                    timestamp: self.shared.now(),
                },
                false,
            );
        }
    }
    fn refresh_clock(&self) {
        let (interval, anchor) = geometry::timing(self.hwnd, self.shared.now());
        self.shared.display(interval, anchor);
    }

    pub(crate) fn message(&self, msg: u32, w: usize, l: isize) -> Option<isize> {
        if msg == WM_CLOSE {
            self.input.route(WindowEvent::CloseRequested, |event| {
                self.shared.emit(event, true);
            });
            return Some(0);
        }
        if self.stage.get() == Stage::Closed {
            return None;
        }
        let scale = self.scale.get();
        let timestamp = self.shared.now();
        match msg {
            WM_ERASEBKGND => return Some(1),
            WM_PAINT => {
                let cached = self.bitmap.borrow().clone();
                if !pixels::paint(self.hwnd, cached) && self.stage.get() == Stage::Open {
                    self.shared.emit(WindowEvent::RedrawRequested, false);
                }
                return Some(0);
            }
            WM_ACTIVATE => self.input.route(
                WindowEvent::ActivationChanged {
                    active: w as u16 != WA_INACTIVE as u16,
                    timestamp,
                },
                |event| self.shared.emit(event, true),
            ),
            WM_SHOWWINDOW => self.visibility(w != 0),
            WM_DPICHANGED => {
                let next = f64::from(w as u16) / 96.0;
                if next > 0.0 && self.scale.replace(next) != next {
                    self.shared.emit(
                        WindowEvent::ScaleFactorChanged { scale_factor: next },
                        false,
                    );
                    let previous = self.resizing.replace(true);
                    if let Err(error) = geometry::suggested(self.hwnd, l) {
                        pump::fail(error);
                    }
                    self.resizing.set(previous);
                    self.input.reposition(self.hwnd, next);
                    self.refresh_clock();
                    self.resize();
                }
                return Some(0);
            }
            WM_ENTERSIZEMOVE | WM_DISPLAYCHANGE => self.refresh_clock(),
            WM_EXITSIZEMOVE => {
                self.refresh_clock();
                self.resize();
            }
            WM_SIZE => {
                // SAFETY: This callback belongs to the live HWND.
                self.visibility(
                    w != SIZE_MINIMIZED as usize && unsafe { IsWindowVisible(self.hwnd) } != 0,
                );
                self.resize();
                return Some(0);
            }
            _ => {
                if let Some(result) = self.desktop.handle(msg, w, l, scale) {
                    return Some(result);
                }
                return self
                    .input
                    .handle(self.hwnd, msg, w, l, scale, timestamp, |event| {
                        self.shared.emit(event, true);
                    });
            }
        }
        None
    }

    fn resize(&self) {
        if self.stage.get() != Stage::Open {
            return;
        }
        if self.resizing.replace(true) {
            self.pending.set(true);
            return;
        }
        loop {
            self.pending.set(false);
            if let Err(error) = self.transaction() {
                pump::fail(error);
                break;
            }
            if !self.pending.get() || self.shared.closing() {
                break;
            }
        }
        self.resizing.set(false);
        if self.shared.closing() {
            self.mailbox.signal();
        }
    }

    fn transaction(&self) -> Result<(), Error> {
        let size = geometry::size(self.hwnd)?;
        let sequence = self
            .sequence
            .get()
            .checked_add(1)
            .ok_or_else(|| Error::OperationFailed("resize identities exhausted".into()))?;
        self.sequence.set(sequence);
        let token = ResizeToken::new(self.shared.id, sequence);
        let deadline = self.shared.now().saturating_add(self.timeout);
        self.shared.resize(token, deadline, size, self.scale.get());
        loop {
            if !self.shared.waiting(token) {
                break;
            }
            if self.pending.get() {
                self.shared.expire(token);
                break;
            }
            let remaining = deadline.saturating_sub(self.shared.now());
            if remaining.is_zero() {
                if self.shared.expire(token) {
                    tracing::warn!(window=?self.shared.id,?token,timeout=?self.timeout,"Win32 resize timed out");
                }
                break;
            }
            // Recheck expiry after every owner call, even with a backlog of
            // operations for other windows. Never wait with a queued caller.
            if !self.mailbox.service_one() {
                self.mailbox.wait(Some(remaining))?;
            }
        }
        Ok(())
    }
}
