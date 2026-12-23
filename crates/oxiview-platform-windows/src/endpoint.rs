//! Shared window queue. An event and its wake flag change under the same lock.
//! Display deadlines also drive shared-thread polling during a modal system loop.

use oxiview_base::{Clock, NativeSurfaceHandle};
use oxiview_platform::*;
use std::{
    collections::VecDeque,
    sync::{Arc, Condvar, Mutex, MutexGuard},
    time::Duration,
};

pub(crate) type Signal = Arc<dyn Fn() + Send + Sync>;

pub(crate) struct Shared {
    pub(crate) id: WindowId,
    clock: Arc<dyn Clock + Send + Sync>,
    signal: Signal,
    queue: Mutex<Queue>,
    ready: Condvar,
}

pub(crate) struct Flush {
    pub(crate) commands: Vec<PlatformCommand>,
    pub(crate) input: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Life {
    Open,
    Closing,
    Destroyed,
    Detached,
}

struct Queue {
    life: Life,
    events: VecDeque<(WindowEvent, bool)>,
    flushes: VecDeque<Flush>,
    notify: Option<Signal>,
    pending_wake: bool,
    resize: Option<(ResizeToken, Duration)>,
    display: Display,
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum FrameState {
    #[default]
    Idle,
    Requested,
    QueuedAutomatic,
    QueuedRequested,
}

#[derive(Default)]
struct Display {
    policy: FramePolicy,
    frame: FrameState,
    hidden: bool,
    drawable: bool,
    interval: Duration,
    anchor: Duration,
    next: Duration,
}

impl Display {
    fn deadline(&self) -> Option<Duration> {
        let wants = match self.frame {
            FrameState::Requested => true,
            FrameState::Idle => self.policy.is_continuous(),
            _ => false,
        };
        (self.drawable && !self.hidden && wants).then_some(self.next)
    }

    fn predict(&self, now: Duration) -> Duration {
        let elapsed = now.saturating_sub(self.anchor);
        let offset = elapsed.as_nanos() % self.interval.as_nanos().max(1);
        now.saturating_add(
            self.interval
                .saturating_sub(Duration::from_nanos(offset as u64)),
        )
    }

    fn poll(&mut self, now: Duration) -> Option<WindowEvent> {
        if self.deadline()? > now {
            return None;
        }
        let predicted = self.predict(now);
        self.next = predicted;
        self.frame = if self.frame == FrameState::Requested {
            FrameState::QueuedRequested
        } else {
            FrameState::QueuedAutomatic
        };
        Some(WindowEvent::Frame {
            predicted_presentation_timestamp: predicted,
            refresh_interval: self.interval,
        })
    }
}

impl Queue {
    fn ensure_open(&self) -> Result<(), Error> {
        if self.life == Life::Open {
            Ok(())
        } else {
            Err(Error::WindowDestroyed)
        }
    }

    fn timeout(&self, now: Duration, deadline: Option<Duration>) -> Option<Duration> {
        deadline
            .into_iter()
            .chain(self.display.deadline())
            .min()
            .map(|at| at.saturating_sub(now))
    }
}

impl Shared {
    pub(crate) fn new(id: WindowId, clock: Arc<dyn Clock + Send + Sync>, signal: Signal) -> Self {
        Self {
            id,
            clock,
            signal,
            queue: Mutex::new(Queue {
                life: Life::Open,
                events: VecDeque::new(),
                flushes: VecDeque::new(),
                notify: None,
                pending_wake: false,
                resize: None,
                display: Display {
                    interval: Duration::from_secs_f64(1.0 / 60.0),
                    ..Display::default()
                },
            }),
            ready: Condvar::new(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(|err| err.into_inner())
    }

    pub(crate) fn now(&self) -> Duration {
        self.clock.now()
    }

    fn notify(&self, q: &Queue) {
        self.ready.notify_all();
        if let Some(notify) = &q.notify {
            notify();
        }
    }

    pub(crate) fn emit(&self, event: WindowEvent, input: bool) {
        let mut q = self.lock();
        if q.life == Life::Open {
            if let WindowEvent::VisibilityChanged { visible, .. } = event {
                q.display.hidden = !visible;
            }
            q.events.push_back((event, input));
            self.notify(&q);
        }
    }

    pub(crate) fn display(&self, interval: Duration, anchor: Duration) {
        let mut q = self.lock();
        q.display.interval = interval;
        q.display.anchor = anchor;
        q.display.next = anchor;
        self.notify(&q);
    }

    pub(crate) fn resize(
        &self,
        token: ResizeToken,
        deadline: Duration,
        physical_size: PhysicalSize,
        scale_factor: f64,
    ) {
        let mut q = self.lock();
        if q.life != Life::Open {
            return;
        }
        q.resize = Some((token, deadline));
        q.display.drawable = physical_size.width > 0 && physical_size.height > 0;
        let event = WindowEvent::Resized {
            token,
            physical_size,
            scale_factor,
            display_sync: false,
            predicted_presentation_timestamp: q.display.predict(self.now()),
            refresh_interval: q.display.interval,
        };
        q.events.push_back((event, false));
        self.notify(&q);
    }

    pub(crate) fn waiting(&self, token: ResizeToken) -> bool {
        let q = self.lock();
        q.life == Life::Open && q.resize.is_some_and(|(pending, _)| pending == token)
    }

    pub(crate) fn expire(&self, token: ResizeToken) -> bool {
        let mut q = self.lock();
        if q.resize.is_some_and(|(pending, _)| pending == token) {
            q.resize = None;
            return true;
        }
        false
    }

    pub(crate) fn take_flushes(&self) -> VecDeque<Flush> {
        std::mem::take(&mut self.lock().flushes)
    }

    pub(crate) fn close(&self) {
        let mut q = self.lock();
        if q.life == Life::Open {
            q.life = Life::Closing;
            q.display.drawable = false;
            drop(q);
            (self.signal)();
        }
    }

    pub(crate) fn closing(&self) -> bool {
        self.lock().life != Life::Open
    }
    pub(crate) fn detached(&self) -> bool {
        self.lock().life == Life::Detached
    }

    pub(crate) fn destroy(&self) {
        let mut q = self.lock();
        if matches!(q.life, Life::Detached | Life::Destroyed) {
            return;
        }
        q.life = Life::Destroyed;
        q.events.clear();
        q.flushes.clear();
        q.display.drawable = false;
        q.resize = None;
        q.events.push_back((WindowEvent::Destroyed, false));
        self.notify(&q);
    }
}

impl WindowWake for Shared {
    fn wake(&self) -> Result<(), Error> {
        let mut q = self.lock();
        q.ensure_open()?;
        if !q.pending_wake {
            q.events.push_back((WindowEvent::Wake, false));
            q.pending_wake = true;
            self.notify(&q);
        }
        Ok(())
    }
    fn presentation_ready(&self) -> Result<(), Error> {
        let mut q = self.lock();
        q.ensure_open()?;
        q.events.push_back((WindowEvent::PresentationReady, false));
        self.notify(&q);
        Ok(())
    }
}

pub(crate) struct Main(pub(crate) Arc<Shared>);

impl MainThreadWindow for Main {
    fn id(&self) -> WindowId {
        self.0.id
    }
    fn request_close(&mut self) -> Result<(), Error> {
        self.0.close();
        Ok(())
    }
}

pub(crate) struct Endpoint {
    shared: Arc<Shared>,
    handle: Option<NativeSurfaceHandle>,
    capabilities: Capabilities,
    preferences: SystemPreferences,
    input: bool,
}

impl Endpoint {
    pub(crate) fn new(
        shared: Arc<Shared>,
        handle: Option<NativeSurfaceHandle>,
        capabilities: Capabilities,
        preferences: SystemPreferences,
    ) -> Self {
        Self {
            shared,
            handle,
            capabilities,
            preferences,
            input: false,
        }
    }
    fn receive(
        &mut self,
        block: bool,
        deadline: Option<Duration>,
    ) -> Result<Option<WindowEvent>, Error> {
        let mut q = self.shared.lock();
        loop {
            let now = self.now();
            if q.life == Life::Open
                && let Some(frame) = q.display.poll(now)
            {
                q.events.push_back((frame, false));
            }
            if let Some((event, input)) = q.events.pop_front() {
                if event == WindowEvent::Wake {
                    q.pending_wake = false;
                }
                if matches!(event, WindowEvent::Frame { .. }) {
                    q.display.frame = FrameState::Idle;
                }
                self.input |= input;
                return Ok(Some(event));
            }
            if matches!(q.life, Life::Destroyed | Life::Detached) {
                return Err(Error::WindowDestroyed);
            }
            if !block || deadline.is_some_and(|d| d <= now) {
                return Ok(None);
            }
            q = match q.timeout(now, deadline) {
                Some(timeout) => {
                    self.shared
                        .ready
                        .wait_timeout(q, timeout)
                        .unwrap_or_else(|e| e.into_inner())
                        .0
                }
                None => self.shared.ready.wait(q).unwrap_or_else(|e| e.into_inner()),
            };
        }
    }
}

impl Drop for Endpoint {
    fn drop(&mut self) {
        let mut q = self.shared.lock();
        q.life = Life::Detached;
        q.events.clear();
        q.flushes.clear();
        let previous = q.notify.take();
        drop(q);
        drop(previous);
        (self.shared.signal)();
    }
}

impl WindowEndpoint for Endpoint {
    fn id(&self) -> WindowId {
        self.shared.id
    }
    fn capabilities(&self) -> Capabilities {
        self.capabilities.clone()
    }
    fn editor_capabilities(&self) -> EditorCapabilities {
        EditorCapabilities::all()
    }
    fn preferences(&self) -> SystemPreferences {
        self.preferences
    }
    fn clock(&self) -> Option<Arc<dyn Clock + Send + Sync>> {
        Some(self.shared.clock.clone())
    }
    fn now(&self) -> Duration {
        self.shared.now()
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
    fn waker(&self) -> WindowWaker {
        WindowWaker::new(self.shared.clone())
    }
    fn set_event_notifier(&mut self, notify: Signal) -> Result<(), Error> {
        let previous = self.shared.lock().notify.replace(notify.clone());
        drop(previous);
        notify();
        Ok(())
    }
    fn frame_timeout(&self) -> Option<Duration> {
        self.shared.lock().timeout(self.now(), None)
    }
    fn request_frame(&mut self) -> Result<(), Error> {
        let mut q = self.shared.lock();
        q.ensure_open()?;
        q.display.frame = match q.display.frame {
            FrameState::Idle | FrameState::Requested => FrameState::Requested,
            _ => FrameState::QueuedRequested,
        };
        Ok(())
    }
    fn set_frame_policy(&mut self, policy: FramePolicy) -> Result<(), Error> {
        let mut q = self.shared.lock();
        q.ensure_open()?;
        if !self.capabilities.supports_frame_policy(policy) {
            return Err(Error::UnsupportedFramePolicy(policy));
        }
        if !policy.is_continuous() && q.display.frame == FrameState::QueuedAutomatic {
            q.events
                .retain(|(event, _)| !matches!(event, WindowEvent::Frame { .. }));
            q.display.frame = FrameState::Idle;
        }
        q.display.policy = policy;
        Ok(())
    }
    fn acknowledge_resize(&mut self, token: ResizeToken) -> Result<(), Error> {
        let mut q = self.shared.lock();
        if q.life != Life::Open
            || !q
                .resize
                .is_some_and(|(pending, deadline)| pending == token && self.now() < deadline)
        {
            return Err(Error::InvalidResizeToken);
        }
        q.resize = None;
        drop(q);
        (self.shared.signal)();
        Ok(())
    }
    fn native_surface_handle(&mut self) -> Result<Option<NativeSurfaceHandle>, Error> {
        self.shared.lock().ensure_open()?;
        Ok(self.handle.clone())
    }
    fn flush_platform(&mut self, commands: Vec<PlatformCommand>) -> Result<(), Error> {
        if commands.is_empty() && !self.input {
            return Ok(());
        }
        if commands
            .iter()
            .any(|c| matches!(c,PlatformCommand::TextInput(Some(snapshot)) if !snapshot.is_valid()))
        {
            return Err(Error::OperationFailed("invalid text input snapshot".into()));
        }
        let mut q = self.shared.lock();
        // A terminal event can race the last turn. Its commands are obsolete.
        if q.life == Life::Open {
            q.flushes.push_back(Flush {
                commands,
                input: std::mem::take(&mut self.input),
            });
            drop(q);
            (self.shared.signal)();
        }
        Ok(())
    }
    fn request_close(&mut self) -> Result<(), Error> {
        self.shared.close();
        Ok(())
    }
}

#[cfg(test)]
#[path = "endpoint_tests.rs"]
mod tests;
