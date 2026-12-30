//! Encodes scenes for offscreen GPU readback and native window presentation.
//! Native windows share one process-wide device. WebGPU resources belong to a local canvas session.
//! Offscreen pixels are straight sRGB RGBA8, and window presentation preserves premultiplied alpha.

#![cfg_attr(
    not(target_arch = "wasm32"),
    expect(
        unsafe_code,
        reason = "native surface and Metal interoperability are confined to this adapter"
    )
)]

#[cfg(not(target_arch = "wasm32"))]
mod acquisition;
mod atlas;
mod blur;
mod copy;
mod device;
mod encoding;
#[cfg(not(target_arch = "wasm32"))]
mod external;
#[cfg(not(target_arch = "wasm32"))]
mod triple_buffer;
#[cfg(not(target_arch = "wasm32"))]
pub use external::FrameTextureTarget;
#[cfg(not(target_arch = "wasm32"))]
pub use triple_buffer::{
    TextureConsumer, TextureProducer, TextureSubscription, TextureTripleBuffer,
};
mod glyph;
#[cfg(not(target_arch = "wasm32"))]
mod gpu;
#[cfg(target_os = "macos")]
mod metal_output;
#[cfg(not(target_arch = "wasm32"))]
mod offscreen;
#[cfg(not(target_arch = "wasm32"))]
mod process;
#[cfg(all(feature = "blur-profile", not(target_arch = "wasm32")))]
mod profile;
#[cfg(all(feature = "blur-profile", not(target_arch = "wasm32")))]
pub use profile::BlurProfile;
#[cfg(not(target_arch = "wasm32"))]
mod requirements;
#[cfg(not(target_arch = "wasm32"))]
mod surface;
#[cfg(not(target_arch = "wasm32"))]
mod texture;
mod vector;
#[cfg(target_arch = "wasm32")]
pub mod web;
#[cfg(target_arch = "wasm32")]
use web::external;

pub use atlas::LargeImageCacheStats;
#[cfg(not(target_arch = "wasm32"))]
pub use gpu::{GpuContext, GpuListenerGuard};
#[cfg(not(target_arch = "wasm32"))]
pub use offscreen::OffscreenTarget;
#[cfg(not(target_arch = "wasm32"))]
pub use process::{gpu_required, prepare_gpu};
#[cfg(not(target_arch = "wasm32"))]
pub use requirements::{DeviceGeneration, GpuError, GpuRequirements};
#[cfg(not(target_arch = "wasm32"))]
pub use surface::{FrameOutcome, UnderlaySurface, WindowSurface};
#[cfg(not(target_arch = "wasm32"))]
pub use texture::GpuTexture;
pub use vector::LayerCacheStats;

#[cfg(not(target_arch = "wasm32"))]
use device::Process;
#[cfg(not(target_arch = "wasm32"))]
use oxiview_scene::{NodeId, Scene};
#[cfg(not(target_arch = "wasm32"))]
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

#[cfg(not(target_arch = "wasm32"))]
impl Error {
    fn initialization(error: GpuError) -> Self {
        match error {
            GpuError::NoAdapter(reason) => Self::NoAdapter(reason),
            GpuError::DeviceLost => Self::DeviceLost(error.to_string()),
            other => Self::DeviceRequest(other.to_string()),
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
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
#[cfg(not(target_arch = "wasm32"))]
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
