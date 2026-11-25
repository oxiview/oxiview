use super::*;
use objc2::{AnyThread, DefinedClass, define_class, msg_send, rc::Retained};
use objc2_foundation::NSSize;
use objc2_quartz_core::{CAMetalLayer, CATransaction};
use oxiview_base::NativeSurfaceKeepAlive;
use std::{num::NonZeroUsize, sync::mpsc, time::Duration};

struct TestLayer(Retained<CAMetalLayer>);

// SAFETY: This owner only transfers a retain on a standalone Metal layer.
// The tests never attach the layer to AppKit or mutate it outside a renderer.
unsafe impl Send for TestLayer {}
// SAFETY: Sharing this owner only keeps the retain alive. Test-layer callbacks
// use atomic state and any surface configuration is serialized by its lease.
unsafe impl Sync for TestLayer {}
impl NativeSurfaceKeepAlive for TestLayer {}

fn owned_handle(layer: Retained<CAMetalLayer>) -> Result<NativeSurfaceHandle, String> {
    let owner = Arc::new(TestLayer(layer));
    let address = NonZeroUsize::new(Retained::as_ptr(&owner.0).expose_provenance())
        .ok_or("null Metal test layer")?;
    // SAFETY: The owner retains the exposed standalone CAMetalLayer and
    // the tests use the renderer lease for all surface operations.
    Ok(unsafe { NativeSurfaceHandle::from_macos_metal_layer(address, owner) })
}

fn detached_layer() -> Retained<CAMetalLayer> {
    // A layer initialized outside AppKit would otherwise be retained by an
    // implicit transaction on the test thread, which has no run loop.
    let _initialization = LayerConfigurationTransaction::begin();
    CAMetalLayer::new()
}

define_class!(
    // SAFETY: CAMetalLayer supports off-main-thread configuration. The
    // subclass only observes the active transaction and forwards the setter.
    #[unsafe(super = CAMetalLayer)]
    #[ivars = AtomicBool]
    struct ConfigurationTestLayer;

    impl ConfigurationTestLayer {
        #[unsafe(method(setDrawableSize:))]
        fn set_drawable_size(&self, size: NSSize) {
            self.ivars()
                .store(CATransaction::disableActions(), Ordering::Release);
            // SAFETY: Forward the exact inherited CGSize setter to CAMetalLayer.
            unsafe {
                let _: () = msg_send![super(self), setDrawableSize: size];
            }
        }
    }
);

#[test]
fn window_thread_configures_the_metal_layer_in_an_explicit_transaction() -> Result<(), String> {
    objc2::rc::autoreleasepool(|_| {
        let layer: Retained<ConfigurationTestLayer> = {
            let _initialization = LayerConfigurationTransaction::begin();
            let layer = ConfigurationTestLayer::alloc().set_ivars(AtomicBool::new(false));
            // SAFETY: The new CAMetalLayer subclass uses its inherited initializer.
            unsafe { msg_send![super(layer), init] }
        };
        let observed = layer.ivars();
        let handle = owned_handle(Retained::into_super(layer.clone()))?;
        std::thread::scope(|scope| {
            scope
                .spawn(move || {
                    objc2::rc::autoreleasepool(|_| configure_on_worker(handle, observed))
                })
                .join()
                .map_err(|_| "configuration worker panicked".to_owned())?
        })
    })
}

fn configure_on_worker(handle: NativeSurfaceHandle, observed: &AtomicBool) -> Result<(), String> {
    let mut process = device::Process::new();
    process.ensure_device().map_err(|error| error.to_string())?;
    let lease = handle.try_acquire().ok_or("missing lease")?;
    let surface = create(&process.instance, &lease).map_err(|error| error.to_string())?;
    let gpu = process.gpu.as_ref().ok_or("missing GPU")?;
    for width in [80, 96] {
        observed.store(false, Ordering::Release);
        let previous_actions = CATransaction::disableActions();
        configure(&surface, &lease, gpu, PixelSize { width, height: 64 }, true)
            .map_err(|error| error.to_string())?;
        if !observed.load(Ordering::Acquire) {
            return Err("Metal layer setter ran outside the configuration transaction".to_owned());
        }
        if CATransaction::disableActions() != previous_actions {
            return Err("Metal layer configuration left a transaction open".to_owned());
        }
    }
    Ok(())
}

#[test]
fn last_renderer_releases_the_layer_with_a_pending_or_prepared_drawable()
-> Result<(), Box<dyn std::error::Error>> {
    let context = RenderContext {
        process: Arc::new(std::sync::Mutex::new(device::Process::new())),
    };
    for poll_acquisition in [false, true] {
        let (weak_layer, handle) = objc2::rc::autoreleasepool(|_| {
            let layer = detached_layer();
            let weak_layer = objc2::rc::Weak::from_retained(&layer);
            owned_handle(layer).map(|handle| (weak_layer, handle))
        })?;
        let first = context.create_surface(handle.clone())?;
        assert!(context.create_surface(handle.clone()).is_err());
        drop(first);

        let mut renderer = context.create_surface(handle.clone())?;
        renderer.configure(
            PixelSize {
                width: 64,
                height: 64,
            },
            true,
        )?;
        assert!(
            weak_layer
                .load()
                .is_some_and(|layer| layer.allowsNextDrawableTimeout())
        );
        let (ready, acquired) = mpsc::channel();
        assert!(
            renderer
                .prepare_frame(move || {
                    let _ = ready.send(());
                })?
                .is_pending()
        );
        acquired.recv_timeout(Duration::from_secs(5))?;
        assert!(
            renderer
                .acquisition
                .as_ref()
                .is_some_and(Acquisition::pending)
        );
        if poll_acquisition {
            assert!(renderer.prepare_frame(|| {})?.is_ready());
            assert!(matches!(
                renderer.prepared,
                Some(AcquiredTexture(Some(wgpu::CurrentSurfaceTexture::Success(
                    _
                ))))
            ));
        }
        let wgpu_surface = Arc::downgrade(&renderer.surface);
        handle.invalidate();
        drop(handle);
        assert!(weak_layer.load().is_some());
        drop(renderer);
        assert!(wgpu_surface.upgrade().is_none());
        assert!(weak_layer.load().is_none());
    }
    Ok(())
}

#[test]
fn lost_surface_recreation_keeps_the_same_lease_and_releases_the_old_surface()
-> Result<(), Box<dyn std::error::Error>> {
    objc2::rc::autoreleasepool(|_| {
        let context = RenderContext {
            process: Arc::new(std::sync::Mutex::new(device::Process::new())),
        };
        let handle = owned_handle(detached_layer())?;
        let mut renderer = context.create_surface(handle.clone())?;
        renderer.configure(
            PixelSize {
                width: 64,
                height: 64,
            },
            true,
        )?;
        let old_surface = Arc::downgrade(&renderer.surface);
        let mut scene = Scene::new();
        let root = scene.insert(None, 0, oxiview_scene::NodeKind::Opacity(1.0))?;
        renderer.prepared = Some(AcquiredTexture(Some(wgpu::CurrentSurfaceTexture::Lost)));
        renderer.render(&scene, root)?;
        assert!(old_surface.upgrade().is_none());
        assert!(context.create_surface(handle.clone()).is_err());
        handle.invalidate();
        drop(renderer);
        assert!(context.create_surface(handle).is_err());
        Ok(())
    })
}
