//! Presents a leased native drawable or renders a frame with the current shared device.

use super::{FrameOutcome, WindowSurface, configure, create, scoped, with_surface_pool};
#[cfg(target_os = "macos")]
use super::{MetalFrameOutcome, metal_observer};
use crate::Error;
use oxiview_base::NativeFrameLease;
use oxiview_scene::{NodeId, Scene};
use std::sync::{Arc, atomic::Ordering};

impl WindowSurface {
    /// Renders and presents on the window thread, or reports suspension/skipping.
    /// Outdated/lost surfaces are reconfigured and acquisition retried once.
    /// Loss also recreates the native surface, as required by wgpu 30.
    ///
    /// # Errors
    /// Returns an error when scene encoding, native surface acquisition or configuration, or
    /// GPU submission fails.
    pub fn render(&mut self, scene: &Scene, root: NodeId) -> Result<FrameOutcome, Error> {
        with_surface_pool(|| {
            let mut lease = self.leased_frame.take();
            if let Some(source) = &self.frame_source
                && source.needs_transaction()
            {
                // A fallback texture acquired before layout cannot participate in this transaction.
                drop(self.prepared.take());
                let oxiview_base::NativeFrameClaim::Lease(target) = source.transaction_frame(lease)
                else {
                    return Ok(FrameOutcome::Skipped);
                };
                lease = Some(target);
            }
            if let Some(lease) = lease {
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
                    let transaction = lease.presents_with_transaction();
                    let presented = lease.submit(&mut |resource| {
                        presentation
                            .take()
                            .is_some_and(|pending| pending.present(resource, transaction))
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
        let mut process =
            crate::process::active(&self.context.process, None).map_err(Error::initialization)?;
        let crate::Process { instance, gpu, .. } = &mut *process;
        let gpu = gpu
            .as_mut()
            .ok_or_else(|| Error::DeviceLost("device unavailable".into()))?;
        let encoded = gpu.encode_scene(scene, root)?;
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
