//! Main-thread work runs in both the application's normal modes and the synchronous resize wait.

use crate::Error;
use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2_foundation::{NSArray, NSString, ns_string};
use std::{
    cell::Cell,
    ffi::c_void,
    sync::{Arc, Mutex, mpsc},
    time::Duration,
};

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRunLoopGetMain() -> *mut c_void;
    fn CFRunLoopPerformBlock(run_loop: *mut c_void, modes: *const c_void, block: *mut c_void);
    fn CFRunLoopWakeUp(run_loop: *mut c_void);
    static kCFRunLoopCommonModes: *const NSString;
}

pub(super) fn schedule(work: impl FnOnce(MainThreadMarker) + Send + 'static) {
    if let Some(main) = MainThreadMarker::new() {
        work(main);
        return;
    }
    let work = Cell::new(Some(work));
    let block = RcBlock::new(move || {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            if let (Some(work), Some(main)) = (work.take(), MainThreadMarker::new()) {
                work(main);
            }
        }));
        if result.is_err() {
            std::process::abort();
        }
    });
    // SAFETY: The common mode is a process-lifetime CFString toll-free bridged
    // to NSString. CF copies the void block and retains its modes before return.
    // Only the main run loop invokes the block, serially, in one matching mode.
    unsafe {
        let modes = NSArray::from_slice(&[&*kCFRunLoopCommonModes, ns_string!("oxiview.resize")]);
        let main = CFRunLoopGetMain();
        CFRunLoopPerformBlock(
            main,
            (&*modes as *const NSArray<NSString>).cast(),
            RcBlock::as_ptr(&block).cast(),
        );
        CFRunLoopWakeUp(main);
    }
}

pub(super) fn call<T: Send + 'static>(
    work: impl FnOnce(MainThreadMarker) -> Result<T, Error> + Send + 'static,
) -> Result<T, Error> {
    if let Some(main) = MainThreadMarker::new() {
        return work(main);
    }
    let (tx, rx) = mpsc::channel();
    let pending = Arc::new(Mutex::new(Some(work)));
    let queued = pending.clone();
    schedule(move |main| {
        let work = queued.lock().ok().and_then(|mut slot| slot.take());
        if let Some(work) = work {
            let _ = tx.send(work(main));
        }
    });
    rx.recv_timeout(Duration::from_secs(2)).map_err(|_| {
        if let Ok(mut pending) = pending.lock() {
            pending.take();
        }
        Error::MainThreadUnavailable
    })?
}
