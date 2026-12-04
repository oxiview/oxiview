use super::turn::{Frame, produce};
use super::*;
use oxiview_platform::WindowId;
fn timing(kind: FrameKind) -> FrameTiming {
    FrameTiming {
        predicted_presentation_timestamp: Duration::from_millis(20),
        refresh_interval: Duration::from_millis(10),
        kind,
    }
}
#[test]
fn idle_invalidation_redraw_and_coalescing() {
    let mut s = Scheduler::default();
    assert_eq!(s.schedule(), Schedule::default());
    s.invalidate();
    assert!(s.schedule().request_frame);
    s.redraw();
    assert!(!s.schedule().request_frame);
    assert!(s.frame());
    assert_eq!(
        s.produced(timing(FrameKind::Vsync), Duration::from_millis(10)),
        None
    );
    assert_eq!(s.schedule(), Schedule::default());
    assert!(!s.frame());
    s.redraw();
    assert!(s.schedule().request_frame);
}
#[test]
fn earliest_deadline_expires_once() {
    let mut s = Scheduler::default();
    s.request_at(Duration::from_millis(30));
    s.request_at(Duration::from_millis(10));
    assert_eq!(s.schedule().deadline, Some(Duration::from_millis(10)));
    s.deadline_reached(Duration::from_millis(9));
    assert!(!s.schedule().request_frame);
    s.deadline_reached(Duration::from_millis(10));
    assert_eq!(
        s.schedule(),
        Schedule {
            request_frame: true,
            deadline: None
        }
    );
}
#[test]
fn resize_consumes_input_without_duplicate_vsync_and_zero_suspends() {
    let mut s = Scheduler::default();
    s.invalidate();
    s.input(Duration::from_millis(8));
    s.input(Duration::from_millis(3));
    assert!(s.schedule().request_frame);
    assert!(s.resize(PhysicalSize {
        width: 8,
        height: 8
    }));
    let record = s.produced(timing(FrameKind::Resize), Duration::from_millis(10));
    assert_eq!(
        record.map(|r| r.latency()),
        Some(Some(Duration::from_millis(17)))
    );
    assert!(!s.frame());
    assert!(!s.resize(PhysicalSize {
        width: 0,
        height: 8
    }));
    s.request_at(Duration::ZERO);
    s.input(Duration::from_millis(6));
    assert_eq!(s.schedule(), Schedule::default());
    assert!(!s.frame());
    assert!(s.resize(PhysicalSize {
        width: 8,
        height: 8
    }));
    assert!(
        s.produced(timing(FrameKind::Resize), Duration::from_millis(10))
            .is_some()
    );
    assert!(
        s.produced(timing(FrameKind::Vsync), Duration::from_millis(10))
            .is_none()
    );
}
#[test]
fn input_that_does_not_invalidate_is_not_attributed() {
    let mut s = Scheduler::default();
    s.input(Duration::from_millis(1));
    s.invalidate();
    s.input(Duration::from_millis(5));
    let record = s.produced(timing(FrameKind::Vsync), Duration::from_millis(10));
    assert_eq!(
        record.map(|r| r.input_capture_timestamp),
        Some(Duration::from_millis(5))
    );
}

struct LatencyApp {
    records: Vec<Option<LatencyRecord>>,
}
impl Application for LatencyApp {
    fn event(&mut self, _: &WindowEvent, _: &mut Scheduler, _: &WindowWaker) -> Result<(), Error> {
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
    fn presented(&mut self, record: Option<LatencyRecord>) {
        self.records.push(record);
    }
}
struct Skipper(bool);
impl Presenter for Skipper {
    fn configure(&mut self, _: PhysicalSize, _: f64, _: bool) -> Result<(), Error> {
        Ok(())
    }
    fn present(&mut self, _: &PaintedScene) -> Result<PresentationOutcome, Error> {
        Ok(if std::mem::take(&mut self.0) {
            PresentationOutcome::Skipped
        } else {
            PresentationOutcome::Presented
        })
    }
}

#[test]
fn skipped_frame_retains_input_and_rearms_until_presented() {
    for kind in [FrameKind::Resize, FrameKind::Vsync] {
        let mut scheduler = Scheduler::default();
        let size = PhysicalSize {
            width: 10,
            height: 10,
        };
        scheduler.resize(size);
        scheduler.input(Duration::from_millis(3));
        if kind == FrameKind::Vsync {
            assert!(scheduler.schedule().request_frame);
            assert!(scheduler.frame());
        }
        let mut app = LatencyApp {
            records: Vec::new(),
        };
        let mut presenter = Skipper(true);
        assert_eq!(
            produce(
                || Duration::from_millis(10),
                &mut app,
                &mut presenter,
                &mut scheduler,
                Frame {
                    window_id: WindowId::new(1),
                    timing: timing(kind),
                    size,
                    scale: 1.0
                },
            )
            .unwrap(),
            PresentationOutcome::Skipped
        );
        assert!(app.records.is_empty());
        assert!(scheduler.schedule().request_frame);
        assert!(scheduler.frame());
        assert_eq!(
            produce(
                || Duration::from_millis(10),
                &mut app,
                &mut presenter,
                &mut scheduler,
                Frame {
                    window_id: WindowId::new(1),
                    timing: timing(FrameKind::Vsync),
                    size,
                    scale: 1.0
                },
            )
            .unwrap(),
            PresentationOutcome::Presented
        );
        assert_eq!(app.records.len(), 1);
        assert_eq!(
            app.records[0].unwrap().input_capture_timestamp,
            Duration::from_millis(3)
        );
        assert_eq!(scheduler.schedule(), Schedule::default());
    }
}

#[test]
fn cancel_timed_request_preserves_dirty_and_armed_work() {
    let mut scheduler = Scheduler::default();
    scheduler.request_at(Duration::from_millis(20));
    scheduler.cancel_timed_request();
    assert_eq!(scheduler.schedule().deadline, None);
    scheduler.deadline_reached(Duration::from_millis(20));
    assert!(!scheduler.schedule().request_frame);

    scheduler.invalidate();
    scheduler.request_at(Duration::from_millis(40));
    assert!(scheduler.schedule().request_frame);
    scheduler.cancel_timed_request();
    let schedule = scheduler.schedule();
    assert!(!schedule.request_frame);
    assert_eq!(schedule.deadline, None);
    assert!(scheduler.frame());
}
