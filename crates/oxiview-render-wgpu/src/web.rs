//! WebGPU canvas ownership on the browser event loop. A renderer owns one
//! device generation and all its caches. No device is shared across sessions.

mod events;
pub(crate) mod external;
pub use external::CanvasTexture;
mod fixtures;
mod probes;

use crate::{
    Error, PixelSize,
    device::{self, Gpu},
};
use events::Events;
use oxiview_scene::{NodeId, Scene};
pub use probes::scene_probe;
use serde_json::json;
use wasm_bindgen::JsCast;

/// One canvas, operated only on its owning browser thread.
pub struct WebRenderer {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    gpu: Gpu,
    events: Events,
    count: u64,
    configured: bool,
    init_ms: f64,
}

impl WebRenderer {
    /// Acquires a hardware WebGPU device for the named canvas on the browser thread.
    ///
    /// # Errors
    /// Reports missing browser support, insufficient limits or GPU initialization failure.
    pub async fn new(canvas_id: &str, generation: u64) -> Result<Self, Error> {
        Self::acquire(canvas_id, generation, false).await
    }

    async fn acquire(canvas_id: &str, generation: u64, fail_device: bool) -> Result<Self, Error> {
        let window = web_sys::window().ok_or_else(|| Error::Surface("no browser window".into()))?;
        if !window.is_secure_context() {
            return Err(Error::Surface("WebGPU requires a secure context".into()));
        }
        let clock = window
            .performance()
            .ok_or_else(|| Error::Surface("no performance clock".into()))?;
        let start = clock.now();
        let canvas = window
            .document()
            .and_then(|doc| doc.get_element_by_id(canvas_id))
            .and_then(|node| node.dyn_into::<web_sys::HtmlCanvasElement>().ok())
            .ok_or_else(|| Error::Surface(format!("canvas {canvas_id} not found")))?;
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::BROWSER_WEBGPU,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let surface = instance
            .create_surface(wgpu::SurfaceTarget::Canvas(canvas))
            .map_err(|e| Error::Surface(e.to_string()))?;
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
                ..Default::default()
            })
            .await
            .map_err(|e| Error::NoAdapter(e.to_string()))?;
        check_adapter(&adapter)?;
        let mut config = surface
            .get_default_config(&adapter, 1, 1)
            .ok_or_else(|| Error::Surface("missing canvas format".into()))?;
        if !matches!(
            config.format,
            wgpu::TextureFormat::Rgba8Unorm | wgpu::TextureFormat::Bgra8Unorm
        ) {
            return Err(Error::Surface(format!(
                "unsupported canvas format {:?}",
                config.format
            )));
        }
        config.alpha_mode = wgpu::CompositeAlphaMode::PreMultiplied;
        let mut descriptor = wgpu::DeviceDescriptor::default();
        if fail_device {
            // This request must be rejected by the actual browser device API.
            descriptor.required_limits.max_texture_dimension_2d =
                adapter.limits().max_texture_dimension_2d.saturating_add(1);
        }
        let (device, queue) = adapter
            .request_device(&descriptor)
            .await
            .map_err(|e| Error::DeviceRequest(e.to_string()))?;
        let events = Events::new(&device, generation)?;
        let scope = events::Scopes::begin(&device);
        let gpu = Gpu::browser(adapter, device, queue, events.lost.clone());
        scope.finish().await?;
        let renderer = Self {
            gpu,
            events,
            surface,
            config,
            count: 0,
            configured: false,
            init_ms: clock.now() - start,
        };
        renderer.check()?;
        Ok(renderer)
    }

    /// Applies the latest physical pixel extent. Zero suspends acquisition.
    ///
    /// # Errors
    /// Returns any prior validation failure, device loss or unsupported texture size.
    pub fn resize(&mut self, size: PixelSize) -> Result<(), Error> {
        self.check()?;
        if !device::validate_size(size, self.gpu.device.limits().max_texture_dimension_2d)? {
            self.configured = false;
            return Ok(());
        }
        if self.configured && self.config.width == size.width && self.config.height == size.height {
            return Ok(());
        }
        self.config.width = size.width;
        self.config.height = size.height;
        self.surface.configure(&self.gpu.device, &self.config);
        self.configured = true;
        Ok(())
    }

    /// Acquires, submits and presents in this browser turn. False requests a retry.
    ///
    /// # Errors
    /// Reports invalid Scene content, device loss or validation failure.
    pub fn present(&mut self, scene: &Scene, root: NodeId) -> Result<bool, Error> {
        self.check()?;
        if !self.configured {
            return Ok(false);
        }
        let scopes = events::Scopes::begin(&self.gpu.device);
        self.count = self.count.saturating_add(1);
        let result = self.draw(scene, root);
        self.events.validate(scopes, self.count);
        result
    }

    fn draw(&mut self, scene: &Scene, root: NodeId) -> Result<bool, Error> {
        use wgpu::CurrentSurfaceTexture as Status;
        let encoded = self.gpu.encode_scene(scene, root)?;
        self.gpu
            .external
            .prepare(&self.gpu.device, &self.gpu.queue, &encoded)?;
        let frame = match self.surface.get_current_texture() {
            Status::Success(frame) | Status::Suboptimal(frame) => frame,
            Status::Timeout | Status::Occluded => return Ok(false),
            Status::Outdated => {
                self.surface.configure(&self.gpu.device, &self.config);
                return Ok(false);
            }
            Status::Lost => return Err(Error::DeviceLost("canvas surface lost".into())),
            Status::Validation => return Err(Error::Surface("invalid canvas texture".into())),
        };
        let size = PixelSize {
            width: self.config.width,
            height: self.config.height,
        };
        self.gpu
            .render_scene(&encoded, size, Some(&frame.texture), false)?;
        self.gpu.queue.present(frame);
        Ok(true)
    }

    fn check(&self) -> Result<(), Error> {
        if self.is_lost() {
            return Err(Error::DeviceLost("browser device retired".into()));
        }
        if let Some(error) = self.take_error() {
            return Err(Error::Surface(error));
        }
        Ok(())
    }

    /// Installs a local wake callback for device loss and asynchronous errors.
    /// It must enqueue a turn instead of polling the session reentrantly.
    pub fn set_loss_callback(&mut self, callback: impl Fn() + 'static) {
        self.events.on_loss(callback);
    }

    /// Reports whether the browser has retired this generation.
    pub fn is_lost(&self) -> bool {
        self.events.is_lost()
    }

    /// Deliberately destroys the device. The browser delivers its loss asynchronously.
    pub fn destroy(&self) {
        self.gpu.device.destroy();
    }

    /// Takes the first outstanding asynchronous error for this generation.
    pub fn take_error(&self) -> Option<String> {
        self.events.take_error()
    }

    /// Returns JSON describing adapter limits, capability selection and validation progress.
    pub fn info(&self) -> String {
        let limits = self.gpu.adapter.limits();
        let adapter = self.gpu.adapter.get_info();
        let (textures, passes) = self.gpu.external.counts();
        let (atlas_bytes, images) =
            self.gpu
                .vector
                .as_ref()
                .map_or_else(Default::default, |backend| {
                    (
                        backend.atlas.texture_bytes(),
                        backend.atlas.large_image_cache_stats(),
                    )
                });
        json!({
            "adapter":adapter.name,
            "atlasBytes":atlas_bytes,
            "standaloneBytes":images.resident_bytes,
            "standaloneImages":images.resident_images,
            "standaloneUploads":images.uploads,
            "standaloneEvictions":images.evictions,
            "canvasTextures":textures,
            "texturePasses":passes,
            "deviceMs":self.init_ms,
            "backend":format!("{:?}",adapter.backend),
            "format":format!("{:?}",self.config.format).to_ascii_lowercase(),
            "generation":self.events.generation,
            "maxTextureDimension2D":limits.max_texture_dimension_2d,
            "maxStorageBufferBindingSize":limits.max_storage_buffer_binding_size,
            "maxBufferSize":limits.max_buffer_size,
            "maxStorageBuffersPerShaderStage":limits.max_storage_buffers_per_shader_stage,
            "submissions":self.count,
            "pendingValidation":self.events.pending()
        })
        .to_string()
    }
}

impl Drop for WebRenderer {
    fn drop(&mut self) {
        self.events.retire();
        if !self.is_lost() {
            self.gpu.device.destroy();
        }
    }
}

fn check_adapter(adapter: &wgpu::Adapter) -> Result<(), Error> {
    use wgpu::{TextureFormat as F, TextureUsages as U};
    let info = adapter.get_info();
    if info.backend != wgpu::Backend::BrowserWebGpu || info.device_type == wgpu::DeviceType::Cpu {
        return Err(Error::NoAdapter(
            "a hardware WebGPU adapter is required".into(),
        ));
    }
    let limits = adapter.limits();
    if limits.max_storage_buffers_per_shader_stage < 2
        || limits.max_storage_textures_per_shader_stage < 1
        || limits.max_texture_dimension_2d < 2048
        || limits.max_compute_invocations_per_workgroup < 128
        || limits.max_compute_workgroup_size_x < 128
        || limits.max_compute_workgroup_storage_size < 4096
        || limits.max_storage_buffer_binding_size < 65536
    {
        return Err(Error::DeviceRequest(
            "insufficient WebGPU compute or texture limits".into(),
        ));
    }
    for (format, usage) in [
        (F::Rgba8Unorm, U::STORAGE_BINDING | U::TEXTURE_BINDING),
        (F::Rgba16Float, U::RENDER_ATTACHMENT | U::TEXTURE_BINDING),
    ] {
        if !adapter
            .get_texture_format_features(format)
            .allowed_usages
            .contains(usage)
        {
            return Err(Error::DeviceRequest(format!(
                "required usage unavailable for {format:?}"
            )));
        }
    }
    Ok(())
}

/// Exercises real adapter and device creation without installing any frame requests.
/// The failure probe requests a device limit greater than the browser supports.
///
/// # Errors
/// Returns a typed acquisition failure, including the requested negative case.
pub async fn boot_probe(canvas_id: &str, fail_device: bool) -> Result<String, Error> {
    Ok(WebRenderer::acquire(canvas_id, 1, fail_device)
        .await?
        .info())
}
