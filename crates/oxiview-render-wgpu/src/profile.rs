//! Native opt-in GPU timestamps for a single offscreen diagnostic frame.
//! Pass encoders run synchronously on the caller's thread under the process lock.
use crate::{Error, GpuRequirements, PixelSize, RenderContext, device, process};
use oxiview_scene::EncodedScene;
use std::{cell::RefCell, sync::mpsc, time::Duration};

const CAPACITY: u32 = 1024;

/// GPU durations summed across renderer submissions, in nanoseconds.
/// Timestamp instrumentation perturbs execution. These are diagnostic samples,
/// excluding gaps between submissions, CPU waits and counter readback.
#[derive(Clone, Copy, Debug, Default)]
pub struct BlurProfile {
    /// Horizontal filter passes.
    pub horizontal_ns: u64,
    /// Vertical filter passes.
    pub vertical_ns: u64,
    /// Tagged compositing passes, excluding subsequent texture copies.
    pub composite_ns: u64,
    /// Box prefilter and pyramid downsampling.
    pub down_ns: u64,
    /// Pyramid reconstruction.
    pub up_ns: u64,
    /// Number of horizontal filter passes.
    pub horizontal_passes: u32,
    /// Number of vertical filter passes.
    pub vertical_passes: u32,
    /// Number of tagged composite passes.
    pub composite_passes: u32,
    /// Number of box or downsampling passes.
    pub down_passes: u32,
    /// Number of upsampling passes.
    pub up_passes: u32,
    /// Bytes copied back into filter attachments, excluding cache placement.
    pub copy_bytes: u64,
    /// Vello submissions at batch and coverage boundaries in the effect path.
    pub effect_flushes: u32,
}

impl RenderContext {
    /// Requests pass-boundary timestamps on the process-wide native GPU.
    /// Call this before any other device acquisition in a dedicated diagnostic process.
    ///
    /// # Errors
    /// Returns a device request error if unsupported or already initialized without
    /// timestamps, or an initialization error when the GPU cannot be acquired.
    pub fn new_for_profiling() -> Result<Self, Error> {
        let requirements = GpuRequirements::new().with_features(wgpu::Features::TIMESTAMP_QUERY);
        let process = process::shared().clone();
        drop(process::active(&process, Some(&requirements)).map_err(Error::initialization)?);
        Ok(Self { process })
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Stage {
    Horizontal,
    Vertical,
    Composite,
    Down,
    Up,
}

struct Capture {
    queries: wgpu::QuerySet,
    stages: Vec<Stage>,
    overflow: bool,
    copy_bytes: u64,
    effect_flushes: u32,
}

thread_local! {
    static CURRENT: RefCell<Option<Capture>> = const { RefCell::new(None) };
}

pub(crate) fn copied(size: PixelSize) {
    CURRENT.with_borrow_mut(|state| {
        if let Some(active) = state {
            active.copy_bytes += u64::from(size.width) * u64::from(size.height) * 8;
        }
    });
}

pub(crate) fn flushed() {
    CURRENT.with_borrow_mut(|state| {
        if let Some(active) = state {
            active.effect_flushes += 1;
        }
    });
}

struct Scope;
impl Drop for Scope {
    fn drop(&mut self) {
        CURRENT.take();
    }
}

struct Stamp {
    queries: wgpu::QuerySet,
    index: u32,
}

impl Stamp {
    fn writes(&self) -> wgpu::ComputePassTimestampWrites<'_> {
        wgpu::ComputePassTimestampWrites {
            query_set: &self.queries,
            beginning_of_pass_write_index: Some(self.index),
            end_of_pass_write_index: Some(self.index + 1),
        }
    }
}

fn stamp(stage: Stage) -> Option<Stamp> {
    CURRENT.with_borrow_mut(|current| {
        let capture = current.as_mut()?;
        if capture.stages.len() >= (CAPACITY / 2) as usize {
            capture.overflow = true;
            return None;
        }
        let index = capture.stages.len() as u32 * 2;
        capture.stages.push(stage);
        Some(Stamp {
            queries: capture.queries.clone(),
            index,
        })
    })
}

pub(crate) fn begin(encoder: &mut wgpu::CommandEncoder, stage: Stage) -> wgpu::ComputePass<'_> {
    let stamp = stamp(stage);
    encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
        label: None,
        timestamp_writes: stamp.as_ref().map(Stamp::writes),
    })
}

pub(crate) fn collect(
    gpu: &mut device::Gpu,
    size: PixelSize,
    target: &wgpu::Texture,
    scene: &EncodedScene,
) -> Result<BlurProfile, Error> {
    if !gpu
        .device
        .features()
        .contains(wgpu::Features::TIMESTAMP_QUERY)
    {
        return Err(Error::DeviceRequest(
            "profiling requires TIMESTAMP_QUERY before device creation".into(),
        ));
    }
    let device = gpu.device.clone();
    let lost = gpu.lost.clone();
    device::scoped(&device, &lost, || {
        let queries = device.create_query_set(&wgpu::QuerySetDescriptor {
            label: Some("glass frame timestamps"),
            ty: wgpu::QueryType::Timestamp,
            count: CAPACITY,
        });
        let _scope = Scope;
        CURRENT.set(Some(Capture {
            queries,
            stages: Vec::new(),
            overflow: false,
            copy_bytes: 0,
            effect_flushes: 0,
        }));
        gpu.render_and_wait(scene, size, target)?;
        let capture = CURRENT
            .take()
            .ok_or_else(|| Error::Surface("timestamp capture missing".into()))?;
        let mut result = capture.read(&device, &gpu.queue)?;
        result.copy_bytes = capture.copy_bytes;
        result.effect_flushes = capture.effect_flushes;
        Ok(result)
    })?
}

impl Capture {
    fn read(&self, device: &wgpu::Device, queue: &wgpu::Queue) -> Result<BlurProfile, Error> {
        if self.overflow {
            return Err(Error::Surface("timestamp capacity exceeded".into()));
        }
        if self.stages.is_empty() {
            return Ok(BlurProfile::default());
        }
        let count = self.stages.len() as u32 * 2;
        let size = u64::from(count * wgpu::QUERY_SIZE);
        let buffer = |usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("glass timestamp readback"),
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        let resolve = buffer(wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC);
        let readable = buffer(wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ);
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.resolve_query_set(&self.queries, 0..count, &resolve, 0);
        encoder.copy_buffer_to_buffer(&resolve, 0, &readable, 0, size);
        let submission = queue.submit([encoder.finish()]);
        let (sender, receiver) = mpsc::sync_channel(1);
        let failure = |e: String| Error::Surface(format!("timestamp readback failed: {e}"));
        readable
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                let _ = sender.send(result);
            });
        device::wait_for_submission(device, submission)?;
        receiver
            .recv_timeout(Duration::from_secs(30))
            .map_err(|e| failure(e.to_string()))?
            .map_err(|e| failure(e.to_string()))?;
        let bytes = readable
            .slice(..)
            .get_mapped_range()
            .map_err(|e| failure(e.to_string()))?;
        let samples = bytes
            .as_chunks::<8>()
            .0
            .iter()
            .map(|b| u64::from_ne_bytes(*b))
            .collect::<Vec<_>>();
        drop(bytes);
        readable.unmap();
        summarize(
            &self.stages,
            &samples,
            f64::from(queue.get_timestamp_period()),
        )
    }
}

fn summarize(stages: &[Stage], samples: &[u64], period: f64) -> Result<BlurProfile, Error> {
    if samples.len() != stages.len() * 2 || !period.is_finite() || period <= 0. {
        return Err(Error::Surface(
            "missing GPU timestamps or invalid tick period".into(),
        ));
    }
    let mut out = BlurProfile::default();
    for (stage, &[start, end]) in stages.iter().zip(samples.as_chunks::<2>().0) {
        if start == 0 || end == u64::MAX || start >= end {
            return Err(Error::Surface(format!(
                "invalid {stage:?} GPU timestamps {start}..{end}"
            )));
        }
        let ns = ((end - start) as f64 * period).round() as u64;
        let field = match stage {
            Stage::Horizontal => {
                out.horizontal_passes += 1;
                &mut out.horizontal_ns
            }
            Stage::Vertical => {
                out.vertical_passes += 1;
                &mut out.vertical_ns
            }
            Stage::Composite => {
                out.composite_passes += 1;
                &mut out.composite_ns
            }
            Stage::Down => {
                out.down_passes += 1;
                &mut out.down_ns
            }
            Stage::Up => {
                out.up_passes += 1;
                &mut out.up_ns
            }
        };
        *field = field
            .checked_add(ns)
            .ok_or_else(|| Error::Surface("GPU timestamp overflow".into()))?;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reports_durations_and_rejects_bad_samples() -> Result<(), Error> {
        let stage = [
            Stage::Horizontal,
            Stage::Vertical,
            Stage::Composite,
            Stage::Down,
            Stage::Up,
        ];
        let profile = summarize(&stage, &[1, 3, 4, 9, 10, 14, 1, 18, 20, 24], 2.)?;
        assert_eq!(
            (
                profile.horizontal_ns,
                profile.vertical_ns,
                profile.composite_ns
            ),
            (4, 10, 8)
        );
        assert_eq!((profile.down_ns, profile.up_ns), (34, 8));
        assert!(summarize(&[Stage::Down], &[2, 1], 1.).is_err());
        assert!(summarize(&[Stage::Down], &[1, u64::MAX], 1.).is_err());
        assert!(summarize(&[Stage::Down], &[1, 2], 0.).is_err());
        assert!(summarize(&stage, &[1, 2], 1.).is_err());
        Ok(())
    }

    #[test]
    #[ignore = "Requires a dedicated process and timestamp-capable GPU"]
    fn rounded_backdrop_records_filter_and_composition() -> Result<(), Box<dyn std::error::Error>> {
        use oxiview_base::{Color, CornerRadii, Rect};
        use oxiview_scene::{Brush, NodeKind, Primitive, Scene};
        let context = RenderContext::new_for_profiling()?;
        let size = PixelSize {
            width: 128,
            height: 96,
        };
        let mut target = context.create_offscreen_target(size)?;
        let mut scene = Scene::new();
        let root = scene.insert(None, 0, NodeKind::Transform(oxiview_base::Affine::IDENTITY))?;
        scene.insert(
            Some(root),
            0,
            NodeKind::Draw(Primitive::Fill(
                Rect::new(0., 0., 128., 96.),
                CornerRadii::default(),
                Brush::Solid(Color::from_rgba8(0, 0, 99, 255)),
            )),
        )?;
        scene.insert(
            Some(root),
            1,
            NodeKind::Draw(Primitive::BackdropBlur {
                rect: Rect::new(8., 8., 88., 72.),
                radii: CornerRadii::uniform(10.),
                sigma: 4.,
            }),
        )?;
        let profile = target.profile_and_wait(&scene, root)?;
        assert!(profile.horizontal_ns > 0 && profile.vertical_ns > 0 && profile.composite_ns > 0);
        Ok(())
    }
}
