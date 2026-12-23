//! Standalone Metal layer fixture shared by native adapter tests. No AppKit window is created.
#![expect(
    unsafe_code,
    reason = "this fixture owns an unattached Metal layer through a native handle"
)]
use objc2::rc::Retained;
use objc2_quartz_core::{CAMetalLayer, CATransaction};
use oxiview_base::{NativeSurfaceHandle, NativeSurfaceKeepAlive, NativeSurfaceKind};
use std::{num::NonZeroUsize, sync::Arc};

struct TestLayer(Retained<CAMetalLayer>);

// SAFETY: This owner only transfers a retain on a standalone Metal layer.
// The tests never attach the layer to AppKit or mutate it outside a renderer.
unsafe impl Send for TestLayer {}
// SAFETY: Sharing this owner only keeps the retain alive. Test-layer callbacks
// use atomic state and any surface configuration is serialized by its lease.
unsafe impl Sync for TestLayer {}
impl NativeSurfaceKeepAlive for TestLayer {}

pub(super) fn owned_handle(layer: Retained<CAMetalLayer>) -> Result<NativeSurfaceHandle, String> {
    let owner = Arc::new(TestLayer(layer));
    let address = NonZeroUsize::new(Retained::as_ptr(&owner.0).expose_provenance())
        .ok_or("null Metal test layer")?;
    // SAFETY: The owner retains the exposed standalone CAMetalLayer and
    // the tests use the renderer lease for all surface operations.
    Ok(unsafe {
        NativeSurfaceHandle::from_native(NativeSurfaceKind::MacosMetalLayer, address, owner)
    })
}

pub(super) fn detached_layer() -> Retained<CAMetalLayer> {
    // A layer initialized outside AppKit would otherwise be retained by an
    // implicit transaction on the test thread, which has no run loop.
    CATransaction::begin();
    CATransaction::setDisableActions(true);
    let layer = CAMetalLayer::new();
    CATransaction::commit();
    layer
}
