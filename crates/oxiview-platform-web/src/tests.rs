//! Window-free tests for the browser event queue and frame reservations.

use super::*;

#[test]
fn wake_bursts_coalesce_and_rearm_after_delivery() -> Result<(), Error> {
    let (port, mut endpoint) = BrowserPort::pair(WindowId::new(1));
    let waker = endpoint.waker();
    for _ in 0..2 {
        for _ in 0..100 {
            waker.wake()?;
            endpoint.waker().wake()?;
            endpoint.request_frame()?;
        }
        assert_eq!(endpoint.poll_event()?, Some(WindowEvent::Wake));
        assert_eq!(endpoint.poll_event()?, None);
        assert!(port.needs_frame());
    }
    drop(endpoint);
    assert!(!port.needs_frame());
    assert!(matches!(waker.wake(), Err(Error::WindowDestroyed)));
    Ok(())
}

#[test]
fn resize_rejects_superseded_and_duplicate_acknowledgements() -> Result<(), Error> {
    let (port, mut endpoint) = BrowserPort::pair(WindowId::new(2));
    for width in [55, 0] {
        let size = PhysicalSize { width, height: 22 };
        port.frame(Some((size, 1.25)), 10., 16.)?;
        assert!(!port.needs_frame());
    }
    let first = ResizeToken::new(endpoint.id(), 1);
    let latest = ResizeToken::new(endpoint.id(), 2);
    let stale = endpoint.acknowledge_resize(first);
    assert!(matches!(stale, Err(Error::InvalidResizeToken)));
    endpoint.acknowledge_resize(latest)?;
    let duplicate = endpoint.acknowledge_resize(latest);
    assert!(matches!(duplicate, Err(Error::InvalidResizeToken)));
    assert_eq!(port.counts(), (0, 1));
    Ok(())
}

#[test]
fn resize_preserves_an_armed_frame_until_the_next_regular_tick() -> Result<(), Error> {
    let (port, mut endpoint) = BrowserPort::pair(WindowId::new(5));
    endpoint.request_frame()?;
    for width in [1024, 0, 1280] {
        let size = PhysicalSize { width, height: 800 };
        port.frame(Some((size, 1.)), 10., 16.)?;
        assert!(matches!(
            endpoint.poll_event()?,
            Some(WindowEvent::ScaleFactorChanged { .. })
        ));
        let Some(WindowEvent::Resized { token, .. }) = endpoint.poll_event()? else {
            return Err(Error::OperationFailed("missing resize".into()));
        };
        endpoint.acknowledge_resize(token)?;
        // The loader suspends callbacks at zero size and resumes on resize.
        assert!(port.needs_frame());
    }
    port.frame(None, 26., 16.)?;
    assert!(matches!(
        endpoint.poll_event()?,
        Some(WindowEvent::Frame { .. })
    ));
    assert!(!port.needs_frame());
    assert_eq!(endpoint.poll_event()?, None);
    Ok(())
}

#[test]
fn endpoint_close_is_terminal_for_events_wakes_and_frames() -> Result<(), Error> {
    let (port, mut endpoint) = BrowserPort::pair(WindowId::new(3));
    let waker = endpoint.waker();
    endpoint.request_frame()?;
    endpoint.request_close()?;
    assert_eq!(endpoint.poll_event()?, Some(WindowEvent::Destroyed));
    assert!(!port.needs_frame());
    assert!(matches!(endpoint.poll_event(), Err(Error::WindowDestroyed)));
    assert!(matches!(waker.wake(), Err(Error::WindowDestroyed)));
    let frame = port.frame(None, 10., 16.);
    assert!(matches!(frame, Err(Error::WindowDestroyed)));
    Ok(())
}

#[test]
fn blocking_waits_fail_without_consuming_queued_input() -> Result<(), Error> {
    let (port, mut endpoint) = BrowserPort::pair(WindowId::new(4));
    port.push(WindowEvent::RedrawRequested)?;
    let wait = endpoint.wait_event();
    let timed = endpoint.wait_event_until(Duration::ZERO);
    assert!(matches!(wait, Err(Error::OperationFailed(_))));
    assert!(matches!(timed, Err(Error::OperationFailed(_))));
    assert_eq!(endpoint.poll_event()?, Some(WindowEvent::RedrawRequested));
    assert_eq!(port.counts(), (2, 0));
    Ok(())
}
