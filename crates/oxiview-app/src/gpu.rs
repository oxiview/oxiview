//! Shared GPU access and window-thread mounts for external texture producers.

use oxiview_base::{PixelSize, RgbaImage, TextureEncoding};
use oxiview_core::{ExternalTextureSource, UiError, View};
use oxiview_platform::WindowWaker;
use oxiview_render_wgpu::FrameTextureTarget;
pub use oxiview_render_wgpu::{
    DeviceGeneration, FrameOutcome, GpuContext, GpuError, GpuListenerGuard, GpuRequirements,
    GpuTexture, TextureConsumer, TextureProducer, TextureSubscription, TextureTripleBuffer,
    UnderlaySurface,
};
use oxiview_scene::ExternalTexture;
use oxiview_window::FrameTiming;
pub use wgpu;

impl crate::AppContext {
    /// Claims the independent native presenter. Headless windows use underlay_content for replay.
    ///
    /// # Errors
    /// Returns the layer acquisition failure if the window closed or a producer already owns it.
    pub fn underlay_surface(&self) -> Result<Option<UnderlaySurface>, GpuError> {
        self.underlay_surface_handle()
            .map(|h| UnderlaySurface::new(h, self.underlay_content()))
            .transpose()
    }
}

type Draw = dyn FnMut(&GpuContext, &GpuTexture, FrameTiming) -> Result<(), GpuError>;

/// A window-thread frame callback. Mounting opts into GPU drawing on headless
/// hosts with a GPU. The CPU presenter displays the supplied straight-sRGB
/// fallback or the shared placeholder. The callback target contains premultiplied
/// linear light, encoded as RGBA8 sRGB or RGBA16 float according to its encoding.
#[must_use]
pub struct FrameTexture {
    context: Option<GpuContext>,
    target: FrameTextureTarget,
    fallback: Option<RgbaImage>,
    draw: Box<Draw>,
}

impl FrameTexture {
    /// Creates a callback that submits its work to the context's queue before returning.
    pub fn new(
        encoding: TextureEncoding,
        draw: impl FnMut(&GpuContext, &GpuTexture, FrameTiming) -> Result<(), GpuError> + 'static,
    ) -> Self {
        Self {
            target: FrameTextureTarget::new(encoding),
            context: None,
            fallback: None,
            draw: Box::new(draw),
        }
    }
    /// Supplies straight-sRGB CPU pixels for this view.
    pub fn with_fallback(mut self, fallback: RgbaImage) -> Self {
        self.fallback = Some(fallback);
        self
    }
    /// Fills the view's layout box and follows its physical size and device generation.
    pub fn mount(self, view: View) -> View {
        view.bind_external_texture(self)
    }
}

impl ExternalTextureSource for FrameTexture {
    fn take_published(&mut self) -> bool {
        self.context.as_ref().is_some_and(|ctx| !ctx.is_current())
    }

    fn prepare(
        &mut self,
        size: PixelSize,
        timing: Option<FrameTiming>,
    ) -> Result<ExternalTexture, UiError> {
        let mut external = self.target.external().clone();
        external.fallback = self.fallback.clone();
        let Some(timing) = timing else {
            return Ok(external);
        };
        if self.context.as_ref().is_none_or(|ctx| !ctx.is_current()) {
            self.context = match GpuContext::acquire() {
                Ok(ctx) => Some(ctx),
                Err(GpuError::NoAdapter(_)) => None,
                Err(error) => return Err(UiError::ExternalTexture(error.to_string())),
            };
        }
        if let Some(ctx) = &self.context {
            self.target
                .draw(ctx, size, |target| (self.draw)(ctx, target, timing))
                .map_err(|error| UiError::ExternalTexture(error.to_string()))?;
        }
        Ok(external)
    }
}

/// Mounts the newest published frame in the view's layout box. Each mounted
/// window receives its own coalesced wake. A published CPU fallback supersedes
/// the supplied initial straight-sRGB image.
pub fn mount_texture_consumer(
    view: View,
    consumer: TextureConsumer,
    fallback: Option<RgbaImage>,
) -> View {
    view.bind_external_texture(ConsumerMount {
        consumer,
        fallback,
        subscription: None,
        observed: 0,
    })
}

struct ConsumerMount {
    consumer: TextureConsumer,
    fallback: Option<RgbaImage>,
    subscription: Option<TextureSubscription>,
    observed: u64,
}

impl ExternalTextureSource for ConsumerMount {
    fn bind_window(&mut self, waker: &WindowWaker) {
        let waker = waker.clone();
        self.subscription = Some(self.consumer.on_publish(move || {
            let _ = waker.wake();
        }));
    }
    fn take_published(&mut self) -> bool {
        let (sequence, _) = self.consumer.latest();
        std::mem::replace(&mut self.observed, sequence) != sequence
    }
    fn prepare(
        &mut self,
        _: PixelSize,
        _: Option<FrameTiming>,
    ) -> Result<ExternalTexture, UiError> {
        let (sequence, mut external) = self.consumer.latest();
        self.observed = sequence;
        if external.fallback.is_none() {
            external.fallback = self.fallback.clone();
        }
        Ok(external)
    }
}
