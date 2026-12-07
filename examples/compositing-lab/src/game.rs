//! Independent underlay pacing and camera presets for the survey HUD.

use crate::{
    Result,
    minerals::{self, Camera},
};
use oxiview::{AppContext, PixelSize, Size, UnderlayContent};
#[cfg(target_os = "macos")]
use std::{
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Copy)]
pub(crate) struct Flight {
    pub speed: u8,
    pub overhead: bool,
    pub reduced: bool,
}

impl Flight {
    pub(crate) fn camera(self, angle: f32) -> Camera {
        Camera {
            yaw: 0.6 + angle,
            pitch: if self.overhead { 0.98 } else { 0.24 },
        }
    }
}

pub(crate) struct Game {
    pub flight: Flight,
    pub content: UnderlayContent,
    #[cfg(target_os = "macos")]
    producer: Option<Producer>,
}

impl Game {
    pub(crate) fn start(context: Option<&AppContext>, reduced: bool) -> Result<Self> {
        let flight = Flight {
            speed: 1,
            overhead: false,
            reduced,
        };
        #[cfg(target_os = "macos")]
        let producer = context
            .map(AppContext::underlay_surface)
            .transpose()?
            .flatten()
            .map(|surface| Producer::start(surface, flight))
            .transpose()?;
        let game = Self {
            flight,
            content: context
                .map(AppContext::underlay_content)
                .unwrap_or_default(),
            #[cfg(target_os = "macos")]
            producer,
        };
        game.update()?;
        Ok(game)
    }

    pub(crate) fn update(&self) -> Result<()> {
        let size = self.content.physical_size();
        let logical = if size.height > 0 {
            Size::new(f64::from(size.width), f64::from(size.height))
        } else {
            crate::app::SIZE
        };
        self.publish_preview(logical)?;
        #[cfg(target_os = "macos")]
        if let Some(producer) = &self.producer {
            producer.changes.send(self.flight)?;
        }
        Ok(())
    }

    pub(crate) fn publish_preview(&self, size: Size) -> Result<()> {
        let aspect = size.width() / size.height().max(1.);
        let still = minerals::fallback(
            self.flight.camera(0.),
            PixelSize {
                width: (540. * aspect).round().clamp(1., 2048.) as u32,
                height: 540,
            },
        )?;
        self.content.publish_fallback(Some(still));
        Ok(())
    }

    pub(crate) fn stop(self) -> Result<()> {
        #[cfg(target_os = "macos")]
        if let Some(mut producer) = self.producer {
            producer.finish()?;
        }
        Ok(())
    }

    pub(crate) fn presentations(&self) -> u64 {
        #[cfg(target_os = "macos")]
        if let Some(p) = &self.producer {
            return p.presented.load(Ordering::Relaxed);
        }
        0
    }
}

#[cfg(target_os = "macos")]
struct Producer {
    changes: mpsc::Sender<Flight>,
    stop: Arc<std::sync::atomic::AtomicBool>,
    presented: Arc<AtomicU64>,
    worker: Option<thread::JoinHandle<Result<()>>>,
}
#[cfg(target_os = "macos")]
impl Producer {
    fn start(mut surface: oxiview::gpu::UnderlaySurface, mut flight: Flight) -> Result<Self> {
        use oxiview::gpu::{FrameOutcome, GpuContext, GpuError};
        let (changes, rx) = mpsc::channel();
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let presented = Arc::new(AtomicU64::new(0));
        let (done, count) = (stop.clone(), presented.clone());
        let worker = thread::Builder::new()
            .name("mineral-survey-underlay".into())
            .spawn(move || {
                let ctx = GpuContext::acquire()?;
                let mut renderer = crate::drawing::Renderer::default();
                let mut last = Instant::now();
                let mut angle = 0.;
                while !done.load(Ordering::Acquire) {
                    for next in rx.try_iter() {
                        flight = next;
                    }
                    let now = Instant::now();
                    if !flight.reduced {
                        angle +=
                            now.duration_since(last).as_secs_f32() * 0.35 * f32::from(flight.speed);
                    }
                    last = now;
                    match surface.present(&ctx, |ctx, target| {
                        Ok(renderer.draw(ctx, target, flight.camera(angle)))
                    }) {
                        Ok(FrameOutcome::Presented) => {
                            count.fetch_add(1, Ordering::Relaxed);
                        }
                        Err(GpuError::WindowClosed) => break,
                        Err(e) => return Err(e.into()),
                        Ok(_) => {}
                    }
                    // Cap submission rate when acquisition is faster than the survey clock.
                    thread::park_timeout(Duration::from_millis(16).saturating_sub(now.elapsed()));
                }
                Ok(())
            })?;
        Ok(Self {
            changes,
            stop,
            presented,
            worker: Some(worker),
        })
    }
    fn finish(&mut self) -> Result<()> {
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            worker.thread().unpark();
            worker.join().map_err(|_| "underlay producer panicked")??;
        }
        Ok(())
    }
}
#[cfg(target_os = "macos")]
impl Drop for Producer {
    fn drop(&mut self) {
        let _ = self.finish();
    }
}
