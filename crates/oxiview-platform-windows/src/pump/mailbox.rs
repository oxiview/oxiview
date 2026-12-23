//! Native owner callbacks are separate from user dispatch. The auto-reset event
//! also wakes a resize wait that cannot dispatch arbitrary posted messages.

use oxiview_base::NativeSurfaceKeepAlive;
use oxiview_platform::Error;
use std::{
    collections::VecDeque,
    panic::{AssertUnwindSafe, catch_unwind},
    ptr::null,
    sync::{Mutex, mpsc},
    time::Duration,
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HWND, WAIT_FAILED},
    System::Threading::{CreateEventW, GetCurrentThreadId, SetEvent},
    UI::WindowsAndMessaging::*,
};

pub(super) const WORK: u32 = WM_APP + 1;
type Job = Box<dyn FnOnce() + Send>;

struct Pending {
    sink: usize,
    posted: bool,
    jobs: VecDeque<Job>,
}

pub(crate) struct Mailbox {
    owner: u32,
    event: usize,
    pending: Mutex<Pending>,
}

impl Mailbox {
    pub(super) fn new(sink: HWND) -> Result<Self, Error> {
        // SAFETY: Unnamed auto-reset event with default security, owned until Drop.
        let event = unsafe { CreateEventW(null(), 0, 0, null()) };
        if event.is_null() {
            return Err(super::last_error());
        }
        Ok(Self {
            // SAFETY: No arguments or resources involved.
            owner: unsafe { GetCurrentThreadId() },
            event: event as usize,
            pending: Mutex::new(Pending {
                sink: sink as usize,
                posted: false,
                jobs: VecDeque::new(),
            }),
        })
    }

    pub(super) fn disconnect(&self) {
        let mut pending = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        pending.sink = 0;
        let jobs = std::mem::take(&mut pending.jobs);
        drop(pending);
        drop(jobs);
    }

    pub(crate) fn signal(&self) {
        let mut pending = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        if pending.sink == 0 {
            return;
        }
        // SAFETY: Disconnect serializes HWND retirement with posting. The message
        // has no pointers. The event remains live through all concurrent callers.
        unsafe {
            SetEvent(self.event as _);
            if !pending.posted {
                pending.posted = PostMessageW(pending.sink as HWND, WORK, 0, 0) != 0;
            }
        }
    }

    pub(super) fn received(&self) {
        self.pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .posted = false;
    }

    pub(crate) fn service_one(&self) -> bool {
        let job = self
            .pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .jobs
            .pop_front();
        if let Some(job) = job {
            job();
            return true;
        }
        false
    }

    pub(crate) fn service(&self) {
        let jobs = std::mem::take(&mut self.pending.lock().unwrap_or_else(|e| e.into_inner()).jobs);
        for job in jobs {
            job();
        }
    }

    pub(crate) fn wait(&self, timeout: Option<Duration>) -> Result<(), Error> {
        let event = self.event as _;
        let mask = if timeout.is_some() {
            QS_SENDMESSAGE
        } else {
            QS_ALLINPUT
        };
        let millis = timeout.map_or(u32::MAX, |d| {
            d.as_nanos()
                .div_ceil(1_000_000)
                .min(u128::from(u32::MAX - 1)) as u32
        });
        // SAFETY: One live event handle, retained across the non-alertable wait.
        if unsafe { MsgWaitForMultipleObjectsEx(1, &event, millis, mask, MWMO_INPUTAVAILABLE) }
            == WAIT_FAILED
        {
            return Err(super::last_error());
        }
        if timeout.is_some() {
            // SAFETY: Peek services synchronous DXGI messages without consuming
            // posted input or dispatching a second application operation.
            unsafe {
                PeekMessageW(
                    &mut MSG::default(),
                    std::ptr::null_mut(),
                    0,
                    0,
                    PM_NOREMOVE | PM_QS_SENDMESSAGE,
                );
            }
        }
        Ok(())
    }
}

impl NativeSurfaceKeepAlive for Mailbox {
    fn on_owner_thread(&self, operation: Job) -> bool {
        // SAFETY: Current thread identity is a scalar and owns no resources.
        if unsafe { GetCurrentThreadId() } == self.owner {
            return catch_unwind(AssertUnwindSafe(operation)).is_ok();
        }
        let (tx, rx) = mpsc::channel();
        {
            let mut pending = self.pending.lock().unwrap_or_else(|e| e.into_inner());
            if pending.sink == 0 {
                return false;
            }
            pending.jobs.push_back(Box::new(move || {
                let result = catch_unwind(AssertUnwindSafe(operation));
                let _ = tx.send(result.is_ok());
            }));
        }
        self.signal();
        rx.recv().unwrap_or(false)
    }
    fn lease_released(&self) {
        self.signal();
    }
}

impl Drop for Mailbox {
    fn drop(&mut self) {
        // SAFETY: The last reference drops after all waits and signals.
        unsafe {
            CloseHandle(self.event as _);
        }
    }
}
