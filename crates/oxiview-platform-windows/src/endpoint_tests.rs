//! Deterministic tests run on every host. Time advances explicitly.

use super::*;
use std::sync::atomic::{AtomicU64, Ordering};

const MILLIS: Duration = Duration::from_millis(1);
const SIZE: PhysicalSize = PhysicalSize {
    width: 300,
    height: 180,
};

#[derive(Default)]
struct Time(AtomicU64);
impl Clock for Time {
    fn now(&self) -> Duration {
        Duration::from_millis(self.0.load(Ordering::Acquire))
    }
}

fn setup() -> (Arc<Time>, Arc<Shared>, Endpoint) {
    let clock = Arc::new(Time::default());
    let shared = Arc::new(Shared::new(
        WindowId::new(42),
        clock.clone(),
        Arc::new(|| {}),
    ));
    let endpoint = Endpoint::new(
        shared.clone(),
        None,
        Capabilities {
            frame_policies: vec![FramePolicyKind::OnDemand, FramePolicyKind::ContinuousWindow],
            native_surface: false,
            underlay_surface: false,
            native_child_views: false,
            system_preferences: vec![],
            desktop: Default::default(),
        },
        SystemPreferences::default(),
    );
    (clock, shared, endpoint)
}

#[test]
fn resize_expired_superseded_and_foreign_tokens_are_rejected() -> Result<(), Error> {
    let (clock, shared, mut endpoint) = setup();
    let token = ResizeToken::new(endpoint.id(), 1);
    let second = ResizeToken::new(endpoint.id(), 2);
    let foreign = ResizeToken::new(WindowId::new(41), 2);
    shared.emit(WindowEvent::ScaleFactorChanged { scale_factor: 1.5 }, false);
    shared.resize(token, MILLIS, SIZE, 1.5);
    assert!(shared.waiting(token));
    assert!(matches!(
        endpoint.wait_event()?,
        WindowEvent::ScaleFactorChanged { .. }
    ));
    assert!(matches!(
        endpoint.wait_event()?,
        WindowEvent::Resized {
            physical_size: SIZE,
            ..
        }
    ));
    shared.resize(second, MILLIS, SIZE, 1.5);
    for bad in [token, foreign] {
        assert!(matches!(
            endpoint.acknowledge_resize(bad),
            Err(Error::InvalidResizeToken)
        ));
    }
    assert!(!shared.expire(token));
    clock.0.store(1, Ordering::Release);
    assert!(matches!(
        endpoint.acknowledge_resize(second),
        Err(Error::InvalidResizeToken)
    ));
    assert!(shared.expire(second));
    assert!(!shared.waiting(second));
    let third = ResizeToken::new(endpoint.id(), 3);
    shared.resize(
        third,
        2 * MILLIS,
        PhysicalSize {
            width: 0,
            height: 180,
        },
        1.5,
    );
    endpoint.acknowledge_resize(third)?;
    assert!(matches!(
        endpoint.acknowledge_resize(third),
        Err(Error::InvalidResizeToken)
    ));
    endpoint.request_frame()?;
    assert_eq!(endpoint.frame_timeout(), None);
    Ok(())
}

#[test]
fn wake_burst_coalesces_until_dequeue_and_retires_at_close() -> Result<(), Error> {
    let (_, shared, mut endpoint) = setup();
    let count = Arc::new(AtomicU64::default());
    let notifications = count.clone();
    endpoint.set_event_notifier(Arc::new(move || {
        notifications.fetch_add(1, Ordering::Relaxed);
    }))?;
    let waker = endpoint.waker();
    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| assert!(waker.wake().is_ok()));
        }
    });
    assert_eq!(count.load(Ordering::Relaxed), 2);
    assert_eq!(
        endpoint.wait_event_until(Duration::ZERO)?,
        Some(WindowEvent::Wake)
    );
    assert_eq!(endpoint.wait_event_until(Duration::ZERO)?, None);
    waker.wake()?;
    waker.presentation_ready()?;
    assert_eq!(endpoint.poll_event()?, Some(WindowEvent::Wake));
    assert_eq!(endpoint.wait_event()?, WindowEvent::PresentationReady);
    let mut main = Main(shared.clone());
    main.request_close()?;
    assert!(shared.closing());
    shared.destroy();
    shared.destroy();
    shared.emit(WindowEvent::RedrawRequested, false);
    assert!(matches!(waker.wake(), Err(Error::WindowDestroyed)));
    assert_eq!(endpoint.wait_event()?, WindowEvent::Destroyed);
    assert!(matches!(
        endpoint.wait_event_until(Duration::ZERO),
        Err(Error::WindowDestroyed)
    ));
    drop(endpoint);
    assert!(shared.detached());
    Ok(())
}

#[test]
fn input_empty_flush_releases_only_the_captured_turn() -> Result<(), Error> {
    let (_, shared, mut endpoint) = setup();
    shared.emit(
        WindowEvent::PointerLeft {
            timestamp: Duration::ZERO,
        },
        true,
    );
    endpoint.wait_event()?;
    endpoint.flush_platform(vec![])?;
    endpoint.flush_platform(vec![])?;
    let mut flushes = shared.take_flushes();
    assert_eq!(flushes.len(), 1);
    assert!(
        flushes
            .pop_front()
            .is_some_and(|f| f.input && f.commands.is_empty())
    );
    let waker = endpoint.waker();
    drop(endpoint);
    assert!(matches!(waker.wake(), Err(Error::WindowDestroyed)));
    Ok(())
}

#[test]
fn frames_coalesce_and_follow_the_shared_clock() -> Result<(), Error> {
    let (clock, shared, mut endpoint) = setup();
    shared.display(8 * MILLIS, Duration::ZERO);
    shared.resize(ResizeToken::new(endpoint.id(), 1), 10 * MILLIS, SIZE, 1.0);
    endpoint.wait_event()?;
    assert_eq!(endpoint.poll_event()?, None);
    endpoint.request_frame()?;
    endpoint.request_frame()?;
    assert!(
        matches!(endpoint.poll_event()?,Some(WindowEvent::Frame{predicted_presentation_timestamp,..}) if predicted_presentation_timestamp==8*MILLIS)
    );
    assert_eq!(endpoint.frame_timeout(), None);
    endpoint.set_frame_policy(FramePolicy::ContinuousWindow)?;
    assert_eq!(endpoint.frame_timeout(), Some(8 * MILLIS));
    assert_eq!(endpoint.poll_event()?, None);
    clock.0.store(8, Ordering::Release);
    assert!(matches!(
        endpoint.poll_event()?,
        Some(WindowEvent::Frame { .. })
    ));
    endpoint.set_frame_policy(FramePolicy::OnDemand)?;
    assert_eq!(endpoint.frame_timeout(), None);
    Ok(())
}

#[test]
fn frames_cancel_only_automatic_opportunities_before_delivery() -> Result<(), Error> {
    let (clock, shared, mut endpoint) = setup();
    shared.display(8 * MILLIS, Duration::ZERO);
    shared.resize(ResizeToken::new(endpoint.id(), 1), 10 * MILLIS, SIZE, 1.0);
    endpoint.set_frame_policy(FramePolicy::ContinuousWindow)?;
    endpoint.wait_event()?;
    endpoint.set_frame_policy(FramePolicy::OnDemand)?;
    assert_eq!(endpoint.poll_event()?, None);
    endpoint.set_frame_policy(FramePolicy::ContinuousWindow)?;
    clock.0.store(8, Ordering::Release);
    endpoint.waker().wake()?;
    assert_eq!(endpoint.wait_event()?, WindowEvent::Wake);
    endpoint.request_frame()?;
    endpoint.set_frame_policy(FramePolicy::OnDemand)?;
    clock.0.store(32, Ordering::Release);
    assert!(matches!(
        endpoint.poll_event()?,
        Some(WindowEvent::Frame { .. })
    ));
    assert_eq!(endpoint.poll_event()?, None);
    Ok(())
}
