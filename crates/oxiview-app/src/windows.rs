//! Windows keeps explicit process GPU requirements binding across all windows.
//! GDI fallback is possible only before the first flip presentation on an HWND.

#[cfg(feature = "renderer-wgpu")]
use crate::SurfacePresenter;
use crate::{AppRunOptions, underlay};
use oxiview_base::{NativeSurfaceHandle, PixelSize};
use oxiview_platform::{PhysicalSize, WindowEndpoint, WindowWaker};
use oxiview_platform_windows::CpuSurface;
use oxiview_render_cpu::CpuRenderer;
use oxiview_window::{Error, FrameTiming, PaintedScene, PresentationOutcome, Presenter};
use std::task::Poll;

#[cfg(not(feature = "renderer-wgpu"))]
pub(crate) fn select_cpu(_: &AppRunOptions) -> Result<bool, crate::Error> {
    Ok(true)
}

#[cfg(feature = "renderer-wgpu")]
pub(crate) fn select_cpu(options: &AppRunOptions) -> Result<bool, crate::Error> {
    let required = options.gpu_requirements.is_some() || oxiview_render_wgpu::gpu_required();
    if std::env::var_os("OXIVIEW_FORCE_CPU").as_deref() == Some(std::ffi::OsStr::new("1")) {
        if required {
            return Err(crate::Error::Operation(
                "forced CPU presentation conflicts with explicit GPU requirements".into(),
            ));
        }
        return Ok(true);
    }
    match options.prepare_gpu(true) {
        Ok(()) => Ok(false),
        Err(error) if !required => {
            tracing::warn!(%error,"using Windows CPU presentation after GPU startup failure");
            Ok(true)
        }
        Err(error) => Err(error),
    }
}

pub(crate) fn presenter(
    endpoint: &mut dyn WindowEndpoint,
    cpu: bool,
    sync: bool,
) -> Result<Box<dyn Presenter>, Error> {
    #[cfg(not(feature = "renderer-wgpu"))]
    let _ = (cpu, sync);
    let handle = endpoint
        .native_surface_handle()?
        .ok_or_else(|| Error::Present("missing Windows surface".into()))?;
    #[cfg(feature = "renderer-wgpu")]
    if !cpu {
        match SurfacePresenter::new(endpoint, sync) {
            Ok(surface) => {
                return Ok(Box::new(WindowsPresenter::Gpu {
                    surface: Box::new(surface),
                    fallback: (!oxiview_render_wgpu::gpu_required()).then_some(handle),
                }));
            }
            Err(error) if handle.is_valid() && !oxiview_render_wgpu::gpu_required() => {
                tracing::warn!(%error,"using Windows CPU presentation after surface failure");
            }
            Err(error) => return Err(error),
        }
    }
    Ok(Box::new(WindowsPresenter::cpu(&handle)?))
}

enum WindowsPresenter {
    #[cfg(feature = "renderer-wgpu")]
    Gpu {
        surface: Box<SurfacePresenter>,
        fallback: Option<NativeSurfaceHandle>,
    },
    Cpu {
        surface: CpuSurface,
        size: PixelSize,
    },
    #[cfg(feature = "renderer-wgpu")]
    Retired,
}

impl WindowsPresenter {
    fn cpu(handle: &NativeSurfaceHandle) -> Result<Self, Error> {
        if !handle.is_valid() {
            return Err(oxiview_platform::Error::WindowDestroyed.into());
        }
        let surface = CpuSurface::new(handle)?;
        tracing::info!("selected Windows CPU renderer");
        Ok(Self::Cpu {
            surface,
            size: PixelSize {
                width: 0,
                height: 0,
            },
        })
    }
}

impl Presenter for WindowsPresenter {
    fn prepare_frame_for(
        &mut self,
        waker: &WindowWaker,
        timing: FrameTiming,
    ) -> Result<Poll<bool>, Error> {
        #[cfg(not(feature = "renderer-wgpu"))]
        let _ = (waker, timing);
        match self {
            #[cfg(feature = "renderer-wgpu")]
            Self::Gpu { surface, .. } => surface.prepare_frame_for(waker, timing),
            Self::Cpu { .. } => Ok(Poll::Ready(true)),
            #[cfg(feature = "renderer-wgpu")]
            Self::Retired => Ok(Poll::Ready(false)),
        }
    }
    fn configure(&mut self, physical: PhysicalSize, scale: f64, sync: bool) -> Result<(), Error> {
        #[cfg(not(feature = "renderer-wgpu"))]
        let _ = (scale, sync);
        let next = PixelSize {
            width: physical.width,
            height: physical.height,
        };
        #[cfg(feature = "renderer-wgpu")]
        if let Self::Gpu { surface, fallback } = self {
            let Err(error) = surface.configure(physical, scale, sync) else {
                return Ok(());
            };
            let Some(handle) = fallback
                .take()
                .filter(|handle| handle.is_valid() && !oxiview_render_wgpu::gpu_required())
            else {
                return Err(error);
            };
            tracing::warn!(%error,"using Windows CPU presentation after initial configuration failure");
            // Drop the old presentation lease before acquiring it for GDI.
            *self = Self::Retired;
            *self = Self::cpu(&handle)?;
        }
        match self {
            Self::Cpu { size, .. } => *size = next,
            #[cfg(feature = "renderer-wgpu")]
            _ => {}
        }
        Ok(())
    }
    fn present(&mut self, scene: &PaintedScene) -> Result<PresentationOutcome, Error> {
        match self {
            #[cfg(feature = "renderer-wgpu")]
            Self::Gpu { surface, fallback } => {
                let outcome = surface.present(scene)?;
                if outcome == PresentationOutcome::Presented {
                    *fallback = None;
                }
                Ok(outcome)
            }
            Self::Cpu { surface, size } => {
                let image = underlay::render(&mut CpuRenderer, scene, *size)?;
                if surface.present(&image)? {
                    Ok(PresentationOutcome::Presented)
                } else {
                    Ok(PresentationOutcome::Skipped)
                }
            }
            #[cfg(feature = "renderer-wgpu")]
            Self::Retired => Ok(PresentationOutcome::Skipped),
        }
    }
}
