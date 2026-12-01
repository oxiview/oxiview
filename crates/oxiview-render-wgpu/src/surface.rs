//! Manages native surface acquisition and presentation. Surface access is bounded by the active
//! frame lease.

use crate::{Error, PixelSize, RenderContext, acquisition::Acquisition, device};
use oxiview_base::{
    NativeFrameClaim, NativeFrameLease, NativeFrameSource, NativeSurfaceHandle, NativeSurfaceKind,
    NativeSurfaceLease,
};
use oxiview_scene::{NodeId, Scene};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::{mem::ManuallyDrop, ops::Deref, task::Poll, time::Duration};

/// Result of a synchronous window-thread presentation attempt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameOutcome {
    /// GPU work was submitted and presentation requested.
    Presented,
    /// Either physical dimension is zero.
    Suspended,
    /// Acquisition timed out or the window is occluded; request a later frame.
    Skipped,
}

/// Result of preparing the encoded native presentation.
#[cfg(target_os = "macos")]
pub(crate) enum MetalFrameOutcome<'a> {
    /// The encoded final command for this exact resource.
    Ready(crate::metal_output::MetalPresentation<'a>),
    /// A stale opportunity, suspended surface, or incompatible resource.
    Skipped,
    /// The caller must release the old drawable and reconfigure before retrying.
    Reconfigure,
}

/// A per-window surface sharing the process-wide instance, adapter, and device.
///
/// Create, configure, paint and present on the window thread. Ordinary
/// frames may acquire one texture on a worker after their display opportunity.
/// Resize retires an older acquisition before wgpu reconfiguration and paints
/// synchronously inside the native resize transaction. The platform manages
/// presentsWithTransaction and its bounded resize acknowledgement wait.
pub struct WindowSurface {
    // Field order drops an unsubmitted native frame, joins the worker, and
    // releases pending textures and the wgpu surface before the lease lets
    // another renderer use the layer.
    leased_frame: Option<Box<dyn NativeFrameLease>>,
    acquisition: Option<Acquisition<AcquiredTexture>>,
    prepared: Option<AcquiredTexture>,
    surface: Arc<NativeSurface>,
    configuration: Option<Configuration>,
    context: RenderContext,
    size: PixelSize,
    display_sync: bool,
    #[cfg(target_os = "macos")]
    metal_drawables: bool,
    frame_source: Option<Arc<dyn NativeFrameSource>>,
    lease: NativeSurfaceLease,
}

fn with_surface_pool<T>(operation: impl FnOnce() -> T) -> T {
    #[cfg(target_os = "macos")]
    {
        objc2::rc::autoreleasepool(|_| operation())
    }
    #[cfg(not(target_os = "macos"))]
    {
        operation()
    }
}

struct NativeSurface(ManuallyDrop<wgpu::Surface<'static>>);

impl Deref for NativeSurface {
    type Target = wgpu::Surface<'static>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl Drop for NativeSurface {
    fn drop(&mut self) {
        with_surface_pool(|| {
            // SAFETY: The native surface stays initialized until this sole
            // destructor runs. It may still own a texture after device loss.
            unsafe { ManuallyDrop::drop(&mut self.0) };
        });
    }
}

struct AcquiredTexture(Option<wgpu::CurrentSurfaceTexture>);

impl AcquiredTexture {
    fn take(mut self) -> Option<wgpu::CurrentSurfaceTexture> {
        self.0.take()
    }
}

impl Drop for AcquiredTexture {
    fn drop(&mut self) {
        // A discarded Metal drawable can autorelease its layer. The result
        // may be discarded on either Rust thread, which has no AppKit pool.
        if let Some(texture) = self.0.take() {
            with_surface_pool(|| drop(texture));
        }
    }
}

struct Configuration {
    generation: Arc<AtomicBool>,
    device: wgpu::Device,
    #[cfg(target_os = "macos")]
    format: wgpu::TextureFormat,
}

// wgpu configures CAMetalLayer properties on the window thread. That thread
// has no Core Animation run loop to commit an implicit colorspace or size change.
#[cfg(target_os = "macos")]
struct LayerConfigurationTransaction;

#[cfg(target_os = "macos")]
impl LayerConfigurationTransaction {
    fn begin() -> Self {
        objc2_quartz_core::CATransaction::begin();
        objc2_quartz_core::CATransaction::setDisableActions(true);
        Self
    }
}

#[cfg(target_os = "macos")]
impl Drop for LayerConfigurationTransaction {
    fn drop(&mut self) {
        objc2_quartz_core::CATransaction::commit();
    }
}

pub(crate) fn validate_kind(kind: NativeSurfaceKind, metal: bool) -> Result<(), Error> {
    match kind {
        NativeSurfaceKind::MacosMetalLayer if metal => Ok(()),
        _ => Err(Error::UnsupportedSurface),
    }
}

fn create(instance: &wgpu::Instance, lease: &NativeSurfaceLease) -> Result<NativeSurface, Error> {
    #[cfg(target_os = "macos")]
    {
        let handle = lease.handle();
        let pointer = std::ptr::with_exposed_provenance_mut(handle.address().get());
        // SAFETY: This is the live CAMetalLayer with exposed provenance from
        // the producing adapter. The lease outlives this surface and all its
        // acquisition work, including across platform invalidation.
        unsafe {
            instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::CoreAnimationLayer(pointer))
        }
        .map(|surface| NativeSurface(ManuallyDrop::new(surface)))
        .map_err(|e| Error::Surface(e.to_string()))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (instance, lease);
        Err(Error::UnsupportedSurface)
    }
}

/// Returns false for suspension; no zero-sized configuration reaches wgpu.
pub(crate) fn validate_size(size: PixelSize, limit: u32) -> Result<bool, Error> {
    if size.width == 0 || size.height == 0 {
        return Ok(false);
    }
    if size.width > limit || size.height > limit {
        return Err(Error::InvalidSize(size));
    }
    Ok(true)
}

impl WindowSurface {
    pub(crate) fn new(context: RenderContext, handle: NativeSurfaceHandle) -> Result<Self, Error> {
        validate_kind(handle.kind(), cfg!(target_os = "macos"))?;
        let frame_source = handle.frame_source().cloned();
        let lease = handle
            .try_acquire()
            .ok_or_else(|| Error::Surface("native surface is closed or already in use".into()))?;
        let surface = {
            let process = context
                .process
                .lock()
                .map_err(|e| Error::DeviceLost(e.to_string()))?;
            create(&process.instance, &lease)?
        };
        Ok(Self {
            leased_frame: None,
            acquisition: None,
            prepared: None,
            surface: Arc::new(surface),
            configuration: None,
            context,
            size: PixelSize {
                width: 0,
                height: 0,
            },
            display_sync: false,
            #[cfg(target_os = "macos")]
            metal_drawables: frame_source.is_some(),
            frame_source,
            lease,
        })
    }

    /// Sets physical dimensions on the window thread; either zero suspends.
    /// Invalid dimensions leave the previous size intact. GPU loss is recoverable
    /// through the shared context; the next use configures the replacement device.
    ///
    /// # Errors
    /// Returns an error for unsupported physical dimensions, a surface configuration failure,
    /// or device loss.
    pub fn configure(&mut self, size: PixelSize, display_sync: bool) -> Result<(), Error> {
        self.leased_frame = None;
        if size.width == 0 || size.height == 0 || !self.lease.handle().is_valid() {
            self.stop_preparation();
            self.size = size;
            self.configuration = None;
            return Ok(());
        }
        // wgpu requires all old surface textures to be released before
        // reconfiguration. Join outside the shared device lock. Metal's
        // acquisition timeout also applies when the old window is occluded.
        self.prepared.take();
        self.acquisition.take();
        let mut process = self
            .context
            .process
            .lock()
            .map_err(|e| Error::DeviceLost(e.to_string()))?;
        process.ensure_device()?;
        let gpu = process
            .gpu
            .as_mut()
            .ok_or_else(|| Error::DeviceLost("device unavailable".into()))?;
        let config = configure(&self.surface, &self.lease, gpu, size, display_sync)?;
        #[cfg(target_os = "macos")]
        if self.metal_drawables || self.frame_source.is_some() {
            gpu.metal_blitter.warm_up(&gpu.device, config.format)?;
        }
        self.configuration = Some(config);
        self.display_sync = display_sync;
        self.size = size;
        Ok(())
    }

    /// Encodes the final output command for the exact platform drawable.
    /// The caller presents it only through the platform's submission guard.
    #[cfg(target_os = "macos")]
    fn render_metal(
        &self,
        scene: &Scene,
        root: NodeId,
        resource: &dyn std::any::Any,
        can_submit: impl Fn() -> bool,
        observer: Option<&crate::metal_output::MetalRenderObserver>,
    ) -> Result<MetalFrameOutcome<'_>, Error> {
        objc2::rc::autoreleasepool(|_| {
            let checks = crate::metal_output::FrameChecks {
                can_submit: &can_submit,
                observer,
            };
            self.render_metal_frame(scene, root, resource, &checks)
        })
    }

    #[cfg(target_os = "macos")]
    fn render_metal_frame(
        &self,
        scene: &Scene,
        root: NodeId,
        resource: &dyn std::any::Any,
        checks: &crate::metal_output::FrameChecks<'_>,
    ) -> Result<MetalFrameOutcome<'_>, Error> {
        use crate::metal_output::{MetalPresentation, MetalRenderEvent, Target, drawable_resource};

        if !self.lease.handle().is_valid()
            || self.size.width == 0
            || self.size.height == 0
            || !(checks.can_submit)()
        {
            return Ok(MetalFrameOutcome::Skipped);
        }
        let Some(drawable) = drawable_resource(resource) else {
            return Ok(MetalFrameOutcome::Skipped);
        };
        let mut process = self
            .context
            .process
            .lock()
            .map_err(|e| Error::DeviceLost(e.to_string()))?;
        let (Some(gpu), Some(config)) = (process.gpu.as_mut(), self.configuration.as_ref()) else {
            return Ok(MetalFrameOutcome::Reconfigure);
        };
        if gpu.lost.load(Ordering::Acquire) || !Arc::ptr_eq(&config.generation, &gpu.lost) {
            return Ok(MetalFrameOutcome::Reconfigure);
        }
        if !(checks.can_submit)() {
            return Ok(MetalFrameOutcome::Skipped);
        }
        let Some(mut target) = Target::new(drawable, &gpu.device, self.size, config.format)? else {
            return Ok(MetalFrameOutcome::Skipped);
        };
        let encoded = scene
            .encode(root)
            .map_err(|e| Error::SceneEncoding(e.to_string()))?;
        if let Some(observe) = checks.observer {
            observe(MetalRenderEvent::SceneEncoded);
        }
        if let Err(error) = gpu.render_metal(&encoded, self.size, &mut target, checks) {
            if matches!(error, Error::DeviceLost(_)) {
                tracing::warn!(%error, "reconfiguring native drawable surface after device loss");
                process.lose_device();
                return Ok(MetalFrameOutcome::Reconfigure);
            }
            return Err(error);
        }
        let Some(command) = target.command else {
            return Ok(MetalFrameOutcome::Skipped);
        };
        Ok(MetalFrameOutcome::Ready(MetalPresentation::new(
            process,
            command,
            drawable,
            checks.observer,
        )))
    }

    /// Requests one actual surface texture for an ordinary frame. The
    /// window thread can dispatch input while Metal waits for a free drawable.
    /// The callback runs after the acquisition result is available. Synchronous
    /// resize and recovery retain their direct path.
    ///
    /// # Errors
    /// Returns an error if the acquisition worker cannot start or fails to deliver a surface
    /// result.
    pub fn prepare_frame(
        &mut self,
        notify: impl FnOnce() + Send + 'static,
    ) -> Result<Poll<()>, Error> {
        if !self.lease.handle().is_valid() {
            self.stop_preparation();
            return Ok(Poll::Ready(()));
        }
        if self.prepared.is_some() {
            return Ok(Poll::Ready(()));
        }
        if let Some(worker) = &mut self.acquisition
            && worker.pending()
        {
            return match worker.poll()? {
                Poll::Ready(acquired) => {
                    self.prepared = Some(acquired);
                    Ok(Poll::Ready(()))
                }
                Poll::Pending => Ok(Poll::Pending),
            };
        }
        let Some(config) = &self.configuration else {
            return Ok(Poll::Ready(()));
        };
        if config.generation.load(Ordering::Acquire) {
            return Ok(Poll::Ready(()));
        }
        let surface = Arc::clone(&self.surface);
        let device = config.device.clone();
        let lost = Arc::clone(&config.generation);
        let worker = match &mut self.acquisition {
            Some(worker) => worker,
            slot @ None => slot.insert(Acquisition::new()?),
        };
        worker.start(
            move || {
                let _span = tracing::trace_span!("render.acquire_drawable").entered();
                with_surface_pool(|| {
                    device::scoped(&device, &lost, || {
                        AcquiredTexture(Some(surface.get_current_texture()))
                    })
                })
            },
            notify,
        )?;
        Ok(Poll::Pending)
    }

    /// Prepares an ordinary frame for a predicted presentation time on the backend's monotonic clock.
    ///
    /// Returns `Poll::Ready(false)` when a synchronized frame source declines or skips
    /// the opportunity before painting. Falls back to asynchronous surface acquisition
    /// when no synchronized source is active.
    ///
    /// # Errors
    /// Returns an error if fallback acquisition fails to start or deliver a surface result.
    pub fn prepare_frame_for(
        &mut self,
        predicted_presentation_timestamp: Duration,
        notify: impl FnOnce() + Send + 'static,
    ) -> Result<Poll<bool>, Error> {
        self.leased_frame = None;
        if let Some(source) = &self.frame_source {
            match source.take_frame(predicted_presentation_timestamp) {
                NativeFrameClaim::Lease(lease) if lease.can_submit() => {
                    self.leased_frame = Some(lease);
                    return Ok(Poll::Ready(true));
                }
                NativeFrameClaim::Lease(_) | NativeFrameClaim::Skipped => {
                    return Ok(Poll::Ready(false));
                }
                // Resize retries run synchronously. A pending wgpu acquire
                // must not survive into a subsequent display-link generation.
                NativeFrameClaim::Fallback => return Ok(Poll::Ready(true)),
            }
        }
        self.prepare_frame(notify).map(|state| state.map(|()| true))
    }

    fn take_preparation(&mut self) -> Result<Option<wgpu::CurrentSurfaceTexture>, Error> {
        if let Some(acquired) = self.prepared.take() {
            return Ok(acquired.take());
        }
        if let Some(worker) = &mut self.acquisition {
            return Ok(worker.take()?.and_then(AcquiredTexture::take));
        }
        Ok(None)
    }

    fn stop_preparation(&mut self) {
        self.leased_frame = None;
        self.prepared.take();
        if let Some(worker) = &mut self.acquisition {
            worker.stop();
        }
    }

    /// Renders and presents on the window thread, or reports suspension/skipping.
    /// Outdated/lost surfaces are reconfigured and acquisition retried once.
    /// Loss also recreates the native surface, as required by wgpu 30.
    ///
    /// # Errors
    /// Returns an error when scene encoding, native surface acquisition or configuration, or
    /// GPU submission fails.
    pub fn render(&mut self, scene: &Scene, root: NodeId) -> Result<FrameOutcome, Error> {
        with_surface_pool(|| {
            if let Some(lease) = self.leased_frame.take() {
                self.present_leased_frame(scene, root, lease)
            } else {
                self.render_frame(scene, root)
            }
        })
    }

    fn present_leased_frame(
        &mut self,
        scene: &Scene,
        root: NodeId,
        lease: Box<dyn NativeFrameLease>,
    ) -> Result<FrameOutcome, Error> {
        #[cfg(target_os = "macos")]
        {
            self.render_leased_metal(scene, root, lease)
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (scene, root);
            drop(lease);
            Ok(FrameOutcome::Skipped)
        }
    }

    #[cfg(target_os = "macos")]
    fn render_leased_metal(
        &mut self,
        scene: &Scene,
        root: NodeId,
        lease: Box<dyn NativeFrameLease>,
    ) -> Result<FrameOutcome, Error> {
        let mut lease = Some(lease);
        let observer = lease
            .as_ref()
            .and_then(|active| active.observer())
            .map(metal_observer);
        // Drop the borrowed presentation before any later reconfiguration.
        let reconfigure = {
            let outcome = {
                let Some(active) = lease.as_ref() else {
                    return Ok(FrameOutcome::Skipped);
                };
                self.render_metal(
                    scene,
                    root,
                    active.resource(),
                    || active.can_submit(),
                    observer.as_ref(),
                )?
            };
            match outcome {
                MetalFrameOutcome::Ready(presentation) => {
                    let Some(lease) = lease.take() else {
                        return Ok(FrameOutcome::Skipped);
                    };
                    let mut presentation = Some(presentation);
                    let presented = lease.submit(&mut |resource| {
                        presentation
                            .take()
                            .is_some_and(|pending| pending.present(resource))
                    });
                    return Ok(if presented {
                        FrameOutcome::Presented
                    } else {
                        FrameOutcome::Skipped
                    });
                }
                MetalFrameOutcome::Skipped => false,
                MetalFrameOutcome::Reconfigure => true,
            }
        };
        if reconfigure {
            drop(lease);
            self.configure(self.size, self.display_sync)?;
        }
        Ok(FrameOutcome::Skipped)
    }

    fn render_frame(&mut self, scene: &Scene, root: NodeId) -> Result<FrameOutcome, Error> {
        if !self.lease.handle().is_valid() {
            self.stop_preparation();
            return Ok(FrameOutcome::Skipped);
        }
        if self.size.width == 0 || self.size.height == 0 {
            return Ok(FrameOutcome::Suspended);
        }
        let mut prepared = self.take_preparation()?;
        let encoded = scene
            .encode(root)
            .map_err(|e| Error::SceneEncoding(e.to_string()))?;
        let mut process = self
            .context
            .process
            .lock()
            .map_err(|e| Error::DeviceLost(e.to_string()))?;
        process.ensure_device()?;
        let device::Process { instance, gpu } = &mut *process;
        let gpu = gpu
            .as_mut()
            .ok_or_else(|| Error::DeviceLost("device unavailable".into()))?;
        if !self
            .configuration
            .as_ref()
            .is_some_and(|config| Arc::ptr_eq(&config.generation, &gpu.lost))
        {
            drop(prepared.take());
            self.configuration = Some(configure(
                &self.surface,
                &self.lease,
                gpu,
                self.size,
                self.display_sync,
            )?);
        }
        let mut frame = None;
        for attempt in 0..2 {
            let acquired = match prepared.take() {
                Some(acquired) => acquired,
                None => scoped(gpu, || self.surface.get_current_texture())?,
            };
            match acquired {
                wgpu::CurrentSurfaceTexture::Success(texture) => {
                    frame = Some(texture);
                    break;
                }
                wgpu::CurrentSurfaceTexture::Suboptimal(texture) => {
                    self.configuration = None;
                    frame = Some(texture);
                    break;
                }
                wgpu::CurrentSurfaceTexture::Timeout => {
                    tracing::warn!("surface acquisition timed out; skipping frame");
                    return Ok(FrameOutcome::Skipped);
                }
                wgpu::CurrentSurfaceTexture::Occluded => return Ok(FrameOutcome::Skipped),
                wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost
                    if attempt == 0 =>
                {
                    if !self.lease.handle().is_valid() {
                        return Ok(FrameOutcome::Skipped);
                    }
                    // Acquisition finished and no drawable is held here.
                    // Replace the old wgpu surface before configuring the new one.
                    self.surface = Arc::new(create(instance, &self.lease)?);
                    self.configuration = Some(configure(
                        &self.surface,
                        &self.lease,
                        gpu,
                        self.size,
                        self.display_sync,
                    )?);
                }
                other => {
                    if gpu.lost.load(Ordering::Acquire) {
                        return Err(Error::DeviceLost(
                            "surface acquisition after device loss".into(),
                        ));
                    }
                    return Err(Error::Surface(format!(
                        "acquisition failed after bounded retry: {other:?}"
                    )));
                }
            }
        }
        let frame = frame.ok_or_else(|| Error::Surface("no drawable after retry".into()))?;
        match gpu.render_scene(&encoded, self.size, Some(&frame.texture), false) {
            Ok(_) => {
                scoped(gpu, || gpu.queue.present(frame))?;
                Ok(FrameOutcome::Presented)
            }
            Err(error) => {
                drop(frame);
                if matches!(error, Error::DeviceLost(_)) {
                    process.lose_device();
                }
                Err(error)
            }
        }
    }
}

fn configure(
    surface: &wgpu::Surface<'_>,
    lease: &NativeSurfaceLease,
    gpu: &device::Gpu,
    size: PixelSize,
    display_sync: bool,
) -> Result<Configuration, Error> {
    if !validate_size(size, gpu.device.limits().max_texture_dimension_2d)? {
        return Err(Error::InvalidSize(size));
    }
    let capabilities = surface.get_capabilities(&gpu.adapter);
    let mut config = surface
        .get_default_config(&gpu.adapter, size.width, size.height)
        .ok_or_else(|| Error::Surface("surface incompatible with shared adapter".into()))?;
    config.format = crate::copy::SURFACE_FORMATS
        .into_iter()
        .find(|format| capabilities.formats.contains(format))
        .ok_or_else(|| Error::Surface("no supported RGBA8 surface format".into()))?;
    if !capabilities
        .present_modes
        .contains(&wgpu::PresentMode::Fifo)
    {
        return Err(Error::Surface("FIFO presentation unavailable".into()));
    }
    config.present_mode = if !display_sync
        && capabilities
            .present_modes
            .contains(&wgpu::PresentMode::Immediate)
    {
        wgpu::PresentMode::Immediate
    } else {
        wgpu::PresentMode::Fifo
    };
    // Metal maps latency N to N + 1 drawables. Keep three in both modes:
    // reducing the pool after fullscreen can make even Immediate acquisition
    // block for an interval. Actual drawable availability paces painting.
    config.desired_maximum_frame_latency = 2;
    config.usage = wgpu::TextureUsages::RENDER_ATTACHMENT;
    // The Metal HAL uses this mode to keep CAMetalLayer nonopaque across
    // reconfiguration. Core Animation composites the premultiplied output
    // over the native window background or material.
    #[cfg(target_os = "macos")]
    {
        config.alpha_mode = wgpu::CompositeAlphaMode::PostMultiplied;
    }
    let configure_surface = || {
        #[cfg(target_os = "macos")]
        let _layer_changes = LayerConfigurationTransaction::begin();
        surface.configure(&gpu.device, &config);
        #[cfg(target_os = "macos")]
        {
            let pointer = std::ptr::with_exposed_provenance::<objc2_quartz_core::CAMetalLayer>(
                lease.handle().address().get(),
            );
            // SAFETY: Only the Metal layer kind can obtain this lease here.
            // Its owner retains the layer and configuration has retired acquisition.
            // wgpu-hal disables this timeout on each configure; restore it so
            // dropping a window can join an acquire even when no drawable frees.
            unsafe { &*pointer }.setAllowsNextDrawableTimeout(true);
        }
        #[cfg(not(target_os = "macos"))]
        let _ = lease;
    };
    // QuartzCore can autorelease temporary native references during a commit.
    // A Rust window thread has no AppKit event pool to drain them.
    with_surface_pool(|| scoped(gpu, configure_surface))?;
    Ok(Configuration {
        generation: Arc::clone(&gpu.lost),
        device: gpu.device.clone(),
        #[cfg(target_os = "macos")]
        format: config.format,
    })
}

// Catch validation/resource errors at every native GPU operation. Resource
// failure invalidates shared state synchronously; all surfaces notice the new
// device identity on next use, even before wgpu delivers its loss callback.
fn scoped<T>(gpu: &device::Gpu, operation: impl FnOnce() -> T) -> Result<T, Error> {
    device::scoped(&gpu.device, &gpu.lost, operation)
}

#[cfg(target_os = "macos")]
fn metal_observer(
    observer: oxiview_base::NativeRenderObserver,
) -> crate::metal_output::MetalRenderObserver {
    use crate::metal_output::MetalRenderEvent;
    use oxiview_base::NativeRenderEvent;
    Arc::new(move |event| {
        let event = match event {
            MetalRenderEvent::SceneEncoded => NativeRenderEvent::SceneEncoded,
            MetalRenderEvent::SceneSubmitted => NativeRenderEvent::SceneSubmitted,
            MetalRenderEvent::Scheduled => NativeRenderEvent::Scheduled,
            MetalRenderEvent::Completed { start, end, status } => {
                NativeRenderEvent::Completed { start, end, status }
            }
        };
        observer(event);
    })
}

#[cfg(all(test, target_os = "macos"))]
mod transaction_tests;
