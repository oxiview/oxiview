//! Presents rendered textures through Metal on macOS. The native drawable remains leased until
//! submission.

use crate::{Error, PixelSize, copy::Alpha};
use block2::RcBlock;
use objc2::{
    rc::Retained,
    runtime::{AnyObject, ProtocolObject},
};
use objc2_foundation::{NSString, ns_string};
use objc2_metal::{
    MTLCommandBuffer, MTLCommandEncoder, MTLCommandQueue, MTLDevice, MTLHazardTrackingMode,
    MTLLibrary, MTLLoadAction, MTLPixelFormat, MTLPrimitiveType, MTLRenderCommandEncoder,
    MTLRenderPassDescriptor, MTLRenderPipelineDescriptor, MTLRenderPipelineState, MTLResource,
    MTLStoreAction, MTLTexture,
};
use objc2_quartz_core::CAMetalDrawable;
use std::{
    any::Any,
    collections::HashMap,
    ptr::{self, NonNull},
    sync::{Arc, MutexGuard, atomic::Ordering},
};

type Pipeline = Retained<ProtocolObject<dyn MTLRenderPipelineState>>;
type CommandBuffer = Retained<ProtocolObject<dyn MTLCommandBuffer>>;
pub(crate) type Drawable = Retained<ProtocolObject<dyn CAMetalDrawable>>;

pub(crate) fn drawable_resource(resource: &dyn Any) -> Option<&Drawable> {
    resource.downcast_ref()
}

/// Optional progress observation for the display-link diagnostics.
pub(crate) type MetalRenderObserver = Arc<dyn Fn(MetalRenderEvent) + Send + Sync>;

/// Stages of native rendering observed by the optional timing collector.
pub(crate) enum MetalRenderEvent {
    /// The scene was encoded.
    SceneEncoded,
    /// The wgpu commands were submitted.
    SceneSubmitted,
    /// Metal scheduled the final output command.
    Scheduled,
    /// Metal finished the final output command.
    Completed {
        /// GPU host-clock start time in seconds.
        start: f64,
        /// GPU host-clock end time in seconds.
        end: f64,
        /// Native completion status value.
        status: usize,
    },
}

pub(crate) struct FrameChecks<'a> {
    pub can_submit: &'a dyn Fn() -> bool,
    pub observer: Option<&'a MetalRenderObserver>,
}

#[derive(Default)]
pub(crate) struct Blitter {
    pipelines: HashMap<(wgpu::TextureFormat, Alpha), Pipeline>,
}

impl Blitter {
    pub(crate) fn warm_up(
        &mut self,
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
    ) -> Result<(), Error> {
        // SAFETY: Read the Metal device during the HAL guard's lifetime.
        let hal = unsafe { device.as_hal::<wgpu::hal::api::Metal>() }
            .ok_or_else(|| Error::Surface("Metal device unavailable".into()))?;
        if self.pipelines.contains_key(&(format, Alpha::Encoded)) {
            return Ok(());
        }
        let native = hal.raw_device();
        let library = native
            .newLibraryWithSource_options_error(
                &NSString::from_str(include_str!("copy.metal")),
                None,
            )
            .map_err(|e| Error::Surface(format!("Metal output library: {e}")))?;
        let mut pair = Vec::with_capacity(2);
        for (alpha, shader) in [
            (
                Alpha::Encoded,
                if format.is_srgb() {
                    "copy_srgb"
                } else {
                    "copy_unorm"
                },
            ),
            (
                Alpha::Premultiplied,
                if format.is_srgb() {
                    "premultiplied_srgb"
                } else {
                    "premultiplied_unorm"
                },
            ),
        ] {
            let name = NSString::from_str(shader);
            let vertex = library.newFunctionWithName(ns_string!("vertex_copy"));
            let fragment = library.newFunctionWithName(&name);
            if vertex.is_none() || fragment.is_none() {
                return Err(Error::Surface("Metal output shader unavailable".into()));
            }
            let desc = MTLRenderPipelineDescriptor::new();
            desc.setVertexFunction(vertex.as_deref());
            desc.setFragmentFunction(fragment.as_deref());
            // SAFETY: A render pipeline descriptor always has color slot 0.
            unsafe { desc.colorAttachments().objectAtIndexedSubscript(0) }
                .setPixelFormat(native_format(format)?);
            let pipeline = native
                .newRenderPipelineStateWithDescriptor_error(&desc)
                .map_err(|e| Error::Surface(format!("Metal output pipeline: {e}")))?;
            pair.push(((format, alpha), pipeline));
        }
        self.pipelines.extend(pair);
        Ok(())
    }

    fn encode(
        &self,
        queue: &wgpu::Queue,
        source: &wgpu::Texture,
        target: &ProtocolObject<dyn MTLTexture>,
        format: wgpu::TextureFormat,
        alpha: Alpha,
    ) -> Result<CommandBuffer, Error> {
        // SAFETY: Borrow the live source and queue without mutating their HAL
        // state. The retained-reference native command buffer owns all encoded
        // Metal resources through completion. Submissions are serialized by Gpu.
        let texture = unsafe { source.as_hal::<wgpu::hal::api::Metal>() }
            .ok_or_else(|| Error::Surface("Metal output source unavailable".into()))?;
        // SAFETY: Same lifetime and synchronization contract as the source guard.
        let queue = unsafe { queue.as_hal::<wgpu::hal::api::Metal>() }
            .ok_or_else(|| Error::Surface("Metal output queue unavailable".into()))?;
        let source = texture.raw_handle();
        // The preceding wgpu scene commands and this final pass access the
        // identical directly bound texture on the same MTLCommandQueue. Metal
        // tracks that write/read dependency across command buffers.
        if source.hazardTrackingMode() != MTLHazardTrackingMode::Tracked {
            return Err(Error::Surface(
                "Metal output needs a hazard-tracked scene texture".into(),
            ));
        }
        let command = queue.as_raw().commandBuffer().ok_or_else(|| {
            Error::DeviceLost("could not allocate the Metal output command buffer".into())
        })?;
        command.setLabel(Some(ns_string!("oxiview display-link output")));
        let desc = MTLRenderPassDescriptor::renderPassDescriptor();
        // SAFETY: A render pass descriptor always has color slot 0.
        let color = unsafe { desc.colorAttachments().objectAtIndexedSubscript(0) };
        color.setTexture(Some(target));
        color.setLoadAction(MTLLoadAction::Clear);
        color.setStoreAction(MTLStoreAction::Store);
        let pipeline = self
            .pipelines
            .get(&(format, alpha))
            .ok_or_else(|| Error::Surface("Metal output pipeline was not configured".into()))?;
        let pass = command
            .renderCommandEncoderWithDescriptor(&desc)
            .ok_or_else(|| Error::Surface("could not encode the Metal output pass".into()))?;
        pass.setRenderPipelineState(pipeline);
        // SAFETY: The source matches fragment slot 0 and covers the attachment;
        // this vertex shader reads only its built-in ID for three vertices.
        unsafe {
            pass.setFragmentTexture_atIndex(Some(source), 0);
            pass.drawPrimitives_vertexStart_vertexCount(MTLPrimitiveType::Triangle, 0, 3);
        }
        pass.endEncoding();
        Ok(command)
    }
}

fn native_format(format: wgpu::TextureFormat) -> Result<MTLPixelFormat, Error> {
    Ok(match format {
        wgpu::TextureFormat::Bgra8UnormSrgb => MTLPixelFormat::BGRA8Unorm_sRGB,
        wgpu::TextureFormat::Bgra8Unorm => MTLPixelFormat::BGRA8Unorm,
        wgpu::TextureFormat::Rgba8UnormSrgb => MTLPixelFormat::RGBA8Unorm_sRGB,
        wgpu::TextureFormat::Rgba8Unorm => MTLPixelFormat::RGBA8Unorm,
        _ => return Err(Error::Surface("unsupported Metal output format".into())),
    })
}

pub(crate) struct Target {
    texture: Retained<ProtocolObject<dyn MTLTexture>>,
    format: wgpu::TextureFormat,
    pub(crate) command: Option<CommandBuffer>,
}

impl Target {
    pub(crate) fn new(
        drawable: &Drawable,
        device: &wgpu::Device,
        size: PixelSize,
        format: wgpu::TextureFormat,
    ) -> Result<Option<Self>, Error> {
        // SAFETY: Read the native device identity while holding the HAL guard.
        let hal = unsafe { device.as_hal::<wgpu::hal::api::Metal>() }
            .ok_or_else(|| Error::Surface("Metal device unavailable".into()))?;
        let device: &ProtocolObject<dyn MTLDevice> = hal.raw_device();
        Self::for_device(drawable, device.as_ref(), size, format)
    }

    fn for_device(
        drawable: &Drawable,
        device: &AnyObject,
        size: PixelSize,
        format: wgpu::TextureFormat,
    ) -> Result<Option<Self>, Error> {
        let texture = drawable.texture();
        let actual_device = texture.device();
        let actual_device: &ProtocolObject<dyn MTLDevice> = &actual_device;
        if texture.width() != size.width as usize
            || texture.height() != size.height as usize
            || texture.pixelFormat() != native_format(format)?
            || !ptr::eq(actual_device.as_ref(), device)
        {
            return Ok(None);
        }
        Ok(Some(Self {
            texture,
            format,
            command: None,
        }))
    }

    pub(crate) fn submit_scene(
        &mut self,
        blitter: &Blitter,
        queue: &wgpu::Queue,
        scene: SceneSubmission<'_>,
        checks: &FrameChecks<'_>,
    ) -> Result<(), Error> {
        let SceneSubmission {
            encoder,
            source,
            alpha,
        } = scene;
        self.command = None;
        if !(checks.can_submit)() {
            return Ok(());
        }
        let command = blitter.encode(queue, source, &self.texture, self.format, alpha)?;
        if (checks.can_submit)() {
            queue.submit([encoder.finish()]);
            if let Some(observe) = checks.observer {
                observe(MetalRenderEvent::SceneSubmitted);
            }
            self.command = Some(command);
        }
        Ok(())
    }
}

pub(crate) struct SceneSubmission<'a> {
    pub(crate) encoder: wgpu::CommandEncoder,
    pub(crate) source: &'a wgpu::Texture,
    pub(crate) alpha: Alpha,
}

/// A final command buffer for one exact drawable, consumed by presentation.
/// While it is live, it serializes submission with the shared render device.
/// Submit or drop it before calling other rendering APIs.
#[must_use]
pub(crate) struct MetalPresentation<'a> {
    process: MutexGuard<'a, crate::device::Process>,
    command: CommandBuffer,
    drawable: Drawable,
}

impl<'a> MetalPresentation<'a> {
    pub(crate) fn new(
        process: MutexGuard<'a, crate::device::Process>,
        command: CommandBuffer,
        drawable: &Drawable,
        observer: Option<&MetalRenderObserver>,
    ) -> Self {
        if let Some(observer) = observer {
            let observe = Arc::clone(observer);
            let scheduled =
                RcBlock::new(move |_: NonNull<ProtocolObject<dyn MTLCommandBuffer>>| {
                    observe_from_metal(&observe, MetalRenderEvent::Scheduled);
                });
            let observe = Arc::clone(observer);
            let completed = RcBlock::new(
                move |command: NonNull<ProtocolObject<dyn MTLCommandBuffer>>| {
                    // SAFETY: Metal owns this live command buffer through the callback.
                    let command = unsafe { command.as_ref() };
                    observe_from_metal(
                        &observe,
                        MetalRenderEvent::Completed {
                            start: command.GPUStartTime(),
                            end: command.GPUEndTime(),
                            status: command.status().0,
                        },
                    );
                },
            );
            // SAFETY: Metal copies both heap blocks before returning. Both closures
            // use the exact callback ABI and capture a Send + Sync observer.
            unsafe {
                command.addScheduledHandler(RcBlock::as_ptr(&scheduled));
                command.addCompletedHandler(RcBlock::as_ptr(&completed));
            }
        }
        Self {
            process,
            command,
            drawable: drawable.clone(),
        }
    }

    /// Commits the final output command using the same resource supplied by the
    /// platform lease's submission callback. Returns false on a stale device or
    /// if the resource is for a different opportunity.
    pub(crate) fn present(self, resource: &dyn Any, transaction: bool) -> bool {
        if !drawable_resource(resource)
            .is_some_and(|drawable| ptr::eq(&**drawable, &*self.drawable))
            || self
                .process
                .gpu
                .as_ref()
                .is_none_or(|gpu| gpu.lost.load(Ordering::Acquire))
        {
            return false;
        }
        if transaction {
            self.command.commit();
            self.command.waitUntilScheduled();
        } else {
            self.command
                .presentDrawable(ProtocolObject::from_ref(&*self.drawable));
            self.command.commit();
        }
        true
    }
}

// Observer code may run on a Metal callback thread across the Objective-C ABI.
fn observe_from_metal(observer: &MetalRenderObserver, event: MetalRenderEvent) {
    if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| observer(event))).is_err() {
        tracing::error!("Metal timing observer panicked");
    }
}

#[cfg(test)]
mod tests;
