//! Encodes native and browser frames with shared SDF, Vello and output passes.

#[cfg(not(target_arch = "wasm32"))]
pub(crate) use crate::process::Process;
#[cfg(not(target_arch = "wasm32"))]
use crate::straight;
use crate::{Error, PixelSize, RgbaImage, copy, encoding::Commands, vector};
use oxiview_scene::EncodedScene;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
#[cfg(not(target_arch = "wasm32"))]
use std::{
    future::Future,
    task::{Context, Poll, Wake, Waker},
};
use wgpu::util::DeviceExt;

mod scratch;
use scratch::Scratch;

pub(crate) struct Gpu {
    pub(crate) adapter: wgpu::Adapter,
    pub(crate) device: wgpu::Device,
    pub(crate) queue: wgpu::Queue,
    pub(crate) external: crate::external::Registry,
    pub(crate) layer_cache: vector::LayerCache,
    scratch: Scratch,
    pipeline: wgpu::ComputePipeline,
    blitter: copy::Blitter,
    #[cfg(target_os = "macos")]
    pub(crate) metal_blitter: crate::metal_output::Blitter,
    pub(crate) vector: Option<vector::Backend>,
    pub(crate) lost: Arc<AtomicBool>,
}
fn pipelines(device: &wgpu::Device) -> (wgpu::ComputePipeline, copy::Blitter) {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("oxiview SDF and polygon rasterizer"),
        source: wgpu::ShaderSource::Wgsl(include_str!("raster.wgsl").into()),
    });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("oxiview offscreen"),
        layout: None,
        module: &shader,
        entry_point: Some("main"),
        compilation_options: Default::default(),
        cache: None,
    });
    let blitter = copy::Blitter::new(device);
    (pipeline, blitter)
}

impl Gpu {
    #[cfg(target_arch = "wasm32")]
    pub(crate) fn browser(
        adapter: wgpu::Adapter,
        device: wgpu::Device,
        queue: wgpu::Queue,
        lost: Arc<AtomicBool>,
    ) -> Self {
        let (pipeline, blitter) = pipelines(&device);
        Self {
            adapter,
            device,
            queue,
            external: crate::external::Registry::default(),
            layer_cache: Default::default(),
            scratch: Default::default(),
            pipeline,
            blitter,
            vector: None,
            lost,
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn new(
        adapter: wgpu::Adapter,
        requirements: &crate::GpuRequirements,
        generation: crate::DeviceGeneration,
    ) -> Result<Self, crate::GpuError> {
        let descriptor = wgpu::DeviceDescriptor {
            required_features: requirements.required_features,
            required_limits: requirements.required_limits.clone(),
            ..Default::default()
        };
        let (device, queue) = block_on(adapter.request_device(&descriptor))
            .map_err(|error| crate::GpuError::DeviceRequest(error.to_string()))?;
        let lost = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&lost);
        device.set_device_lost_callback(move |_, _| {
            flag.store(true, Ordering::Release);
        });
        let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let memory = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
        let (pipeline, blitter) = pipelines(&device);
        let errors = [
            block_on(internal.pop()),
            block_on(memory.pop()),
            block_on(validation.pop()),
        ];
        if let Some(error) = errors.into_iter().flatten().next() {
            return Err(crate::GpuError::DeviceRequest(error.to_string()));
        }
        Ok(Self {
            adapter,
            device,
            queue,
            external: crate::external::Registry::new(generation),
            layer_cache: Default::default(),
            scratch: Default::default(),
            pipeline,
            blitter,
            #[cfg(target_os = "macos")]
            metal_blitter: Default::default(),
            vector: None,
            lost,
        })
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Completion {
    Submit,
    #[cfg(not(target_arch = "wasm32"))]
    Wait,
    Readback,
}

impl Completion {
    fn for_readback(read: bool) -> Self {
        if read { Self::Readback } else { Self::Submit }
    }
}

enum Output<'a> {
    Offscreen,
    Surface(&'a wgpu::Texture),
    #[cfg(target_os = "macos")]
    Metal {
        target: &'a mut crate::metal_output::Target,
        checks: &'a crate::metal_output::FrameChecks<'a>,
    },
}

impl Gpu {
    pub(crate) fn encode_scene(
        &mut self,
        scene: &oxiview_scene::Scene,
        root: oxiview_scene::NodeId,
    ) -> Result<EncodedScene, Error> {
        self.external.begin_frame();
        let encode = |effects| {
            scene
                .encode_with_boundary_filter(root, |boundary| {
                    self.layer_cache.can_skip(boundary, &self.external, effects)
                })
                .map_err(|error| Error::SceneEncoding(error.to_string()))
        };
        let effects = self.layer_cache.effects;
        let encoded = encode(effects)?;
        if encoded.has_repaint_boundaries() && vector::needs_effects(&encoded) != effects {
            return encode(!effects);
        }
        Ok(encoded)
    }

    pub(crate) fn render_scene(
        &mut self,
        scene: &EncodedScene,
        size: PixelSize,
        target: Option<&wgpu::Texture>,
        read: bool,
    ) -> Result<Option<RgbaImage>, Error> {
        self.render_to(
            scene,
            size,
            target.map_or(Output::Offscreen, Output::Surface),
            Completion::for_readback(read),
        )
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn render_and_wait(
        &mut self,
        scene: &EncodedScene,
        size: PixelSize,
        target: &wgpu::Texture,
    ) -> Result<(), Error> {
        self.render_to(scene, size, Output::Surface(target), Completion::Wait)
            .map(|_| ())
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn render_metal(
        &mut self,
        scene: &EncodedScene,
        size: PixelSize,
        target: &mut crate::metal_output::Target,
        checks: &crate::metal_output::FrameChecks<'_>,
    ) -> Result<(), Error> {
        self.render_to(
            scene,
            size,
            Output::Metal { target, checks },
            Completion::Submit,
        )
        .map(|_| ())
    }

    fn render_to(
        &mut self,
        scene: &EncodedScene,
        size: PixelSize,
        mut output: Output<'_>,
        completion: Completion,
    ) -> Result<Option<RgbaImage>, Error> {
        let _span = tracing::debug_span!("render.submit", width = size.width, height = size.height)
            .entered();
        let limits = self.device.limits();
        if !validate_size(size, limits.max_texture_dimension_2d)? {
            return Err(Error::InvalidSize(size));
        }
        if !vector::needs_vello(scene) {
            // Large opacity stacks can exceed the SDF storage-buffer budget
            // even when the render target itself is supported.
            let result =
                self.render_commands(&Commands::new(scene, size)?, size, &mut output, completion);
            if !matches!(result, Err(Error::InvalidSize(_))) {
                return result;
            }
        }

        let vector = &mut self.vector;
        scoped(&self.device, &self.lost, || {
            let linear = self.scratch.linear(&self.device, size);
            let mut encoder = self.device.create_command_encoder(&Default::default());
            let backend =
                vector.get_or_insert_with(|| vector::Backend::new(&self.device, &self.queue));
            let view = linear.create_view(&Default::default());
            backend.encode(
                vector::DeviceQueue {
                    device: &self.device,
                    queue: &self.queue,
                },
                &mut self.layer_cache,
                &mut encoder,
                scene,
                vector::Target {
                    view: &view,
                    size,
                    external: &self.external,
                },
            )?;

            let target = match output {
                Output::Offscreen => None,
                Output::Surface(target) => Some(target),
                #[cfg(target_os = "macos")]
                Output::Metal { target, checks } => {
                    target.submit_scene(
                        &self.metal_blitter,
                        &self.queue,
                        crate::metal_output::SceneSubmission {
                            encoder,
                            source: linear,
                            alpha: copy::Alpha::Premultiplied,
                        },
                        checks,
                    )?;
                    return Ok(None);
                }
            };
            let output = match target {
                Some(target) => target,
                None => self.scratch.readback(&self.device, size),
            };
            let alpha = if target.is_some() {
                copy::Alpha::Premultiplied
            } else {
                copy::Alpha::Straight
            };
            self.blitter
                .encode(&self.device, &mut encoder, &view, output, alpha)?;
            Self::finish(
                &self.device,
                &self.queue,
                encoder,
                output,
                completion,
                target.is_some(),
            )
        })?
    }
    #[cfg(test)]
    pub(crate) fn render(
        &self,
        commands: &Commands,
        size: PixelSize,
        target: Option<&wgpu::Texture>,
        read: bool,
    ) -> Result<Option<RgbaImage>, Error> {
        self.render_commands(
            commands,
            size,
            &mut target.map_or(Output::Offscreen, Output::Surface),
            Completion::for_readback(read),
        )
    }

    fn render_commands(
        &self,
        commands: &Commands,
        size: PixelSize,
        output: &mut Output<'_>,
        completion: Completion,
    ) -> Result<Option<RgbaImage>, Error> {
        let limits = self.device.limits();
        let stack_size = commands.opacity_stack_bytes(size)?;
        let data = commands.bytes();
        if !validate_size(size, limits.max_texture_dimension_2d)?
            || stack_size > limits.max_storage_buffer_binding_size
            || stack_size > limits.max_buffer_size
            || data.len() as u64 > limits.max_storage_buffer_binding_size
            || size.width.div_ceil(8) > limits.max_compute_workgroups_per_dimension
            || size.height.div_ceil(8) > limits.max_compute_workgroups_per_dimension
        {
            return Err(Error::InvalidSize(size));
        }
        scoped(&self.device, &self.lost, || {
            self.submit(&data, stack_size, size, output, completion)
        })?
    }
    fn submit(
        &self,
        data: &[u8],
        stack_size: u64,
        size: PixelSize,
        output: &mut Output<'_>,
        completion: Completion,
    ) -> Result<Option<RgbaImage>, Error> {
        let commands = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("scene words"),
                contents: data,
                usage: wgpu::BufferUsages::STORAGE,
            });
        let stack = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("opacity stack"),
            size: stack_size,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let extent = extent(size);
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("offscreen RGBA"),
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::STORAGE_BINDING
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("offscreen inputs"),
            layout: &self.pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: commands.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: stack.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
            ],
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &bind, &[]);
            pass.dispatch_workgroups(size.width.div_ceil(8), size.height.div_ceil(8), 1);
        }
        let target = match output {
            Output::Offscreen => None,
            Output::Surface(target) => Some(*target),
            #[cfg(target_os = "macos")]
            Output::Metal { target, checks } => {
                target.submit_scene(
                    &self.metal_blitter,
                    &self.queue,
                    crate::metal_output::SceneSubmission {
                        encoder,
                        source: &texture,
                        alpha: copy::Alpha::Encoded,
                    },
                    checks,
                )?;
                return Ok(None);
            }
        };
        if let Some(target) = target {
            self.blitter.encode(
                &self.device,
                &mut encoder,
                &view,
                target,
                copy::Alpha::Encoded,
            )?;
        }
        Self::finish(
            &self.device,
            &self.queue,
            encoder,
            target.unwrap_or(&texture),
            completion,
            true,
        )
    }

    #[cfg(target_arch = "wasm32")]
    fn finish(
        _: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: wgpu::CommandEncoder,
        _: &wgpu::Texture,
        completion: Completion,
        _: bool,
    ) -> Result<Option<RgbaImage>, Error> {
        if completion != Completion::Submit {
            return Err(Error::Surface(
                "browser readback must be asynchronous".into(),
            ));
        }
        queue.submit([encoder.finish()]);
        Ok(None)
    }
    #[cfg(not(target_arch = "wasm32"))]
    fn finish(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        mut encoder: wgpu::CommandEncoder,
        output: &wgpu::Texture,
        completion: Completion,
        premultiplied: bool,
    ) -> Result<Option<RgbaImage>, Error> {
        if completion != Completion::Readback {
            let submission = queue.submit([encoder.finish()]);
            if completion == Completion::Wait {
                wait_for_submission(device, submission)?;
            }
            return Ok(None);
        }
        let size = PixelSize {
            width: output.width(),
            height: output.height(),
        };
        let (padded_row, readback_size) = readback_layout(size, &device.limits())?;
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("pixel readback"),
            size: readback_size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let extent = extent(size);
        encoder.copy_texture_to_buffer(
            output.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_row),
                    rows_per_image: Some(size.height),
                },
            },
            extent,
        );
        let submission = queue.submit([encoder.finish()]);
        let (sender, receiver) = std::sync::mpsc::sync_channel(1);
        readback
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                let _ = sender.send(result);
            });
        wait_for_submission(device, submission)?;
        receiver
            .recv_timeout(std::time::Duration::from_secs(30))
            .map_err(|e| Error::DeviceLost(e.to_string()))?
            .map_err(|e| Error::DeviceLost(e.to_string()))?;
        let mapped = readback
            .slice(..)
            .get_mapped_range()
            .map_err(|e| Error::DeviceLost(e.to_string()))?;
        let mut pixels = Vec::with_capacity(size.width as usize * size.height as usize * 4);
        for row in mapped.chunks_exact(padded_row as usize) {
            for &[r, g, b, a] in row.as_chunks::<4>().0.iter().take(size.width as usize) {
                let (r, b) = if matches!(
                    output.format(),
                    wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb
                ) {
                    (b, r)
                } else {
                    (r, b)
                };
                pixels.extend(if premultiplied {
                    [straight(r, a), straight(g, a), straight(b, a), a]
                } else {
                    [r, g, b, a]
                });
            }
        }
        drop(mapped);
        readback.unmap();
        RgbaImage::new(size, pixels)
            .map(Some)
            .map_err(|e| Error::SceneEncoding(e.to_string()))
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

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn wait_for_submission(
    device: &wgpu::Device,
    submission: wgpu::SubmissionIndex,
) -> Result<(), Error> {
    device
        .poll(wgpu::PollType::Wait {
            submission_index: Some(submission),
            timeout: Some(std::time::Duration::from_secs(30)),
        })
        .map_err(|e| Error::DeviceLost(e.to_string()))
        .map(|_| ())
}

pub(crate) fn extent(size: PixelSize) -> wgpu::Extent3d {
    wgpu::Extent3d {
        width: size.width,
        height: size.height,
        depth_or_array_layers: 1,
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn readback_layout(size: PixelSize, limits: &wgpu::Limits) -> Result<(u32, u64), Error> {
    let row = (u64::from(size.width) * 4).div_ceil(256) * 256;
    let bytes = row
        .checked_mul(u64::from(size.height))
        .ok_or(Error::InvalidSize(size))?;
    if bytes > limits.max_buffer_size {
        return Err(Error::InvalidSize(size));
    }
    Ok((
        u32::try_from(row).map_err(|_| Error::InvalidSize(size))?,
        bytes,
    ))
}

// wgpu scopes are thread-local, including those around worker acquisition.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn scoped<T>(
    device: &wgpu::Device,
    lost: &AtomicBool,
    operation: impl FnOnce() -> T,
) -> Result<T, Error> {
    let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let memory = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
    let result = operation();
    let errors = [
        block_on(internal.pop()),
        block_on(memory.pop()),
        block_on(validation.pop()),
    ];
    if let Some(error) = errors.into_iter().flatten().next() {
        lost.store(true, Ordering::Release);
        return Err(Error::DeviceLost(error.to_string()));
    }
    if lost.load(Ordering::Acquire) {
        return Err(Error::DeviceLost("device loss callback".into()));
    }
    Ok(result)
}

// Native adapter/device requests and error scopes need an executor, not a runtime.
// Wake uses the standard library and requires no unsafe executor code.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn block_on<F: Future>(future: F) -> F::Output {
    struct ThreadWake(std::thread::Thread);
    impl Wake for ThreadWake {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }
    let waker = Waker::from(Arc::new(ThreadWake(std::thread::current())));
    let mut context = Context::from_waker(&waker);
    let mut future = std::pin::pin!(future);
    loop {
        match future.as_mut().poll(&mut context) {
            Poll::Ready(value) => return value,
            Poll::Pending => std::thread::park(),
        }
    }
}

// The canvas owner brackets the complete turn with asynchronous scopes.
#[cfg(target_arch = "wasm32")]
fn scoped<T>(
    _: &wgpu::Device,
    lost: &AtomicBool,
    operation: impl FnOnce() -> T,
) -> Result<T, Error> {
    if lost.load(Ordering::Acquire) {
        return Err(Error::DeviceLost("browser device retired".to_owned()));
    }
    Ok(operation())
}
