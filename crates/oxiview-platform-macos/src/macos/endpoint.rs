//! Bridges main-thread AppKit events and window-thread commands through one shared
//! queue. A destroyed endpoint delivers its terminal event once before rejecting reads.

use super::{
    capabilities, failure, metal_frames::MetalFrames, native_time, presentation_probe,
    run_source::RunSource, service,
};
use oxiview_base::NativeSurfaceHandle;
#[cfg(feature = "diagnostics")]
use oxiview_base::Point;
use oxiview_platform::{
    Capabilities, EditorCapabilities, Error, FramePolicy, MainThreadWindow, PlatformCommand,
    ResizeToken, SystemPreferences, WindowEndpoint, WindowEvent, WindowId, WindowWake, WindowWaker,
};
use std::{
    collections::VecDeque,
    rc::Rc,
    sync::{
        Arc, Condvar, Mutex, MutexGuard,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

#[cfg(feature = "diagnostics")]
pub(super) struct DiagnosticInput {
    pub(super) number: isize,
    pub(super) position: Point,
    pub(super) capture: Duration,
    pub(super) delivered: std::sync::mpsc::SyncSender<Option<Duration>>,
}
#[derive(Clone, Copy)]
enum QueueLifecycle {
    Open,
    CloseRequested,
    ClosingDetached,
    Destroyed,
    Detached,
}

enum QueuedFrame {
    Explicit,
    Automatic(Duration),
}

pub(super) struct Queue {
    pub(super) events: VecDeque<(WindowEvent, Option<u64>)>,
    pub(super) event_notifier: Option<Arc<dyn Fn() + Send + Sync>>,
    pub(super) input_sequence: u64,
    pub(super) platform_flushes: VecDeque<PlatformFlush>,
    lifecycle: QueueLifecycle,
    pub(super) wake: bool,
    pub(super) frame: bool,
    pub(super) policy: FramePolicy,
    queued_frame: Option<QueuedFrame>,
    pub(super) policy_change: Option<FramePolicy>,
    #[cfg(feature = "diagnostics")]
    pub(super) fullscreen: bool,
    #[cfg(feature = "diagnostics")]
    pub(super) input_check: VecDeque<DiagnosticInput>,
    #[cfg(feature = "diagnostics")]
    pub(super) input_receipts:
        std::collections::BTreeMap<isize, std::sync::mpsc::SyncSender<Option<Duration>>>,
    #[cfg(feature = "diagnostics")]
    pub(super) next_input_number: isize,
    pub(super) resize: Option<(ResizeToken, Duration)>,
}

impl Queue {
    pub(super) fn new() -> Self {
        Self {
            events: VecDeque::new(),
            event_notifier: None,
            input_sequence: 0,
            platform_flushes: VecDeque::new(),
            lifecycle: QueueLifecycle::Open,
            wake: false,
            frame: false,
            policy: FramePolicy::OnDemand,
            queued_frame: None,
            policy_change: None,
            #[cfg(feature = "diagnostics")]
            fullscreen: false,
            #[cfg(feature = "diagnostics")]
            input_check: VecDeque::new(),
            #[cfg(feature = "diagnostics")]
            input_receipts: std::collections::BTreeMap::new(),
            #[cfg(feature = "diagnostics")]
            next_input_number: -1,
            resize: None,
        }
    }

    pub(super) fn wants_frames(&self) -> bool {
        self.frame || self.policy.is_continuous()
    }

    pub(super) fn needs_visibility_service(&self, visible: bool, exposed: bool) -> bool {
        self.is_live()
            && !self.close_requested()
            && ((visible && exposed && self.wants_frames())
                || (!exposed && self.policy.is_continuous()))
    }

    pub(super) fn can_queue_frame(&self) -> bool {
        self.is_live()
            && !self.close_requested()
            && self.wants_frames()
            && self.queued_frame.is_none()
    }

    // The caller checked can_queue_frame under this same lock before claiming a drawable.
    pub(super) fn queue_frame(&mut self, target: Duration, interval: Duration) {
        self.queued_frame = Some(if self.frame {
            QueuedFrame::Explicit
        } else {
            QueuedFrame::Automatic(target)
        });
        self.frame = false;
        self.events.push_back((
            WindowEvent::Frame {
                predicted_presentation_timestamp: target,
                refresh_interval: interval,
            },
            None,
        ));
    }

    fn set_policy(&mut self, policy: FramePolicy) -> Result<Option<Duration>, Error> {
        if !self.is_live() {
            return Err(Error::WindowDestroyed);
        }
        if self.policy == policy {
            return Ok(None);
        }
        self.policy = policy;
        self.policy_change = Some(policy);
        if !self.wants_frames()
            && let Some(QueuedFrame::Automatic(target)) = self.queued_frame
        {
            self.queued_frame = None;
            self.events
                .retain(|(event, _)| !matches!(event, WindowEvent::Frame { .. }));
            return Ok(Some(target));
        }
        Ok(None)
    }

    pub(super) fn is_live(&self) -> bool {
        matches!(
            self.lifecycle,
            QueueLifecycle::Open | QueueLifecycle::CloseRequested | QueueLifecycle::ClosingDetached
        )
    }

    pub(super) fn endpoint_attached(&self) -> bool {
        !matches!(
            self.lifecycle,
            QueueLifecycle::ClosingDetached | QueueLifecycle::Detached
        )
    }

    pub(super) fn close_requested(&self) -> bool {
        !matches!(self.lifecycle, QueueLifecycle::Open)
    }

    fn request_close(&mut self) {
        if matches!(self.lifecycle, QueueLifecycle::Open) {
            self.lifecycle = QueueLifecycle::CloseRequested;
        }
    }

    fn detach_endpoint(&mut self) {
        self.lifecycle = if self.is_live() {
            QueueLifecycle::ClosingDetached
        } else {
            QueueLifecycle::Detached
        };
    }

    pub(super) fn destroy(&mut self) {
        self.queued_frame = None;
        self.lifecycle = if self.endpoint_attached() {
            QueueLifecycle::Destroyed
        } else {
            QueueLifecycle::Detached
        };
    }
}

#[cfg(test)]
#[path = "frame_policy_tests.rs"]
mod frame_policy_tests;

pub(super) struct PlatformFlush {
    pub(super) commands: Vec<PlatformCommand>,
    pub(super) completed_input: Option<u64>,
}
pub(super) struct Shared {
    pub(super) geometry: super::underlay::Geometry,
    pub(super) frames: Arc<AtomicU64>,
    pub(super) feedback: Arc<presentation_probe::Feedback>,
    pub(super) metal: Option<MetalFrames>,
    pub(super) queue: Mutex<Queue>,
    pub(super) changed: Condvar,
    pub(super) source: Arc<RunSource>,
    pub(super) id: WindowId,
}
impl Shared {
    pub(super) fn lock(&self) -> Result<MutexGuard<'_, Queue>, Error> {
        self.queue
            .lock()
            .map_err(|_| failure("window queue poisoned"))
    }
    pub(super) fn signal(&self) {
        self.source.signal();
    }
    pub(super) fn notify_events(&self, q: &Queue) {
        self.changed.notify_all();
        if let Some(notify) = &q.event_notifier {
            notify();
        }
    }
    pub(super) fn emit(&self, event: WindowEvent) {
        if let Ok(mut q) = self.lock()
            && q.is_live()
        {
            q.events.push_back((event, None));
            self.notify_events(&q);
        }
    }
    pub(super) fn emit_input(&self, events: impl IntoIterator<Item = WindowEvent>) {
        if let Ok(mut q) = self.lock()
            && q.is_live()
        {
            let mut delivered = false;
            for event in events {
                let Some(sequence) = q.input_sequence.checked_add(1) else {
                    std::process::abort();
                };
                q.input_sequence = sequence;
                q.events.push_back((event, Some(sequence)));
                delivered = true;
            }
            if delivered {
                self.notify_events(&q);
            }
        }
    }
    pub(super) fn deliver_metal(&self, q: &mut Queue) -> bool {
        if !q.can_queue_frame() {
            return false;
        }
        let Some((target, interval)) = self.metal.as_ref().and_then(MetalFrames::claim) else {
            return false;
        };
        self.feedback
            .interval
            .store(interval.as_nanos() as u64, Ordering::Release);
        q.queue_frame(target, interval);
        self.frames.fetch_add(1, Ordering::Relaxed);
        self.notify_events(q);
        true
    }
    pub(super) fn close(&self) -> Result<(), Error> {
        let mut q = self.lock()?;
        q.request_close();
        drop(q);
        self.signal();
        Ok(())
    }
}
pub(super) struct Endpoint {
    pub(super) underlay_handle: NativeSurfaceHandle,
    pub(super) shared: Arc<Shared>,
    pub(super) handle: NativeSurfaceHandle,
    pub(super) dispatched_frame: Option<Duration>,
    pub(super) terminal: bool,
    pub(super) initial_preferences: SystemPreferences,
    pub(super) completed_input: Option<u64>,
}
impl Endpoint {
    fn receive(
        &mut self,
        block: bool,
        deadline: Option<Duration>,
    ) -> Result<Option<WindowEvent>, Error> {
        if self.terminal {
            return Err(Error::WindowDestroyed);
        }
        // A display-link drawable can only be accepted while dispatching its
        // event. A clean scheduler or an application close can leave it unused.
        if let Some(metal) = &self.shared.metal
            && let Some(timestamp) = self.dispatched_frame.take()
        {
            metal.discard(timestamp);
        }
        let mut q = self.shared.lock()?;
        loop {
            if let Some((event, input)) = q.events.pop_front() {
                if let Some(input) = input {
                    self.completed_input = Some(input);
                }
                if matches!(event, WindowEvent::Frame { .. }) {
                    q.queued_frame = None;
                }
                if event == WindowEvent::Wake {
                    q.wake = false;
                }
                if event == WindowEvent::Destroyed {
                    self.terminal = true;
                }
                if self.shared.metal.is_some()
                    && let WindowEvent::Frame {
                        predicted_presentation_timestamp,
                        ..
                    } = &event
                {
                    self.dispatched_frame = Some(*predicted_presentation_timestamp);
                }
                return Ok(Some(event));
            }
            if !q.is_live() {
                return Err(Error::WindowDestroyed);
            }
            if !block {
                return Ok(None);
            }
            q = if let Some(deadline) = deadline {
                let now = native_time();
                if now >= deadline {
                    return Ok(None);
                }
                self.shared
                    .changed
                    .wait_timeout(q, deadline - now)
                    .map_err(|_| failure("window queue poisoned"))?
                    .0
            } else {
                self.shared
                    .changed
                    .wait(q)
                    .map_err(|_| failure("window queue poisoned"))?
            };
        }
    }
}
impl Drop for Endpoint {
    fn drop(&mut self) {
        self.shared.geometry.cancel();
        let mut notifier = None;
        if let Ok(mut q) = self.shared.lock() {
            q.detach_endpoint();
            notifier = q.event_notifier.take();
        }
        self.shared.signal();
        drop(notifier);
    }
}
impl WindowWake for Shared {
    fn presentation_ready(&self) -> Result<(), Error> {
        let mut q = self.lock()?;
        if !q.is_live() || !q.endpoint_attached() {
            return Err(Error::WindowDestroyed);
        }
        q.events.push_back((WindowEvent::PresentationReady, None));
        self.notify_events(&q);
        Ok(())
    }
    fn wake(&self) -> Result<(), Error> {
        let mut q = self.lock()?;
        if !q.is_live() || !q.endpoint_attached() {
            return Err(Error::WindowDestroyed);
        }
        if !q.wake {
            q.wake = true;
            q.events.push_back((WindowEvent::Wake, None));
            self.notify_events(&q);
        }
        Ok(())
    }
}
struct MacOsClock;

impl oxiview_base::Clock for MacOsClock {
    fn now(&self) -> Duration {
        native_time()
    }
}

impl WindowEndpoint for Endpoint {
    fn id(&self) -> WindowId {
        self.shared.id
    }
    fn capabilities(&self) -> Capabilities {
        capabilities()
    }
    fn editor_capabilities(&self) -> EditorCapabilities {
        EditorCapabilities::all()
    }
    fn preferences(&self) -> SystemPreferences {
        self.initial_preferences
    }
    fn now(&self) -> Duration {
        native_time()
    }
    fn clock(&self) -> Option<Arc<dyn oxiview_base::Clock + Send + Sync>> {
        Some(Arc::new(MacOsClock))
    }
    fn wait_event(&mut self) -> Result<WindowEvent, Error> {
        self.receive(true, None)?.ok_or(Error::EventChannelClosed)
    }
    fn wait_event_until(&mut self, deadline: Duration) -> Result<Option<WindowEvent>, Error> {
        self.receive(true, Some(deadline))
    }
    fn poll_event(&mut self) -> Result<Option<WindowEvent>, Error> {
        self.receive(false, None)
    }
    fn set_event_notifier(&mut self, notify: Arc<dyn Fn() + Send + Sync>) -> Result<(), Error> {
        let previous = self.shared.lock()?.event_notifier.replace(notify.clone());
        notify();
        drop(previous);
        Ok(())
    }
    fn waker(&self) -> WindowWaker {
        WindowWaker::new(self.shared.clone())
    }
    fn request_frame(&mut self) -> Result<(), Error> {
        let mut q = self.shared.lock()?;
        if !q.is_live() {
            return Err(Error::WindowDestroyed);
        }
        q.frame = true;
        if !self.shared.deliver_metal(&mut q) {
            drop(q);
            self.shared.signal();
        }
        Ok(())
    }
    fn set_frame_policy(&mut self, policy: FramePolicy) -> Result<(), Error> {
        let mut q = self.shared.lock()?;
        if let Some(timestamp) = q.set_policy(policy)?
            && let Some(metal) = &self.shared.metal
        {
            metal.discard(timestamp);
        }
        if policy.is_continuous() {
            self.shared.deliver_metal(&mut q);
        }
        drop(q);
        self.shared.signal();
        Ok(())
    }
    fn acknowledge_resize(&mut self, token: ResizeToken) -> Result<(), Error> {
        let mut q = self.shared.lock()?;
        if !q
            .resize
            .is_some_and(|(pending, deadline)| pending == token && native_time() < deadline)
        {
            return Err(Error::InvalidResizeToken);
        }
        q.resize = None;
        drop(q);
        self.shared.signal();
        Ok(())
    }
    fn native_surface_handle(&mut self) -> Result<Option<NativeSurfaceHandle>, Error> {
        if !self.shared.lock()?.is_live() || !self.handle.is_valid() {
            return Err(Error::WindowDestroyed);
        }
        Ok(Some(self.handle.clone()))
    }
    fn underlay_surface_handle(&mut self) -> Result<Option<NativeSurfaceHandle>, Error> {
        if !self.underlay_handle.is_valid() {
            return Err(Error::WindowDestroyed);
        }
        Ok(Some(self.underlay_handle.clone()))
    }
    fn set_native_child_views(
        &mut self,
        views: &oxiview_platform::NativeChildViews,
    ) -> Result<(), Error> {
        self.shared.geometry.stage_views(views)
    }
    fn set_underlay_rect(&mut self, rect: Option<oxiview_base::Rect>) -> Result<(), Error> {
        if !self.underlay_handle.is_valid() {
            return Err(Error::WindowDestroyed);
        }
        self.shared.geometry.stage(rect)
    }
    fn flush_platform(&mut self, commands: Vec<PlatformCommand>) -> Result<(), Error> {
        if commands.is_empty() && self.completed_input.is_none() {
            return Ok(());
        }
        if commands.iter().any(|command| {
            matches!(command, PlatformCommand::TextInput(Some(snapshot)) if !snapshot.is_valid())
        }) {
            return Err(failure("invalid text input snapshot"));
        }
        let mut q = self.shared.lock()?;
        if !q.is_live() {
            return Err(Error::WindowDestroyed);
        }
        q.platform_flushes.push_back(PlatformFlush {
            commands,
            completed_input: self.completed_input.take(),
        });
        drop(q);
        self.shared.signal();
        Ok(())
    }
    fn request_close(&mut self) -> Result<(), Error> {
        self.shared.close()
    }
}
pub(super) struct Main {
    pub(super) shared: Arc<Shared>,
    pub(super) _affinity: std::marker::PhantomData<Rc<()>>,
}
impl MainThreadWindow for Main {
    fn id(&self) -> WindowId {
        self.shared.id
    }
    fn request_close(&mut self) -> Result<(), Error> {
        self.shared.close()?;
        service();
        Ok(())
    }
}
