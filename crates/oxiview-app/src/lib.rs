//! Unstable composition root for headless and native desktop windows.
//! Application and presenter state are initialized on each window thread.

#![cfg_attr(
    not(feature = "gpu"),
    doc = "
The GPU module requires the `gpu` feature.

```compile_fail,E0432
use oxiview_app::gpu;
```
"
)]

/// Local video playback through the macOS system player.
#[cfg(target_os = "macos")]
pub mod media {
    pub use oxiview_media_macos::*;
}

/// Shared GPU access for application and window threads.
#[cfg(feature = "gpu")]
#[cfg(not(target_arch = "wasm32"))]
pub mod gpu;

/// Opt-in Rust binary hot patching via `subsecond` (`hot-patch` feature).
#[cfg(feature = "hot-patch")]
#[cfg(not(target_arch = "wasm32"))]
pub mod hot {
    pub use oxiview_hotpatch::*;
}

#[cfg(feature = "devtools")]
#[cfg(not(target_arch = "wasm32"))]
mod devtools;
#[cfg(not(target_arch = "wasm32"))]
mod file_watch;
#[cfg(feature = "hot-patch")]
#[cfg(not(target_arch = "wasm32"))]
mod hot_patch;
#[cfg(not(target_arch = "wasm32"))]
mod underlay;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use multi_window::{run_windows_multi_window, run_windows_multi_window_with_options};
pub use oxiview_base::UnderlayContent;
mod host;
#[cfg(not(target_arch = "wasm32"))]
mod multi_window;
#[cfg(feature = "devtools")]
#[cfg(not(target_arch = "wasm32"))]
mod replay;
#[cfg(not(target_arch = "wasm32"))]
mod theme_file;
#[cfg(feature = "devtools")]
#[cfg(not(target_arch = "wasm32"))]
pub use devtools::{DevtoolsOptions, TOGGLE_INSPECTOR_MENU_ID};
#[cfg(not(target_arch = "wasm32"))]
pub use file_watch::FileWatch;
pub use host::{HostTurn, ManagedWindow, WindowHost, ui_error};
#[cfg(not(target_arch = "wasm32"))]
pub use multi_window::{
    AppContext, AppError, AppWindow, WindowOpen, WindowOpenError, run_headless_multi_window,
    run_headless_multi_window_with_options, run_multi_window, run_multi_window_with_options,
};
#[cfg(target_os = "macos")]
pub use multi_window::{run_macos_multi_window, run_macos_multi_window_with_options};
pub use oxiview_platform::{FramePolicy, FramePolicyKind, LayerId};
#[cfg(feature = "devtools")]
#[cfg(not(target_arch = "wasm32"))]
pub use replay::{
    ReplayError, ReplayOptions, ReplayReport, replay_headless, replay_headless_with_options,
};
#[cfg(not(target_arch = "wasm32"))]
pub use theme_file::{ThemeFile, ThemeReloadError};

pub use oxiview_core::{
    RichText, TextAlign, TextSpan, TextSpanStyle, TextStyle, TextSystem, rich_text, text,
};
#[cfg(not(target_arch = "wasm32"))]
use oxiview_core::{UiTree, View};
#[cfg(not(target_arch = "wasm32"))]
use oxiview_platform::{EventLoopContext, PhysicalSize, Platform, WindowAttributes, WindowId};
/// Headless platform backend paired with [`HeadlessControl`].
#[cfg(not(target_arch = "wasm32"))]
pub use oxiview_platform_headless::HeadlessPlatform;
/// Deterministic controller for a headless event loop.
#[cfg(not(target_arch = "wasm32"))]
pub use oxiview_platform_headless::{Driver as HeadlessControl, NativeChildViewState};
#[cfg(not(target_arch = "wasm32"))]
use oxiview_render_cpu::CpuRenderer;
pub use oxiview_scene::{PixelSize, RgbaImage};
#[cfg(not(target_arch = "wasm32"))]
use oxiview_window::{Application, PaintedScene, PresentationOutcome, Presenter};
#[cfg(not(target_arch = "wasm32"))]
use std::{
    sync::{Arc, Condvar, Mutex},
    thread,
    time::Duration,
};

/// Options inherited by all windows and newly constructed UI trees in an application run.
#[derive(Clone, Debug, PartialEq, Eq)]
#[must_use]
#[cfg(not(target_arch = "wasm32"))]
pub struct AppRunOptions {
    /// Whether new trees enable automatic interaction-state transitions. Defaults to true.
    pub state_transitions_enabled: bool,
    /// Optional bounded ring capacity for per-frame stage profiling. Off (`None`) by default.
    pub frame_profiling_capacity: Option<usize>,
    /// Whether managed windows start recording events immediately. Off (`false`) by default.
    pub event_recording_enabled: bool,
    #[cfg(feature = "devtools")]
    devtools: Option<DevtoolsOptions>,
    #[cfg(any(not(windows), feature = "renderer-wgpu"))]
    gpu_requirements: Option<oxiview_render_wgpu::GpuRequirements>,
}

#[cfg(not(target_arch = "wasm32"))]
impl AppRunOptions {
    /// Starts with automatic interaction-state transitions enabled and default GPU capabilities.
    pub const fn new() -> Self {
        Self {
            state_transitions_enabled: true,
            frame_profiling_capacity: None,
            event_recording_enabled: false,
            #[cfg(feature = "devtools")]
            devtools: None,
            #[cfg(any(not(windows), feature = "renderer-wgpu"))]
            gpu_requirements: None,
        }
    }

    /// Enables or disables automatic interaction-state transitions for new UI trees.
    pub const fn with_state_transitions(mut self, enabled: bool) -> Self {
        self.state_transitions_enabled = enabled;
        self
    }

    /// Enables or disables initial per-frame stage profiling with a bounded ring capacity.
    pub const fn with_frame_profiling(mut self, capacity: Option<usize>) -> Self {
        self.frame_profiling_capacity = capacity;
        self
    }

    /// Enables or disables initial event recording for managed windows.
    pub const fn with_event_recording(mut self, enabled: bool) -> Self {
        self.event_recording_enabled = enabled;
        self
    }

    /// Enables the in-process Developer Tools Inspector and shortcuts for managed windows.
    #[cfg(feature = "devtools")]
    pub fn with_devtools(mut self, options: DevtoolsOptions) -> Self {
        self.devtools = Some(options);
        self
    }

    /// Returns the Developer Tools options configured for this run, if enabled.
    #[cfg(feature = "devtools")]
    pub fn devtools(&self) -> Option<&DevtoolsOptions> {
        self.devtools.as_ref()
    }

    /// Requests device capabilities before starting the event loop.
    #[cfg(feature = "gpu")]
    pub fn with_gpu_requirements(mut self, requirements: gpu::GpuRequirements) -> Self {
        self.gpu_requirements = Some(requirements);
        self
    }

    /// Returns the device capabilities declared for this run, if any.
    #[cfg(feature = "gpu")]
    pub fn gpu_requirements(&self) -> Option<&gpu::GpuRequirements> {
        self.gpu_requirements.as_ref()
    }

    fn prepare_gpu(&self, native: bool) -> Result<(), Error> {
        #[cfg(feature = "gpu")]
        {
            oxiview_render_wgpu::prepare_gpu(self.gpu_requirements.as_ref(), native)
                .map_err(Error::Gpu)
        }
        #[cfg(all(windows, not(feature = "renderer-wgpu")))]
        {
            let _ = native;
            Ok(())
        }
        #[cfg(all(not(feature = "gpu"), any(not(windows), feature = "renderer-wgpu")))]
        {
            oxiview_render_wgpu::prepare_gpu(self.gpu_requirements.as_ref(), native)
                .map_err(|error| Error::Operation(error.to_string()))
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Default for AppRunOptions {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl From<oxiview_window::WindowRunOptions> for AppRunOptions {
    fn from(options: oxiview_window::WindowRunOptions) -> Self {
        Self {
            state_transitions_enabled: options.state_transitions_enabled,
            frame_profiling_capacity: options.frame_profiling_capacity,
            event_recording_enabled: options.event_recording_enabled,
            #[cfg(feature = "devtools")]
            devtools: None,
            #[cfg(any(not(windows), feature = "renderer-wgpu"))]
            gpu_requirements: None,
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl From<AppRunOptions> for oxiview_window::WindowRunOptions {
    fn from(options: AppRunOptions) -> Self {
        Self {
            state_transitions_enabled: options.state_transitions_enabled,
            frame_profiling_capacity: options.frame_profiling_capacity,
            event_recording_enabled: options.event_recording_enabled,
            ..Self::default()
        }
    }
}

/// Composition failures.
#[derive(Debug, thiserror::Error)]
#[cfg(not(target_arch = "wasm32"))]
pub enum Error {
    /// GPU requirements or device initialization failed before window creation.
    #[cfg(feature = "gpu")]
    #[error(transparent)]
    Gpu(#[from] gpu::GpuError),
    /// Platform startup or shutdown failed.
    #[error("platform failed: {0}")]
    Platform(#[from] oxiview_platform::Error),
    /// Window-thread execution failed.
    #[error("window failed: {0}")]
    Core(#[from] oxiview_window::Error),
    /// Thread creation, joining, or observation failed.
    #[error("application composition failed: {0}")]
    Operation(String),
}
/// CPU presentation state, copied on demand by tests.
#[derive(Clone, Default)]
#[cfg(not(target_arch = "wasm32"))]
pub struct Output {
    /// Last successfully rendered physical-pixel image.
    pub image: Option<RgbaImage>,
    /// Successful presentations, including initial resize.
    pub presents: u64,
}

#[cfg(feature = "devtools")]
#[cfg(not(target_arch = "wasm32"))]
impl Output {
    /// Computes the deterministic scene digest of the last rendered image, if any.
    pub fn scene_digest(&self) -> Option<oxiview_devtools::recording::SceneDigest> {
        self.image
            .as_ref()
            .map(oxiview_devtools::recording::SceneDigest::from_rgba_image)
    }
}
/// Cloneable observation handle. Does not keep the window alive.
#[derive(Clone, Default)]
#[cfg(not(target_arch = "wasm32"))]
pub struct HeadlessOutput(Arc<HeadlessFrames>);

#[derive(Default)]
#[cfg(not(target_arch = "wasm32"))]
struct HeadlessFrames {
    output: Mutex<Output>,
    published: Condvar,
}

#[cfg(not(target_arch = "wasm32"))]
fn output_lock_error<T>(_: std::sync::PoisonError<T>) -> Error {
    Error::Operation("output lock poisoned".into())
}

#[cfg(not(target_arch = "wasm32"))]
impl HeadlessOutput {
    /// Copies the current image and count; poisoned state is an explicit error.
    pub fn snapshot(&self) -> Result<Output, Error> {
        self.0
            .output
            .lock()
            .map(|state| state.clone())
            .map_err(output_lock_error)
    }

    /// Waits for a snapshot with a presentation count greater than `after`.
    /// Returns `None` when the elapsed timeout expires before a newer frame.
    /// Call from an observation thread or the headless event loop thread.
    ///
    /// # Errors
    /// Returns an application error if the output lock is poisoned.
    pub fn wait_frame_timeout(
        &self,
        after: u64,
        timeout: Duration,
    ) -> Result<Option<Output>, Error> {
        let output = self.0.output.lock().map_err(output_lock_error)?;
        let (output, _) = self
            .0
            .published
            .wait_timeout_while(output, timeout, |output| output.presents <= after)
            .map_err(output_lock_error)?;
        Ok((output.presents > after).then(|| output.clone()))
    }
}
#[cfg(not(target_arch = "wasm32"))]
struct CpuPresenter {
    renderer: CpuRenderer,
    size: PhysicalSize,
    output: HeadlessOutput,
}
#[cfg(not(target_arch = "wasm32"))]
impl CpuPresenter {
    fn new(output: HeadlessOutput) -> Self {
        Self {
            renderer: CpuRenderer,
            size: PhysicalSize {
                width: 0,
                height: 0,
            },
            output,
        }
    }
}
#[cfg(not(target_arch = "wasm32"))]
impl Presenter for CpuPresenter {
    fn configure(
        &mut self,
        size: PhysicalSize,
        _scale_factor: f64,
        _display_sync: bool,
    ) -> Result<(), oxiview_window::Error> {
        self.size = size;
        Ok(())
    }
    fn present(
        &mut self,
        scene: &PaintedScene,
    ) -> Result<PresentationOutcome, oxiview_window::Error> {
        let image = underlay::render(
            &mut self.renderer,
            scene,
            PixelSize {
                width: self.size.width,
                height: self.size.height,
            },
        )?;
        let mut output = self
            .output
            .0
            .output
            .lock()
            .map_err(|_| oxiview_window::Error::Present("output lock poisoned".into()))?;
        output.presents = output
            .presents
            .checked_add(1)
            .ok_or_else(|| oxiview_window::Error::Present("present counter exhausted".into()))?;
        output.image = Some(image);
        drop(output);
        self.output.0.published.notify_all();
        Ok(PresentationOutcome::Presented)
    }
}
/// Creates one window and runs its core loop on a new window thread.
/// Call on the thread that created `platform`. `application` constructs state on
/// the window thread, so the application itself need not be Send. `ready` runs on
/// the main thread during initialization and can publish identity/output to a
/// driver thread or request exit. It must return before initial resize delivery.
/// Scene coordinates are physical pixels; the application applies scale in paint.
#[cfg(not(target_arch = "wasm32"))]
pub fn run_headless<A: Application>(
    platform: HeadlessPlatform,
    attributes: WindowAttributes,
    application: impl FnOnce() -> Result<A, oxiview_window::Error> + Send + 'static,
    ready: impl FnOnce(
        &mut dyn EventLoopContext,
        WindowId,
        HeadlessOutput,
    ) -> Result<(), oxiview_platform::Error>,
) -> Result<(), Error> {
    run_headless_with_options(
        platform,
        AppRunOptions::default(),
        attributes,
        application,
        ready,
    )
}

/// Runs one headless window with the supplied options for new UI trees.
/// See [`run_headless`] for the factory and readiness contract.
#[cfg(not(target_arch = "wasm32"))]
pub fn run_headless_with_options<A: Application>(
    platform: HeadlessPlatform,
    options: AppRunOptions,
    attributes: WindowAttributes,
    application: impl FnOnce() -> Result<A, oxiview_window::Error> + Send + 'static,
    ready: impl FnOnce(
        &mut dyn EventLoopContext,
        WindowId,
        HeadlessOutput,
    ) -> Result<(), oxiview_platform::Error>,
) -> Result<(), Error> {
    options.prepare_gpu(false)?;
    let mut worker = None;
    let result = platform.run(|context| {
        let window = tracing::debug_span!("app.window_open", shared = false)
            .in_scope(|| context.create_window(attributes))?;
        let id = window.main.id();
        let output = HeadlessOutput::default();
        let observed = output.clone();
        worker = Some(
            thread::Builder::new()
                .name("oxiview-window".into())
                .spawn(move || {
                    oxiview_window::run_window_with_options(
                        window.endpoint,
                        options.into(),
                        move |_| Ok((application()?, CpuPresenter::new(output))),
                    )
                })
                .map_err(|error| oxiview_platform::Error::OperationFailed(error.to_string()))?,
        );
        ready(context, id, observed)
    });
    let joined = match worker {
        Some(worker) => worker
            .join()
            .map_err(|_| Error::Operation("window thread unwind escaped boundary".into()))?
            .map_err(Error::Core),
        None => Ok(()),
    };
    result?;
    joined
}

/// Opens one declarative view and runs until its window closes.
#[cfg(not(target_arch = "wasm32"))]
pub fn run_view(
    config: WindowAttributes,
    build: impl FnOnce(AppContext, &mut UiTree) -> Result<View, oxiview_window::Error> + Send + 'static,
) -> Result<(), AppError> {
    run_view_with_options(AppRunOptions::default(), config, build)
}

/// Opens one declarative view with options inherited by trees created during the run.
#[cfg(not(target_arch = "wasm32"))]
pub fn run_view_with_options(
    options: AppRunOptions,
    config: WindowAttributes,
    build: impl FnOnce(AppContext, &mut UiTree) -> Result<View, oxiview_window::Error> + Send + 'static,
) -> Result<(), AppError> {
    run_multi_window_with_options(options, vec![AppWindow::try_view(config, build)])
}

/// Opens one hosted window and runs until it closes.
#[cfg(not(target_arch = "wasm32"))]
pub fn run_hosted<H: WindowHost + 'static>(
    config: WindowAttributes,
    build: impl FnOnce(AppContext, &mut UiTree) -> Result<H, oxiview_window::Error> + Send + 'static,
) -> Result<(), AppError> {
    run_hosted_with_options(AppRunOptions::default(), config, build)
}

/// Opens one hosted window with options inherited by trees created during the run.
#[cfg(not(target_arch = "wasm32"))]
pub fn run_hosted_with_options<H: WindowHost + 'static>(
    options: AppRunOptions,
    config: WindowAttributes,
    build: impl FnOnce(AppContext, &mut UiTree) -> Result<H, oxiview_window::Error> + Send + 'static,
) -> Result<(), AppError> {
    run_multi_window_with_options(options, vec![AppWindow::try_hosted(config, build)])
}

/// Opens one application window and runs until it closes.
#[cfg(not(target_arch = "wasm32"))]
pub fn run_app<A: Application + 'static>(
    config: WindowAttributes,
    factory: impl FnOnce(AppContext) -> Result<A, oxiview_window::Error> + Send + 'static,
) -> Result<(), AppError> {
    run_app_with_options(AppRunOptions::default(), config, factory)
}

/// Opens one application window with options inherited by trees created during the run.
#[cfg(not(target_arch = "wasm32"))]
pub fn run_app_with_options<A: Application + 'static>(
    options: AppRunOptions,
    config: WindowAttributes,
    factory: impl FnOnce(AppContext) -> Result<A, oxiview_window::Error> + Send + 'static,
) -> Result<(), AppError> {
    run_multi_window_with_options(options, vec![AppWindow::try_new(config, factory)])
}

/// Rasterizes one painted scene with the CPU renderer.
#[cfg(not(target_arch = "wasm32"))]
pub fn render_headless_scene(scene: &PaintedScene, size: PixelSize) -> Result<RgbaImage, Error> {
    Ok(underlay::render(&mut CpuRenderer, scene, size)?)
}

#[cfg(any(not(windows), feature = "renderer-wgpu"))]
#[cfg(not(target_arch = "wasm32"))]
pub(crate) struct SurfacePresenter {
    surface: oxiview_render_wgpu::WindowSurface,
    sync_windowed: bool,
}
#[cfg(any(not(windows), feature = "renderer-wgpu"))]
#[cfg(not(target_arch = "wasm32"))]
impl Presenter for SurfacePresenter {
    fn prepare_frame(
        &mut self,
        waker: &oxiview_platform::WindowWaker,
    ) -> Result<std::task::Poll<()>, oxiview_window::Error> {
        let waker = waker.clone();
        self.surface
            .prepare_frame(move || {
                let _ = waker.presentation_ready();
            })
            .map_err(|e| oxiview_window::Error::Present(e.to_string()))
    }
    fn prepare_frame_for(
        &mut self,
        waker: &oxiview_platform::WindowWaker,
        timing: oxiview_window::FrameTiming,
    ) -> Result<std::task::Poll<bool>, oxiview_window::Error> {
        let waker = waker.clone();
        self.surface
            .prepare_frame_for(timing.predicted_presentation_timestamp, move || {
                let _ = waker.presentation_ready();
            })
            .map_err(|e| oxiview_window::Error::Present(e.to_string()))
    }
    fn configure(
        &mut self,
        size: PhysicalSize,
        _: f64,
        display_sync: bool,
    ) -> Result<(), oxiview_window::Error> {
        self.surface
            .configure(
                PixelSize {
                    width: size.width,
                    height: size.height,
                },
                display_sync || self.sync_windowed,
            )
            .map_err(|e| oxiview_window::Error::Present(e.to_string()))
    }
    fn present(
        &mut self,
        scene: &PaintedScene,
    ) -> Result<PresentationOutcome, oxiview_window::Error> {
        use oxiview_render_wgpu::FrameOutcome;
        match self
            .surface
            .render(&scene.scene, scene.root)
            .map_err(|e| oxiview_window::Error::Present(e.to_string()))?
        {
            FrameOutcome::Presented => Ok(PresentationOutcome::Presented),
            FrameOutcome::Skipped | FrameOutcome::Suspended => Ok(PresentationOutcome::Skipped),
        }
    }
}
#[cfg(any(not(windows), feature = "renderer-wgpu"))]
#[cfg(not(target_arch = "wasm32"))]
impl SurfacePresenter {
    pub(crate) fn new(
        endpoint: &mut dyn oxiview_platform::WindowEndpoint,
        sync_windowed: bool,
    ) -> Result<Self, oxiview_window::Error> {
        let handle = endpoint
            .native_surface_handle()?
            .ok_or_else(|| oxiview_window::Error::Present("native surface unavailable".into()))?;
        let surface = oxiview_render_wgpu::RenderContext::new()
            .and_then(|ctx| ctx.create_surface(handle.clone()))
            .map_err(|error| {
                if handle.is_valid() {
                    oxiview_window::Error::Present(error.to_string())
                } else {
                    oxiview_platform::Error::WindowDestroyed.into()
                }
            })?;
        Ok(Self {
            surface,
            sync_windowed,
        })
    }
}

/// Runs one native macOS window. Call on the process main thread.
/// The application factory and GPU surface initialization run on the window thread.
#[cfg(target_os = "macos")]
pub fn run_macos<A: Application>(
    platform: oxiview_platform_macos::MacOsPlatform,
    attributes: WindowAttributes,
    application: impl FnOnce() -> Result<A, oxiview_window::Error> + Send + 'static,
) -> Result<(), Error> {
    run_macos_with_options(platform, AppRunOptions::default(), attributes, application)
}

/// Runs one native macOS window with the supplied options for new UI trees.
/// See [`run_macos`] for the threading contract.
#[cfg(target_os = "macos")]
pub fn run_macos_with_options<A: Application>(
    platform: oxiview_platform_macos::MacOsPlatform,
    options: AppRunOptions,
    attributes: WindowAttributes,
    application: impl FnOnce() -> Result<A, oxiview_window::Error> + Send + 'static,
) -> Result<(), Error> {
    run_macos_window(platform, options, attributes, false, application)
}

/// Runs one native macOS window with presentation synchronized to the display
/// in both windowed and fullscreen modes. Call on the process main thread.
/// The application factory and GPU surface initialization run on the window thread.
#[cfg(target_os = "macos")]
pub fn run_macos_with_display_sync<A: Application>(
    platform: oxiview_platform_macos::MacOsPlatform,
    attributes: WindowAttributes,
    application: impl FnOnce() -> Result<A, oxiview_window::Error> + Send + 'static,
) -> Result<(), Error> {
    run_macos_window(
        platform,
        AppRunOptions::default(),
        attributes,
        true,
        application,
    )
}

#[cfg(target_os = "macos")]
fn run_macos_window<A: Application>(
    platform: oxiview_platform_macos::MacOsPlatform,
    options: AppRunOptions,
    attributes: WindowAttributes,
    sync_windowed: bool,
    application: impl FnOnce() -> Result<A, oxiview_window::Error> + Send + 'static,
) -> Result<(), Error> {
    options.prepare_gpu(true)?;
    let mut worker = None;
    let result = platform.run(|context| {
        let window = tracing::debug_span!("app.window_open", shared = false)
            .in_scope(|| context.create_window(attributes))?;
        worker = Some(
            thread::Builder::new()
                .name("oxiview-window".into())
                .spawn(move || {
                    oxiview_window::run_window_with_options(
                        window.endpoint,
                        options.into(),
                        |endpoint| {
                            let presenter = SurfacePresenter::new(endpoint, sync_windowed)?;
                            Ok((application()?, presenter))
                        },
                    )
                })
                .map_err(|e| oxiview_platform::Error::OperationFailed(e.to_string()))?,
        );
        Ok(())
    });
    let joined = match worker {
        Some(worker) => worker
            .join()
            .map_err(|_| Error::Operation("window thread unwind escaped boundary".into()))?
            .map_err(Error::Core),
        None => Ok(()),
    };
    result?;
    joined
}

/// Single-canvas WebGPU application sessions on the browser event loop.
#[cfg(target_arch = "wasm32")]
pub mod web;
