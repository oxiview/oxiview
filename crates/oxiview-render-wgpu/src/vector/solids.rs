//! Encode simple solid backdrops in one instanced render pass. Preflight
//! the complete run before writing anything to the destination.
use super::{FORMAT, effects::visible_draw, valid_color};
use crate::blur::Region;
use oxiview_base::{CornerRadii, PixelSize};
use oxiview_scene::{BlurQuality, Brush, EncodedNode, EncodedOperation, Primitive};
use wgpu::util::DeviceExt;

#[derive(Default)]
pub(super) struct Batch {
    pipeline: Option<wgpu::RenderPipeline>,
    data: Vec<u8>,
}

// Three Float32x4 attributes per instance. Keep the staging vector
// bounded at 192 KiB, then use the ordinary vector path for longer runs.
const STRIDE: usize = 48;
const MAX_INSTANCES: usize = 4096;
impl Batch {
    pub(super) fn prefix(&mut self, nodes: &[EncodedNode], size: PixelSize) -> Option<usize> {
        // No effects or clip changes may split the run. Check its terminator
        // first so Exact and mixed content never build a second draw list.
        let count = nodes.iter().take(MAX_INSTANCES + 1).position(|node| {
            !matches!(
                node,
                EncodedNode::Draw {
                    primitive: Primitive::Fill(_, _, Brush::Solid(_))
                        | Primitive::Stroke(_, _, _, Brush::Solid(_)),
                    ..
                }
            )
        })?;
        let EncodedNode::Draw {
            primitive: primitive @ Primitive::BackdropGroup(group),
            transform,
            clips,
        } = &nodes[count]
        else {
            return None;
        };
        if count == 0 || group.quality == BlurQuality::Exact {
            return None;
        }
        let [x, y] = group.sigmas(*transform);
        if x.min(y) < 6. || x.max(y) > 2. * x.min(y) {
            return None;
        }
        let area = Region::full(size);
        visible_draw(
            area,
            EncodedOperation::Draw {
                primitive,
                transform,
                clips,
            },
        )
        .ok()??;
        self.data.clear();
        for node in &nodes[..count] {
            self.append(node, size)?;
        }
        (!self.data.is_empty()).then_some(count)
    }

    fn append(&mut self, node: &EncodedNode, size: PixelSize) -> Option<()> {
        let area = Region::full(size);
        let EncodedNode::Draw {
            primitive,
            transform,
            clips,
        } = node
        else {
            return None;
        };
        if !clips.is_empty() {
            let op = EncodedOperation::Draw {
                primitive,
                transform,
                clips,
            };
            match visible_draw(area, op).ok()? {
                None => return Some(()),
                Some(inherited) if inherited == clips.len() => (),
                _ => return None,
            }
        }
        let (r, rad, stroke, color) = match primitive {
            Primitive::Fill(r, rad, Brush::Solid(c)) => (*r, *rad, 0., *c),
            Primitive::Stroke(r, rad, w, Brush::Solid(c)) if *w > 0. => (*r, *rad, *w, *c),
            _ => return None,
        };
        let [a, b, c, d, x, y] = transform.coefficients();
        if a <= 0. || a != d || b != 0. || c != 0. {
            return None;
        }
        let [l, t, u, v] = r.edges();
        let hx = (u - l) * a * 0.5;
        let hy = (v - t) * a * 0.5;
        let radius = rad.values()[0];
        if rad != CornerRadii::uniform(radius)
            || radius < 0.
            || hx.min(hy) < 0.5
            || stroke > 2. * radius
        {
            return None;
        }
        let radius = (radius * a).min(hx.min(hy));
        let half_stroke = stroke * a * 0.5;
        if half_stroke > radius {
            return None;
        }
        let geometry = [l * a + x + hx, t * a + y + hy, hx, hy, radius, half_stroke];
        if geometry.iter().any(|v| !v.is_finite() || v.abs() > 65536.) {
            return None;
        }
        let [r, g, b, alpha] = valid_color(color).ok()?;
        if alpha == 0. {
            return Some(());
        }
        let values = geometry.map(|v| v as f32).into_iter().chain([
            2. / size.width as f32,
            2. / size.height as f32,
            r * alpha,
            g * alpha,
            b * alpha,
            alpha,
        ]);
        self.data.extend(values.flat_map(f32::to_le_bytes));
        Some(())
    }

    pub(super) fn draw(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        canvas: &wgpu::Texture,
        clear: [f32; 4],
    ) {
        let pipeline = self.pipeline.get_or_insert_with(|| pipeline(device));
        // Several surfaces may be encoded before submission. Each batch
        // owns its immutable upload so a later draw cannot alias it.
        let data = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("solid instances"),
            contents: &self.data,
            usage: wgpu::BufferUsages::VERTEX,
        });
        let view = canvas.create_view(&Default::default());
        let [r, g, b, a] = clear.map(f64::from);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("solid backdrop"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(pipeline);
        pass.set_vertex_buffer(0, data.slice(..));
        pass.draw(0..4, 0..(self.data.len() / STRIDE) as u32);
    }
}

fn pipeline(device: &wgpu::Device) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("solid backdrop"),
        source: wgpu::ShaderSource::Wgsl(include_str!("solids.wgsl").into()),
    });
    let attrs = wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4];
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("solid backdrop"),
        layout: None,
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vertex"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: STRIDE as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &attrs,
            })],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleStrip,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fragment"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: FORMAT,
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}
