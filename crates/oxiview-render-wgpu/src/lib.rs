//! Encodes scenes for offscreen GPU readback and native window presentation.
//! Rendering serializes access to one process-wide device, which is recreated after loss.
//! Offscreen pixels are straight sRGB RGBA8, and window presentation preserves premultiplied alpha.

#![expect(
    unsafe_code,
    reason = "native surface and Metal interoperability are confined to this adapter"
)]

mod acquisition;
mod atlas;
mod blur;
mod copy;
mod device;
mod encoding;
mod external;
mod triple_buffer;
pub use external::FrameTextureTarget;
pub use triple_buffer::{
    TextureConsumer, TextureProducer, TextureSubscription, TextureTripleBuffer,
};
mod glyph;
mod gpu;
#[cfg(target_os = "macos")]
mod metal_output;
mod offscreen;
mod process;
mod requirements;
mod surface;
mod texture;
mod vector;

pub use atlas::LargeImageCacheStats;
pub use gpu::{GpuContext, GpuListenerGuard};
pub use offscreen::OffscreenTarget;
pub use process::{gpu_required, prepare_gpu};
pub use requirements::{DeviceGeneration, GpuError, GpuRequirements};
pub use surface::{FrameOutcome, UnderlaySurface, WindowSurface};
pub use texture::GpuTexture;
pub use vector::LayerCacheStats;

use device::Process;
use oxiview_scene::{NodeId, Scene};
use std::sync::{Arc, Mutex};

pub use oxiview_scene::{PixelSize, RgbaImage};

/// Failures at the scene, resource, or device boundary. No GPU types escape.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The handle kind is unsupported on this platform.
    #[error("unsupported native surface kind")]
    UnsupportedSurface,
    /// Surface creation, compatibility, configuration, or acquisition failed.
    #[error("surface operation failed: {0}")]
    Surface(String),
    /// No suitable native adapter is available (a supported configuration).
    #[error("no GPU adapter available: {0}")]
    NoAdapter(String),
    /// An adapter could not create the required device.
    #[error("GPU device request failed: {0}")]
    DeviceRequest(String),
    /// The root cannot be encoded, or geometry exceeds GPU representation limits.
    #[error("scene encoding failed: {0}")]
    SceneEncoding(String),
    /// Zero dimensions or texture/readback/compositing storage exceeds device limits.
    #[error("unsupported GPU render size: {0:?}")]
    InvalidSize(PixelSize),
    /// Device loss or a failed GPU operation; the next use rebuilds the device.
    #[error("GPU device lost: {0}")]
    DeviceLost(String),
}

impl Error {
    fn initialization(error: GpuError) -> Self {
        match error {
            GpuError::NoAdapter(reason) => Self::NoAdapter(reason),
            GpuError::DeviceLost => Self::DeviceLost(error.to_string()),
            other => Self::DeviceRequest(other.to_string()),
        }
    }
}

/// A cheap-to-clone handle to the process-wide instance, adapter, and device.
///
/// Both clones and independently constructed contexts share one device. Rendering
/// is serialized. Device loss drops the old device and rebuilds it for **every**
/// context on next use; no context retains a stale device. Construction requests
/// an adapter and device on first use. All operations are synchronous.
#[derive(Clone)]
pub struct RenderContext {
    process: Arc<Mutex<Process>>,
}
impl RenderContext {
    /// Acquires the shared device, returning `NoAdapter` on machines without one.
    ///
    /// # Errors
    /// Returns an error when no compatible adapter or device can be acquired or the shared
    /// device state is unavailable.
    pub fn new() -> Result<Self, Error> {
        let process = process::shared().clone();
        drop(process::active(&process, None).map_err(Error::initialization)?);
        Ok(Self { process })
    }

    /// Creates a per-window surface on the window thread, initially suspended.
    /// The producing adapter's handle contract supplies native lifetime guarantees.
    ///
    /// # Errors
    /// Returns an error for an unsupported, expired, or already leased native handle, or a GPU
    /// surface initialization failure.
    pub fn create_surface(
        &self,
        handle: oxiview_base::NativeSurfaceHandle,
    ) -> Result<WindowSurface, Error> {
        WindowSurface::new(self.clone(), handle)
    }

    /// Encodes and renders `root` on transparent pixels, then reads straight RGBA8.
    /// A loss during rendering is reported; the next call rebuilds shared state.
    ///
    /// # Errors
    /// Returns an error for an invalid physical pixel size, scene encoding failure, or GPU
    /// rendering or readback failure.
    pub fn render(&self, scene: &Scene, root: NodeId, size: PixelSize) -> Result<RgbaImage, Error> {
        if size.width == 0 || size.height == 0 {
            return Err(Error::InvalidSize(size));
        }
        let mut process = process::active(&self.process, None).map_err(Error::initialization)?;
        let gpu = process
            .gpu
            .as_mut()
            .ok_or_else(|| Error::DeviceLost("missing device".into()))?;
        let encoded = gpu.encode_scene(scene, root)?;
        let result = gpu
            .render_scene(&encoded, size, None, true)
            .and_then(|image| image.ok_or_else(|| Error::DeviceLost("missing readback".into())));
        if matches!(result, Err(Error::DeviceLost(_))) {
            process.lose_device();
        }
        result
    }

    /// Enables or disables reuse on the shared renderer. Existing entries survive a diagnostic comparison.
    ///
    /// # Errors
    /// Returns an error if the shared device is unavailable.
    pub fn set_layer_cache_enabled(&self, enabled: bool) -> Result<(), Error> {
        self.with_cache(|cache| cache.enabled = enabled)
    }

    /// Sets the shared cache budget in texture bytes and immediately releases excess entries.
    ///
    /// # Errors
    /// Returns an error if the shared device is unavailable.
    pub fn set_layer_cache_budget(&self, max_bytes: usize) -> Result<(), Error> {
        self.with_cache(|cache| cache.set_budget(max_bytes))
    }

    /// Returns large image texture uploads and residency for the shared device.
    ///
    /// # Errors
    /// Returns an error if the shared device is unavailable.
    pub fn large_image_cache_stats(&self) -> Result<LargeImageCacheStats, Error> {
        let process = process::active(&self.process, None).map_err(Error::initialization)?;
        let gpu = process
            .live_gpu()
            .ok_or_else(|| Error::DeviceLost("missing device".into()))?;
        Ok(gpu
            .vector
            .as_ref()
            .map_or_else(LargeImageCacheStats::default, |backend| {
                backend.atlas.large_image_cache_stats()
            }))
    }

    /// Returns placement counts and texture residency for this device generation.
    ///
    /// # Errors
    /// Returns an error if the shared device is unavailable.
    pub fn layer_cache_stats(&self) -> Result<LayerCacheStats, Error> {
        self.with_cache(|cache| cache.stats)
    }

    fn with_cache<T>(&self, run: impl FnOnce(&mut vector::LayerCache) -> T) -> Result<T, Error> {
        let mut process = process::active(&self.process, None).map_err(Error::initialization)?;
        let gpu = process
            .gpu
            .as_mut()
            .ok_or_else(|| Error::DeviceLost("missing device".into()))?;
        Ok(run(&mut gpu.layer_cache))
    }

    /// Destroys the shared device to exercise the real loss/recreation path.
    ///
    /// This affects every context in this process. Their next operation acquires
    /// the replacement device; callers should coordinate this diagnostic action.
    ///
    /// # Errors
    /// Returns an error if the shared process device state cannot be locked.
    pub fn simulate_device_loss(&self) -> Result<(), Error> {
        self.process
            .lock()
            .map_err(|e| Error::DeviceLost(e.to_string()))?
            .lose_device();
        Ok(())
    }
}

fn straight(channel: u8, alpha: u8) -> u8 {
    if alpha == 0 {
        return 0;
    }
    ((u32::from(channel) * 255 + u32::from(alpha) / 2) / u32::from(alpha)).min(255) as u8
}

#[cfg(test)]
mod tests;
