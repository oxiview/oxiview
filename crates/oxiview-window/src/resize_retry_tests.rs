use super::*;
use oxiview_platform::{
    Capabilities, FramePolicy, ResizeToken, WindowEndpoint, WindowId, WindowWake,
};
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
};
#[derive(Default)]
struct Observed {
    attempts: usize,
    presented: usize,
    acknowledgements: Vec<ResizeToken>,
}
struct Wake;
impl WindowWake for Wake {
    fn wake(&self) -> Result<(), oxiview_platform::Error> {
        Ok(())
    }
}
struct Endpoint {
    events: VecDeque<WindowEvent>,
    observed: Arc<Mutex<Observed>>,
    requests: usize,
}
impl WindowEndpoint for Endpoint {
    fn id(&self) -> WindowId {
        WindowId::new(1)
    }
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            frame_policies: vec![oxiview_platform::FramePolicyKind::OnDemand],
            native_surface: false,
            native_child_views: false,
            underlay_surface: false,
            system_preferences: vec![],
            desktop: Default::default(),
        }
    }
    fn now(&self) -> Duration {
        Duration::ZERO
    }
    fn waker(&self) -> WindowWaker {
        WindowWaker::new(Arc::new(Wake))
    }
    fn wait_event(&mut self) -> Result<WindowEvent, oxiview_platform::Error> {
        self.events
            .pop_front()
            .ok_or(oxiview_platform::Error::EventChannelClosed)
    }
    fn wait_event_until(
        &mut self,
        _: Duration,
    ) -> Result<Option<WindowEvent>, oxiview_platform::Error> {
        self.wait_event().map(Some)
    }
    fn poll_event(&mut self) -> Result<Option<WindowEvent>, oxiview_platform::Error> {
        Ok(self.events.pop_front())
    }
    fn request_frame(&mut self) -> Result<(), oxiview_platform::Error> {
        let observed = self.observed.lock().unwrap();
        if self.requests == 0 {
            assert_eq!(observed.attempts, 1);
            assert_eq!(observed.presented, 0);
            assert!(observed.acknowledgements.is_empty());
        }
        self.requests += 1;
        Ok(())
    }
    fn set_frame_policy(&mut self, policy: FramePolicy) -> Result<(), oxiview_platform::Error> {
        if self.capabilities().supports_frame_policy(policy) {
            Ok(())
        } else {
            Err(oxiview_platform::Error::UnsupportedFramePolicy(policy))
        }
    }
    fn acknowledge_resize(&mut self, token: ResizeToken) -> Result<(), oxiview_platform::Error> {
        let mut observed = self.observed.lock().unwrap();
        assert_eq!(observed.attempts, 2);
        assert_eq!(observed.presented, 1);
        observed.acknowledgements.push(token);
        Ok(())
    }
    fn native_surface_handle(
        &mut self,
    ) -> Result<Option<oxiview_base::NativeSurfaceHandle>, oxiview_platform::Error> {
        Ok(None)
    }
    fn request_close(&mut self) -> Result<(), oxiview_platform::Error> {
        Ok(())
    }
}
#[test]
fn rejected_window_policy_restores_scheduler_before_propagating_error() {
    let mut endpoint = Endpoint {
        events: VecDeque::new(),
        observed: Arc::default(),
        requests: 0,
    };
    let runtime = window_runtime::WindowRuntime::new(endpoint.waker(), Default::default()).unwrap();
    let mut scheduler = runtime.scheduler();
    let mut state =
        turn::WindowLoop::new(&mut endpoint, &mut App(Arc::default()), &runtime).unwrap();
    scheduler.set_frame_policy(FramePolicy::ContinuousWindow);
    assert!(matches!(
        state.schedule(&mut endpoint, &runtime),
        Err(Error::Platform(
            oxiview_platform::Error::UnsupportedFramePolicy(FramePolicy::ContinuousWindow)
        ))
    ));
    assert_eq!(scheduler.frame_policy(), FramePolicy::OnDemand);
    assert!(!scheduler.frame());
    assert_eq!(state.schedule(&mut endpoint, &runtime).unwrap(), None);
}

struct App(Arc<Mutex<Observed>>);
impl Application for App {
    fn event(
        &mut self,
        event: &WindowEvent,
        scheduler: &mut Scheduler,
        _: &WindowWaker,
    ) -> Result<(), Error> {
        if matches!(event, WindowEvent::Wake) {
            scheduler.request_at(Duration::ZERO);
        }
        Ok(())
    }
    fn paint(&mut self, _: FrameTiming, _: PhysicalSize, _: f64) -> Result<PaintedScene, Error> {
        let mut scene = Scene::new();
        let root = scene
            .insert(None, 0, oxiview_scene::NodeKind::Opacity(1.0))
            .unwrap();
        Ok(PaintedScene {
            scene,
            root,
            native_views: Default::default(),
            underlay: None,
        })
    }
    fn presented(&mut self, _: Option<LatencyRecord>) {
        self.0.lock().unwrap().presented += 1;
    }
}
struct Skipper(Arc<Mutex<Observed>>);
impl Presenter for Skipper {
    fn configure(&mut self, _: PhysicalSize, _: f64, _: bool) -> Result<(), Error> {
        Ok(())
    }
    fn present(&mut self, _: &PaintedScene) -> Result<PresentationOutcome, Error> {
        let mut state = self.0.lock().unwrap();
        state.attempts += 1;
        Ok(if state.attempts == 1 {
            PresentationOutcome::Skipped
        } else {
            PresentationOutcome::Presented
        })
    }
}

#[test]
fn resize_token_waits_for_a_presented_retry() {
    assert_eq!(requests_after_retry([]), 1);
}

#[test]
fn blocking_turn_due_timer_arms_a_frame_despite_queued_events() {
    // Wake arms an already-due timer. A subsequent event takes precedence
    // over the timeout, and there is no empty wait before terminal delivery.
    assert_eq!(
        requests_after_retry([
            WindowEvent::Wake,
            WindowEvent::PointerLeft {
                timestamp: Duration::ZERO
            }
        ]),
        2
    );
}

fn requests_after_retry(events: impl IntoIterator<Item = WindowEvent>) -> usize {
    let token = ResizeToken::new(WindowId::new(1), 1);
    let observed = Arc::new(Mutex::new(Observed::default()));
    let mut endpoint = Endpoint {
        requests: 0,
        observed: observed.clone(),
        events: VecDeque::from([
            WindowEvent::Resized {
                display_sync: false,
                physical_size: PhysicalSize {
                    width: 10,
                    height: 10,
                },
                scale_factor: 1.0,
                token,
                predicted_presentation_timestamp: Duration::from_millis(10),
                refresh_interval: Duration::from_millis(10),
            },
            WindowEvent::Frame {
                predicted_presentation_timestamp: Duration::from_millis(20),
                refresh_interval: Duration::from_millis(10),
            },
        ]),
    };
    endpoint.events.extend(events);
    endpoint.events.push_back(WindowEvent::Destroyed);
    window_loop(
        &mut endpoint,
        &mut App(observed.clone()),
        &mut Skipper(observed.clone()),
    )
    .unwrap();
    assert_eq!(observed.lock().unwrap().acknowledgements, vec![token]);
    endpoint.requests
}
