use super::*;
use objc2::{AnyThread, DefinedClass, define_class, msg_send, rc::Retained};
use objc2_foundation::NSSize;
use objc2_quartz_core::{CAMetalLayer, CATransaction};
use oxiview_base::{NativeFrameClaim, NativeFrameLease, NativeFrameSource, NativeSurfaceKeepAlive};
use std::{
    any::Any,
    num::NonZeroUsize,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU8, Ordering},
        mpsc,
    },
    task::Poll,
    time::Duration,
};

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

#[test]
fn synchronized_frame_source_prepares_leases_and_render_skips_foreign_targets()
-> Result<(), Box<dyn std::error::Error>> {
    let context = RenderContext {
        process: Arc::new(std::sync::Mutex::new(device::Process::new())),
    };
    let mut plain = context.create_surface(owned_handle(detached_layer())?)?;
    assert!(plain.frame_source.is_none());
    assert!(!plain.metal_drawables);
    assert_eq!(
        plain.prepare_frame_for(Duration::from_millis(1), || {})?,
        Poll::Ready(true)
    );
    drop(plain);

    let raw = owned_handle(detached_layer())?;
    let submitted = Arc::new(Mutex::new(Vec::new()));
    let order_held = Arc::new(AtomicBool::new(false));
    let scripted = Arc::new(ScriptedSource {
        step: AtomicU8::new(0),
        timestamps: Mutex::new(Vec::new()),
        submitted: Arc::clone(&submitted),
        order_handle: raw.clone(),
        order_held: Arc::clone(&order_held),
    });
    let source: Arc<dyn NativeFrameSource> = scripted.clone();
    let mut surface = context.create_surface(raw.with_frame_source(source))?;
    assert!(surface.metal_drawables);
    assert!(surface.frame_source.is_some());

    assert_lease_preparation_transitions(&mut surface)?;

    assert_eq!(claim(&mut surface, 15)?, Poll::Ready(true));
    let mut scene = Scene::new();
    let root = scene.insert(None, 0, oxiview_scene::NodeKind::Opacity(1.0))?;
    assert_eq!(surface.render(&scene, root)?, FrameOutcome::Skipped);
    assert!(surface.leased_frame.is_none());
    assert!(
        submitted
            .lock()
            .map_err(|_| "submission log poisoned")?
            .is_empty()
    );

    assert_eq!(claim(&mut surface, 16)?, Poll::Ready(true));
    assert!(surface.leased_frame.is_some());
    drop(surface);
    assert!(order_held.load(Ordering::Acquire));
    assert_eq!(
        scripted
            .timestamps
            .lock()
            .map_err(|_| "timestamp log poisoned")?
            .as_slice(),
        [
            Duration::from_millis(10),
            Duration::from_millis(11),
            Duration::from_millis(12),
            Duration::from_millis(13),
            Duration::from_millis(14),
            Duration::from_millis(15),
            Duration::from_millis(16),
        ]
    );
    Ok(())
}

fn claim(surface: &mut WindowSurface, millis: u64) -> Result<Poll<bool>, Error> {
    surface.prepare_frame_for(Duration::from_millis(millis), || {})
}

struct ScriptedSource {
    step: AtomicU8,
    timestamps: Mutex<Vec<Duration>>,
    submitted: Arc<Mutex<Vec<&'static str>>>,
    order_handle: NativeSurfaceHandle,
    order_held: Arc<AtomicBool>,
}

impl NativeFrameSource for ScriptedSource {
    fn take_frame(&self, timestamp: Duration) -> NativeFrameClaim {
        if let Ok(mut timestamps) = self.timestamps.lock() {
            timestamps.push(timestamp);
        }
        let step = self.step.fetch_add(1, Ordering::AcqRel);
        let probe = |name, open| {
            NativeFrameClaim::Lease(Box::new(ProbeLease {
                name,
                open,
                token: u64::from(step),
                submitted: Arc::clone(&self.submitted),
            }))
        };
        match step {
            0 => probe("stop", true),
            1 => probe("configure", true),
            2 => probe("expired", false),
            3 => NativeFrameClaim::Skipped,
            4 => NativeFrameClaim::Fallback,
            5 => probe("render", true),
            _ => NativeFrameClaim::Lease(Box::new(OrderLease {
                handle: self.order_handle.clone(),
                held: Arc::clone(&self.order_held),
                token: 9,
            })),
        }
    }
}

struct ProbeLease {
    name: &'static str,
    open: bool,
    token: u64,
    submitted: Arc<Mutex<Vec<&'static str>>>,
}

impl NativeFrameLease for ProbeLease {
    fn resource(&self) -> &dyn Any {
        &self.token
    }

    fn can_submit(&self) -> bool {
        self.open
    }

    fn submit(self: Box<Self>, present: &mut dyn FnMut(&dyn Any) -> bool) -> bool {
        if let Ok(mut submitted) = self.submitted.lock() {
            submitted.push(self.name);
        }
        self.open && present(&self.token)
    }
}

struct OrderLease {
    handle: NativeSurfaceHandle,
    held: Arc<AtomicBool>,
    token: u64,
}

impl NativeFrameLease for OrderLease {
    fn resource(&self) -> &dyn Any {
        &self.token
    }

    fn can_submit(&self) -> bool {
        true
    }

    fn submit(self: Box<Self>, present: &mut dyn FnMut(&dyn Any) -> bool) -> bool {
        present(&self.token)
    }
}

impl Drop for OrderLease {
    fn drop(&mut self) {
        // The exclusive surface lease is still held while this frame drops.
        self.held
            .store(self.handle.try_acquire().is_none(), Ordering::Release);
    }
}

fn assert_lease_preparation_transitions(surface: &mut WindowSurface) -> Result<(), Error> {
    assert_eq!(claim(surface, 10)?, Poll::Ready(true));
    assert!(surface.leased_frame.is_some());
    surface.stop_preparation();
    assert!(surface.leased_frame.is_none());

    assert_eq!(claim(surface, 11)?, Poll::Ready(true));
    surface.configure(
        PixelSize {
            width: 0,
            height: 0,
        },
        false,
    )?;
    assert!(surface.leased_frame.is_none());
    assert!(surface.configuration.is_none());

    surface.configure(
        PixelSize {
            width: 32,
            height: 24,
        },
        true,
    )?;
    assert!(surface.configuration.is_some());
    assert_eq!(claim(surface, 12)?, Poll::Ready(false));
    assert!(surface.leased_frame.is_none());
    assert_eq!(claim(surface, 13)?, Poll::Ready(false));
    assert_eq!(claim(surface, 14)?, Poll::Ready(true));
    assert!(surface.leased_frame.is_none());
    assert!(surface.acquisition.is_none());
    assert!(surface.prepared.is_none());

    Ok(())
}
