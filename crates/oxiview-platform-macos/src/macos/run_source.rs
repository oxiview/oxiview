//! Registers the Core Foundation wake source on the main run loop. The source
//! can be signaled from any thread, and resize waits avoid recursive AppKit input.

use super::{boundary, failure, service};
use objc2_foundation::{MainThreadMarker, NSString, ns_string};
use oxiview_platform::Error;
use std::{ffi::c_void, sync::Arc, time::Duration};

// Core Foundation's source is explicitly registered in both the ordinary common
// modes and our resize-only mode. The latter services commands/display links
// without recursively dispatching AppKit input or committing its resize transaction.
#[repr(C)]
struct SourceContext {
    version: isize,
    info: *mut c_void,
    retain: Option<unsafe extern "C" fn(*const c_void) -> *const c_void>,
    release: Option<unsafe extern "C" fn(*const c_void)>,
    description: Option<unsafe extern "C" fn(*const c_void) -> *const c_void>,
    equal: Option<unsafe extern "C" fn(*const c_void, *const c_void) -> u8>,
    hash: Option<unsafe extern "C" fn(*const c_void) -> usize>,
    schedule: Option<unsafe extern "C" fn(*mut c_void, *mut c_void, *const c_void)>,
    cancel: Option<unsafe extern "C" fn(*mut c_void, *mut c_void, *const c_void)>,
    perform: Option<unsafe extern "C" fn(*mut c_void)>,
}
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRunLoopGetMain() -> *mut c_void;
    fn CFRunLoopSourceCreate(
        allocator: *const c_void,
        order: isize,
        context: *mut SourceContext,
    ) -> *mut c_void;
    fn CFRunLoopAddSource(runloop: *mut c_void, source: *mut c_void, mode: *const c_void);
    fn CFRunLoopSourceInvalidate(source: *mut c_void);
    fn CFRelease(object: *const c_void);
    fn CFRunLoopSourceSignal(source: *mut c_void);
    fn CFRunLoopWakeUp(runloop: *mut c_void);
    fn CFRunLoopRunInMode(mode: *const c_void, seconds: f64, once: u8) -> i32;
    static kCFRunLoopCommonModes: *const c_void;
}
/// # Safety
/// Called by Core Foundation on the registered main run loop; info is unused.
unsafe extern "C" fn perform(_: *mut c_void) {
    boundary(service);
}
pub(super) fn resize_mode() -> &'static NSString {
    ns_string!("oxiview.resize")
}
pub(super) struct RunSource(usize);
impl RunSource {
    pub(super) fn signal(&self) {
        // SAFETY: The source is retained and exposed with provenance at
        // construction. Both Core Foundation operations are thread-safe.
        unsafe {
            CFRunLoopSourceSignal(std::ptr::with_exposed_provenance_mut(self.0));
            CFRunLoopWakeUp(CFRunLoopGetMain());
        }
    }
}
impl Drop for RunSource {
    fn drop(&mut self) {
        // SAFETY: This is the last Arc owning the source's create retain. CF source
        // invalidation/removal and release are thread-safe; no context pointer is used.
        unsafe {
            let pointer = std::ptr::with_exposed_provenance_mut(self.0);
            CFRunLoopSourceInvalidate(pointer);
            CFRelease(pointer);
        }
    }
}
pub(super) fn source() -> Result<Arc<RunSource>, Error> {
    let mut context = SourceContext {
        version: 0,
        info: std::ptr::null_mut(),
        retain: None,
        release: None,
        description: None,
        equal: None,
        hash: None,
        schedule: None,
        cancel: None,
        perform: Some(perform),
    };
    // SAFETY: Exact CFRunLoopSourceContext ABI; callback has process lifetime and
    // no context pointer. CF copies the context. Main run loop and constant modes
    // live for the process lifetime. The shared Arc retains the source through all endpoint/control uses;
    // the callback only consults main-thread local state.
    unsafe {
        let source = CFRunLoopSourceCreate(std::ptr::null(), 0, &mut context);
        if source.is_null() {
            return Err(failure("run-loop source allocation failed"));
        }
        CFRunLoopAddSource(CFRunLoopGetMain(), source, kCFRunLoopCommonModes);
        CFRunLoopAddSource(
            CFRunLoopGetMain(),
            source,
            (resize_mode() as *const NSString).cast(),
        );
        Ok(Arc::new(RunSource(source.expose_provenance())))
    }
}

pub(super) fn wait_in_resize_mode(remaining: Duration, _mtm: MainThreadMarker) {
    // SAFETY: The marker proves main-thread access. The process-lifetime mode
    // string is toll-free bridged and keeps only the resize source and links active.
    unsafe {
        CFRunLoopRunInMode(
            (resize_mode() as *const NSString).cast(),
            remaining.as_secs_f64(),
            1,
        );
    }
}
