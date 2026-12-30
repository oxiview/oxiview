//! Reduced-resolution backdrop passes on the window thread. Scratch textures
//! return to the pool only after the final encoded read.
use super::{Passes, PixelSize, Region, Stage, begin};
use oxiview_scene::BlurQuality;

// Cache only bindings between two pool-owned working textures. External
// canvases and masks must never be pinned by the scratch allocator.
#[derive(PartialEq, Eq, Hash)]
pub(super) struct BindingKey {
    input: wgpu::Texture,
    output: wgpu::Texture,
    pipeline: wgpu::ComputePipeline,
    params: wgpu::Buffer,
}

pub(crate) struct Pipelines {
    reduce: wgpu::ComputePipeline,
    paired: wgpu::ComputePipeline,
    down: wgpu::ComputePipeline,
    up: wgpu::ComputePipeline,
    resolve: wgpu::ComputePipeline,
    sampler: wgpu::Sampler,
}

#[derive(Default)]
pub(crate) struct Pane {
    pub(crate) center: [f32; 2],
    pub(crate) half: [f32; 2],
    pub(crate) radius: f32,
    pub(crate) fill: [f32; 4],
    pub(crate) edge: [f32; 4],
    pub(crate) half_width: f32,
}

impl Pipelines {
    fn new(device: &wgpu::Device) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("oxiview multiscale backdrop"),
            source: wgpu::ShaderSource::Wgsl(include_str!("accelerated.wgsl").into()),
        });
        let make = |name| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(name),
                layout: None,
                module: &module,
                entry_point: Some(name),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        Self {
            reduce: make("reduce"),
            paired: make("paired"),
            down: make("down"),
            up: make("up"),
            resolve: make("resolve"),
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
        }
    }
}

struct Grid {
    stride: u32,
    origin: [i32; 2],
    size: PixelSize,
}

impl Grid {
    fn new(area: Region, sigma: [f64; 2], dual: bool, offset: [u32; 2]) -> Self {
        let min = sigma[0].min(sigma[1]);
        let stride = if dual {
            1u32 << (min.log2().round() as u32).clamp(1, 7)
        } else {
            1u32 << ((min / 3.).log2().floor() as u32).min(6)
        };
        let axis = |v: u32, n: u32, s: f64, shift: u32| {
            let halo = (s * 3.).ceil() as i32 + stride as i32;
            let start = ((v + shift) as i32 - halo).div_euclid(stride as i32) * stride as i32
                - shift as i32;
            let length = (v as i32 + n as i32 + halo - start) as u32;
            (start, length.div_ceil(stride))
        };
        let (x, width) = axis(area.x, area.size.width, sigma[0], offset[0]);
        let (y, height) = axis(area.y, area.size.height, sigma[1], offset[1]);
        Self {
            stride,
            origin: [x, y],
            size: PixelSize { width, height },
        }
    }
}

// Neighboring weights w0,w1 collapse to one linear sample at i+w1/(w0+w1).
fn coefficients(sigma: f64, stride: u32, axis: [f32; 2]) -> Vec<f32> {
    let step = f64::from(stride);
    let variance = ((sigma * sigma - (step * step - 1.) / 4.) / (step * step)).max(0.01);
    let radius = (variance.sqrt() * 3.).ceil() as usize;
    let weight = |i: usize| (-0.5 * (i * i) as f64 / variance).exp();
    let norm = 1. + 2. * (1..=radius).map(weight).sum::<f64>();
    let mut params = vec![axis[0], axis[1], (1. / norm) as f32];
    for i in (1..=radius).step_by(2) {
        let a = weight(i);
        let b = if i < radius { weight(i + 1) } else { 0. };
        params.extend([(i as f64 + b / (a + b)) as f32, ((a + b) / norm) as f32]);
    }
    params
}

impl Passes<'_> {
    pub(crate) fn accelerated(
        &mut self,
        canvas: &wgpu::Texture,
        area: Region,
        filter: (BlurQuality, [f64; 2], [u32; 2]),
        pane: Option<Pane>,
        mask: Option<&wgpu::Texture>,
    ) {
        let (quality, sigma, offset) = filter;
        let dual = quality == BlurQuality::DualKawase;
        let grid = Grid::new(area, sigma, dual, offset);
        let gpu = self
            .filters
            .accelerated
            .get_or_init(|| Pipelines::new(self.device));
        let (small, scale) = if dual {
            self.pyramid(gpu, canvas, &grid, sigma[0])
        } else {
            (self.gaussian_grid(gpu, canvas, &grid, sigma), grid.stride)
        };
        let output = self.scratch.work(self.device, area.size);
        let pane = pane.unwrap_or_else(|| Pane {
            radius: -1.,
            ..Pane::default()
        });
        let params = [
            area.x as f32,
            area.y as f32,
            grid.origin[0] as f32,
            grid.origin[1] as f32,
            scale as f32,
            pane.radius,
            pane.center[0],
            pane.center[1],
            pane.half[0],
            pane.half[1],
            pane.fill[0],
            pane.fill[1],
            pane.fill[2],
            pane.fill[3],
            pane.half_width,
            pane.edge[0],
            pane.edge[1],
            pane.edge[2],
            pane.edge[3],
        ];
        self.sample(
            (&gpu.resolve, Stage::Composite),
            &small,
            &output,
            &params,
            Some((canvas, mask.unwrap_or(canvas))),
        );
        self.copy_region(canvas, &output, area);
        self.scratch.release(output);
        self.scratch.release(small);
    }

    fn gaussian_grid(
        &mut self,
        gpu: &Pipelines,
        canvas: &wgpu::Texture,
        grid: &Grid,
        sigma: [f64; 2],
    ) -> wgpu::Texture {
        let first = self.scratch.work(self.device, grid.size);
        let second = self.scratch.work(self.device, grid.size);
        let [x, y] = grid.origin;
        self.sample(
            (&gpu.reduce, Stage::Down),
            canvas,
            &first,
            &[x as f32, y as f32, grid.stride as f32],
            None,
        );
        self.sample(
            (&gpu.paired, Stage::Horizontal),
            &first,
            &second,
            &coefficients(sigma[0], grid.stride, [1., 0.]),
            None,
        );
        self.sample(
            (&gpu.paired, Stage::Vertical),
            &second,
            &first,
            &coefficients(sigma[1], grid.stride, [0., 1.]),
            None,
        );
        self.scratch.release(second);
        first
    }

    fn pyramid(
        &mut self,
        gpu: &Pipelines,
        canvas: &wgpu::Texture,
        grid: &Grid,
        sigma: f64,
    ) -> (wgpu::Texture, u32) {
        // Box prefilter the fine levels in one pass. Keep both the down
        // and up neighborhoods on the two coarsest levels.
        let first_step = (grid.stride / 4).clamp(2, 16);
        let mut factor = grid.stride / first_step;
        let size = |f| PixelSize {
            width: grid.size.width * f,
            height: grid.size.height * f,
        };
        let mut last = self.scratch.work(self.device, size(factor));
        let [x, y] = grid.origin;
        let offset = (sigma / f64::from(grid.stride)) as f32 * 1.025;
        self.sample(
            (&gpu.reduce, Stage::Down),
            canvas,
            &last,
            &[x as f32, y as f32, first_step as f32],
            None,
        );
        while factor > 1 {
            factor /= 2;
            let next = self.scratch.work(self.device, size(factor));
            self.sample(
                (&gpu.down, Stage::Down),
                &last,
                &next,
                &[0., 0., offset],
                None,
            );
            self.scratch.release(last);
            last = next;
        }
        // The final linear reconstruction is folded into the full-resolution composite.
        while factor * first_step < grid.stride {
            factor *= 2;
            let next = self.scratch.work(self.device, size(factor));
            self.sample((&gpu.up, Stage::Up), &last, &next, &[offset * 0.5], None);
            self.scratch.release(last);
            last = next;
        }
        (last, first_step)
    }

    fn sample(
        &mut self,
        (pipe, stage): (&wgpu::ComputePipeline, Stage),
        input: &wgpu::Texture,
        output: &wgpu::Texture,
        params: &[f32],
        extra: Option<(&wgpu::Texture, &wgpu::Texture)>,
    ) {
        let bytes = params
            .iter()
            .flat_map(|p| p.to_le_bytes())
            .collect::<Vec<_>>();
        let buf = self.scratch.parameters(self.device, bytes);
        let gpu = self
            .filters
            .accelerated
            .get_or_init(|| Pipelines::new(self.device));
        let bind = || {
            let source = input.create_view(&Default::default());
            let target = output.create_view(&Default::default());
            let extra_views =
                extra.map(|(a, b)| [a, b].map(|t| t.create_view(&Default::default())));
            let mut entries = [
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&source),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&target),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(&gpu.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(&source),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::TextureView(&source),
                },
            ];
            if let Some([a, b]) = &extra_views {
                entries[4].resource = wgpu::BindingResource::TextureView(a);
                entries[5].resource = wgpu::BindingResource::TextureView(b);
            }
            self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("multiscale inputs"),
                layout: &pipe.get_bind_group_layout(0),
                entries: if extra.is_some() {
                    &entries
                } else {
                    &entries[..4]
                },
            })
        };
        let group = if extra.is_none() && pipe != &gpu.reduce {
            let key = BindingKey {
                input: input.clone(),
                output: output.clone(),
                pipeline: pipe.clone(),
                params: buf.clone(),
            };
            if self.scratch.bindings.len() >= 64 {
                self.scratch.bindings.clear();
            }
            self.scratch
                .bindings
                .entry(key)
                .or_insert_with(bind)
                .clone()
        } else {
            bind()
        };
        let mut pass = begin(self.encoder, stage);
        pass.set_pipeline(pipe);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(output.width().div_ceil(16), output.height().div_ceil(8), 1);
    }
}
