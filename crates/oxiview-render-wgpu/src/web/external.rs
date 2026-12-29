//! Browser-local texture recipes survive device loss. Only the renderer's
//! generation owns GPU resources, so remounting cannot sample a retired view.

use crate::{Error, PixelSize, device};
use oxiview_base::{ExternalTextureId, TextureEncoding};
use oxiview_scene::{EncodedNode, EncodedScene, ExternalTexture, Primitive};
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, hash_map::Entry},
    rc::{Rc, Weak},
};

thread_local! {
    static SOURCES: RefCell<HashMap<ExternalTextureId, Weak<Source>>> = RefCell::default();
}

struct Source {
    id: ExternalTextureId,
    shader: &'static str,
    size: PixelSize,
    uniforms: Cell<[u8; 32]>,
    revision: Cell<u64>,
}

impl Drop for Source {
    fn drop(&mut self) {
        SOURCES.with(|sources| sources.borrow_mut().remove(&self.id));
    }
}

/// An event-loop-local opaque sRGB texture rendered from a full-screen WGSL pass.
/// Clones share the source. The last drop retires it from the browser registry.
#[derive(Clone)]
#[must_use]
pub struct CanvasTexture(Rc<Source>);

impl CanvasTexture {
    /// Registers a shader on the canvas thread. The physical-pixel target uses
    /// `vs_main` and `fs_main` with a single 32-byte uniform at group 0, binding 0.
    /// The fragment shader outputs premultiplied linear RGBA.
    ///
    /// # Errors
    /// Returns an error for an empty extent or an exhausted texture identity space.
    pub fn new(shader: &'static str, size: PixelSize, uniforms: [u8; 32]) -> Result<Self, Error> {
        if size.width == 0 || size.height == 0 {
            return Err(Error::InvalidSize(size));
        }
        let id = ExternalTextureId::try_allocate()
            .ok_or_else(|| Error::Surface("texture identity exhausted".into()))?;
        let source = Rc::new(Source {
            id,
            shader,
            size,
            uniforms: Cell::new(uniforms),
            revision: Cell::new(1),
        });
        SOURCES.with(|sources| sources.borrow_mut().insert(id, Rc::downgrade(&source)));
        Ok(Self(source))
    }

    /// Updates the 32 little-endian bytes to sample on the next canvas submission.
    pub fn update(&self, uniforms: [u8; 32]) {
        if self.0.uniforms.replace(uniforms) != uniforms {
            self.0.revision.set(self.0.revision.get().wrapping_add(1));
        }
    }

    /// Returns the Scene identity to sample while a source handle is alive.
    pub fn texture(&self) -> ExternalTexture {
        ExternalTexture::new(self.0.id, TextureEncoding::Srgb)
    }
}

fn source(id: ExternalTextureId) -> Option<Rc<Source>> {
    SOURCES.with(|sources| sources.borrow().get(&id).and_then(Weak::upgrade))
}

#[derive(Default)]
pub(crate) struct Registry {
    targets: HashMap<ExternalTextureId, Target>,
    passes: u64,
}

impl Registry {
    pub(crate) fn revision(&self, id: ExternalTextureId) -> Option<u64> {
        source(id).map(|slot| slot.revision.get())
    }

    pub(crate) fn begin_frame(&mut self) {
        self.targets.retain(|id, _| source(*id).is_some());
    }

    pub(super) fn counts(&self) -> (usize, u64) {
        (self.targets.len(), self.passes)
    }

    pub(crate) fn binding(
        &self,
        texture: &ExternalTexture,
    ) -> Option<(wgpu::TextureView, PixelSize)> {
        let target = self.targets.get(&texture.id)?;
        (texture.encoding == TextureEncoding::Srgb).then(|| (target.view.clone(), target.size))
    }

    pub(super) fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        scene: &EncodedScene,
    ) -> Result<(), Error> {
        if SOURCES.with(|sources| sources.borrow().is_empty()) {
            return Ok(());
        }
        for node in &scene.nodes {
            let EncodedNode::Draw {
                primitive: Primitive::ExternalTexture(_, texture),
                ..
            } = node
            else {
                continue;
            };
            let Some(slot) = source(texture.id) else {
                continue;
            };
            let target = match self.targets.entry(texture.id) {
                Entry::Occupied(entry) => entry.into_mut(),
                Entry::Vacant(entry) => entry.insert(Target::new(device, &slot)?),
            };
            if target.revision != slot.revision.get() {
                target.draw(device, queue, &slot);
                self.passes = self.passes.saturating_add(1);
            }
        }
        Ok(())
    }
}

struct Target {
    size: PixelSize,
    view: wgpu::TextureView,
    pipeline: wgpu::RenderPipeline,
    buffer: wgpu::Buffer,
    group: wgpu::BindGroup,
    revision: u64,
}

impl Target {
    fn new(device: &wgpu::Device, slot: &Source) -> Result<Self, Error> {
        device::validate_size(slot.size, device.limits().max_texture_dimension_2d)?;
        let format = wgpu::TextureFormat::Rgba8UnormSrgb;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("oxiview canvas source"),
            size: device::extent(slot.size),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("oxiview canvas shader"),
            source: wgpu::ShaderSource::Wgsl(slot.shader.into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("oxiview canvas texture"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("oxiview canvas uniforms"),
            size: 32,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("oxiview canvas source binding"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: buffer.as_entire_binding(),
            }],
        });
        Ok(Self {
            size: slot.size,
            view: texture.create_view(&Default::default()),
            pipeline,
            buffer,
            group,
            revision: 0,
        })
    }

    fn draw(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, slot: &Source) {
        queue.write_buffer(&self.buffer, 0, &slot.uniforms.get());
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("oxiview canvas source pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.group, &[]);
            pass.draw(0..3, 0..1);
        }
        // Serial queue order makes this pass visible to the following Vello
        // submission. No CPU readback or completion wait is needed.
        queue.submit([encoder.finish()]);
        self.revision = slot.revision.get();
    }
}
