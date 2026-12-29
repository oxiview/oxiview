//! One nonblocking window task per browser canvas. The task owns application
//! state across GPU replacement and is retired before its event endpoint.

use oxiview_platform::{PhysicalSize, WindowEvent, WindowId};
use oxiview_platform_web::{BrowserPort, notify};
pub use oxiview_render_wgpu::web::{CanvasTexture, boot_probe, scene_probe};
use oxiview_render_wgpu::{Error as GpuError, PixelSize, web::WebRenderer};
use oxiview_window::{
    Application, Error, PaintedScene, PresentationOutcome, Presenter, WindowTask, WindowTurn,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum DeviceState {
    Ready,
    Lost,
    Recovering,
    AwaitingFirstFrame,
}

struct Canvas {
    renderer: WebRenderer,
    size: PixelSize,
    generation: u64,
    submitted: u64,
    retry: bool,
    device: DeviceState,
}

struct CanvasPresenter(Rc<RefCell<Canvas>>);

impl Presenter for CanvasPresenter {
    fn configure(&mut self, size: PhysicalSize, _: f64, _: bool) -> Result<(), Error> {
        let mut state = self.0.borrow_mut();
        let size = PixelSize {
            width: size.width,
            height: size.height,
        };
        state.size = size;
        if matches!(state.device, DeviceState::Lost | DeviceState::Recovering) {
            return Ok(());
        }
        if let Err(e) = state.renderer.resize(size) {
            if matches!(e, GpuError::DeviceLost(_)) {
                if state.device == DeviceState::AwaitingFirstFrame {
                    return Err(Error::Present(
                        "replacement lost before first submission".into(),
                    ));
                }
                state.device = DeviceState::Lost;
            } else {
                return Err(Error::Present(e.to_string()));
            }
        }
        Ok(())
    }
    fn present(&mut self, frame: &PaintedScene) -> Result<PresentationOutcome, Error> {
        let mut state = self.0.borrow_mut();
        if matches!(state.device, DeviceState::Lost | DeviceState::Recovering)
            || std::mem::take(&mut state.retry)
        {
            return Ok(PresentationOutcome::Skipped);
        }
        match state.renderer.present(&frame.scene, frame.root) {
            Ok(true) => {
                state.submitted += 1;
                state.device = DeviceState::Ready;
                Ok(PresentationOutcome::Presented)
            }
            Ok(false) => Ok(PresentationOutcome::Skipped),
            Err(GpuError::DeviceLost(_)) => {
                if state.device == DeviceState::AwaitingFirstFrame {
                    return Err(Error::Present(
                        "replacement lost before first submission".into(),
                    ));
                }
                state.device = DeviceState::Lost;
                Ok(PresentationOutcome::Skipped)
            }
            Err(e) => Err(Error::Present(e.to_string())),
        }
    }
}

/// A mounted application owned by the browser event loop. Drop or dispose
/// this session before reusing the same canvas ID.
pub struct Session {
    task: Option<WindowTask<'static>>,
    port: BrowserPort,
    id: WindowId,
    canvas_id: String,
    gpu: Rc<RefCell<Canvas>>,
    alive: Rc<Cell<bool>>,
}

/// Asynchronously attaches a window task to a named HTML canvas on the browser
/// thread. The factory runs inside the task's local reactive scope.
///
/// # Errors
/// Returns initialization, adapter, font, or window errors.
pub async fn mount(
    canvas_id: String,
    id: WindowId,
    build: impl FnOnce() -> Result<Box<dyn Application>, Error>,
) -> Result<Session, Error> {
    let mut renderer = WebRenderer::new(&canvas_id, 1)
        .await
        .map_err(|e| Error::Present(e.to_string()))?;
    renderer.set_loss_callback(move || notify(id));
    let (port, endpoint) = BrowserPort::pair(id);
    let gpu = Rc::new(RefCell::new(Canvas {
        renderer,
        size: PixelSize {
            width: 0,
            height: 0,
        },
        generation: 1,
        submitted: 0,
        retry: false,
        device: DeviceState::Ready,
    }));
    let presenter = CanvasPresenter(Rc::clone(&gpu));
    let task = WindowTask::new(endpoint, move |_| Ok((build()?, Box::new(presenter))))?;
    Ok(Session {
        task: Some(task),
        port,
        id,
        canvas_id,
        gpu,
        alive: Rc::new(Cell::new(true)),
    })
}

impl Session {
    /// Applies one ordered host input from the browser adapter.
    /// # Errors
    /// Reports invalid input or window failure.
    pub fn input(&mut self, message: &str) -> Result<String, Error> {
        self.port.input(message)?;
        self.poll()
    }
    /// Consumes at most one drawable opportunity. Physical dimensions and
    /// logical scale are staged together. Times are monotonic milliseconds.
    /// # Errors
    /// Returns a rendering or window error.
    pub fn frame(
        &mut self,
        resize: Option<(PhysicalSize, f64)>,
        at: f64,
        interval: f64,
    ) -> Result<String, Error> {
        self.port.frame(resize, at, interval)?;
        self.poll()
    }
    /// Processes a bounded batch. The host schedules callbacks only on demand.
    /// # Errors
    /// Returns a retired task or processing error.
    pub fn poll(&mut self) -> Result<String, Error> {
        let mut timeout = Some(Duration::ZERO);
        for _ in 0..256 {
            let task = self
                .task
                .take()
                .ok_or_else(|| Error::Application("session disposed".into()))?;
            match task.poll()? {
                WindowTurn::Finished => return Err(Error::Application("window closed".into())),
                WindowTurn::Idle {
                    window,
                    timeout: delay,
                } => {
                    self.task = Some(window);
                    timeout = delay;
                    break;
                }
                WindowTurn::Progress(task) => self.task = Some(task),
            }
        }
        let gpu = self.gpu.borrow();
        if let Some(error) = gpu.renderer.take_error() {
            return Err(Error::Present(error));
        }
        let lost = gpu.device == DeviceState::Lost || gpu.renderer.is_lost();
        if lost && gpu.device == DeviceState::AwaitingFirstFrame {
            return Err(Error::Present(
                "replacement lost before first submission".into(),
            ));
        }
        let (waits, acks) = self.port.counts();
        let delay =
            timeout.map_or_else(|| "null".into(), |d| (d.as_secs_f64() * 1000.).to_string());
        Ok(format!(
            r#"{{"frame":{},"timer":{delay},"commands":{},"lost":{lost},"generation":{},"submissions":{},"waits":{waits},"acks":{acks}}}"#,
            self.port.needs_frame(),
            self.port.commands(),
            gpu.generation,
            gpu.submitted
        ))
    }
    /// Returns device metadata and validation counters as JSON.
    #[must_use]
    pub fn device_info(&self) -> String {
        self.gpu.borrow().renderer.info()
    }

    /// Exercises a skipped submission and the normal resize retry path.
    pub fn skip_next_submission(&self) {
        self.gpu.borrow_mut().retry = true;
    }

    /// Destroys the test device and lets the real browser loss callback wake the task.
    pub fn destroy_device(&self) {
        self.gpu.borrow().renderer.destroy();
    }

    /// Replaces the retired GPU generation while preserving the application.
    /// The caller must dispose the session if the replacement fails.
    /// # Errors
    /// Returns device request, stale generation and configuration errors.
    pub fn recover(&self, inject_failure: bool) -> impl Future<Output = Result<(), Error>> + use<> {
        let weak = Rc::downgrade(&self.gpu);
        let alive = Rc::clone(&self.alive);
        let id = self.id;
        let name = self.canvas_id.clone();
        async move {
            let generation = {
                let gpu = weak.upgrade().ok_or_else(retired)?;
                let mut state = gpu.borrow_mut();
                if !alive.get()
                    || state.device == DeviceState::Recovering
                    || !(state.device == DeviceState::Lost || state.renderer.is_lost())
                {
                    return Err(retired());
                }
                state.device = DeviceState::Recovering;
                state.generation + 1
            };
            if inject_failure {
                return Err(Error::Present("injected replacement failure".into()));
            }
            let mut replacement = WebRenderer::new(&name, generation)
                .await
                .map_err(|e| Error::Present(e.to_string()))?;
            let gpu = weak.upgrade().ok_or_else(retired)?;
            if !alive.get() {
                return Err(retired());
            }
            let mut state = gpu.borrow_mut();
            replacement.set_loss_callback(move || notify(id));
            replacement
                .resize(state.size)
                .map_err(|e| Error::Present(e.to_string()))?;
            state.renderer = replacement;
            state.generation = generation;
            state.device = DeviceState::AwaitingFirstFrame;
            Ok(())
        }
    }

    /// Ends the local executor and releases the window's resources.
    pub fn dispose(&mut self) {
        if self.alive.replace(false) {
            let _ = self.port.push(WindowEvent::Destroyed);
            let _ = self.poll();
            self.task = None;
        }
    }
}
fn retired() -> Error {
    Error::Application("stale browser generation".into())
}
impl Drop for Session {
    fn drop(&mut self) {
        self.dispose();
    }
}
