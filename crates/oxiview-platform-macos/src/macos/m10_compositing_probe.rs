//! Exercises independent Metal presentation, AVKit child geometry, responder handoff and playback.

mod drawing;
mod video;

use super::{MacOsPlatform, Native, failure, find, presentation_probe::Feedback};
use drawing::{Canvas, produce};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use oxiview_base::{Rect, Size};
use oxiview_platform::{
    Error, EventLoopDispatcher, FramePolicy, Platform, WindowAttributes, WindowEndpoint,
    WindowEvent,
};
use std::{
    sync::{Arc, mpsc},
    thread,
    time::Duration,
};

const INITIAL: Rect = Rect::new(8.0, 18.0, 220.0, 140.0);
const MOVED: Rect = Rect::new(29.0, 37.0, 250.0, 164.0);
const RESIZED: Rect = Rect::new(15.0, 23.0, 310.0, 182.0);

/// Opens a native diagnostic window. Run on the main thread after owner readiness.
pub fn diagnostic_m10_compositing_probe() -> Result<(), Error> {
    let mut worker = None;
    MacOsPlatform::default()
        .with_diagnostics()
        .with_metal_drawables()
        .run(|context| {
            let window = context.create_window(WindowAttributes {
                title: "M10 Compositing".into(),
                logical_size: Size::new(360.0, 220.0),
                resize_timeout: Duration::from_secs(2),
            })?;
            let native = find(window.main.id()).ok_or_else(|| failure("missing probe window"))?;
            let device = objc2_metal::MTLCreateSystemDefaultDevice()
                .ok_or_else(|| failure("missing Metal device"))?;
            native.layer.setDevice(Some(&device));
            native.chrome.underlay.layer.setDevice(Some(&device));
            native.chrome.underlay.layer.setDisplaySyncEnabled(true);
            let feedback = native.chrome.underlay.feedback.clone();
            let dispatch = context.dispatcher()?;
            worker = Some(
                thread::Builder::new()
                    .name("m10-ui".into())
                    .spawn(move || {
                        objc2::rc::autoreleasepool(|_| {
                            exercise(window.endpoint, dispatch, feedback)
                        })
                    })
                    .map_err(|e| Error::OperationFailed(e.to_string()))?,
            );
            Ok(())
        })?;
    worker
        .ok_or_else(|| failure("missing UI worker"))?
        .join()
        .map_err(|_| failure("UI worker unwound"))?
}

fn exercise(
    mut endpoint: Box<dyn WindowEndpoint>,
    dispatch: EventLoopDispatcher,
    feedback: Arc<Feedback>,
) -> Result<(), Error> {
    endpoint.set_frame_policy(FramePolicy::OnDemand)?;
    let canvas = Canvas::new(
        endpoint
            .native_surface_handle()?
            .ok_or_else(|| failure("missing UI surface"))?,
    )?;
    present_opportunity(&mut *endpoint, &canvas)?;
    endpoint.set_underlay_rect(Some(INITIAL))?;
    endpoint.request_frame()?;
    let interval = present_opportunity(&mut *endpoint, &canvas)?;
    let handle = endpoint
        .underlay_surface_handle()?
        .ok_or_else(|| failure("missing underlay surface"))?;
    let wake = endpoint.waker();
    let producer = thread::Builder::new()
        .name("m10-producer".into())
        .spawn(move || {
            let result = objc2::rc::autoreleasepool(|_| produce(handle, interval, &feedback));
            let _ = wake.wake();
            result
        })
        .map_err(|e| Error::OperationFailed(e.to_string()))?;
    // Keep the UI event loop servicing normal demand throughout the producer interval.
    let mut submissions = 0;
    loop {
        match endpoint.wait_event()? {
            WindowEvent::Wake => break,
            WindowEvent::RedrawRequested => endpoint.request_frame()?,
            WindowEvent::Frame {
                predicted_presentation_timestamp,
                ..
            } => {
                submissions += usize::from(canvas.present(Some(predicted_presentation_timestamp))?);
            }
            WindowEvent::Resized { token, .. } => {
                submissions += usize::from(canvas.present(None)?);
                endpoint.acknowledge_resize(token)?;
            }
            WindowEvent::Destroyed => return Err(Error::WindowDestroyed),
            _ => {}
        }
    }
    producer.join().map_err(|_| failure("producer unwound"))??;
    if submissions != 0 {
        return Err(failure(
            "on-demand UI submitted during independent presentation",
        ));
    }
    let video = video::exercise(&mut *endpoint, &canvas, &dispatch)?;
    endpoint.set_underlay_rect(Some(MOVED))?;
    endpoint.request_frame()?;
    present_opportunity(&mut *endpoint, &canvas)?;
    resize_probe(&mut *endpoint, &canvas, dispatch, video)?;
    endpoint.request_close()
}

fn present_opportunity(
    endpoint: &mut dyn WindowEndpoint,
    canvas: &Canvas,
) -> Result<Duration, Error> {
    loop {
        match endpoint.wait_event()? {
            WindowEvent::Resized { token, .. } => {
                if !canvas.present(None)? {
                    return Err(failure("resize presentation missed"));
                }
                endpoint.acknowledge_resize(token)?;
            }
            WindowEvent::RedrawRequested => endpoint.request_frame()?,
            WindowEvent::Frame {
                predicted_presentation_timestamp,
                refresh_interval,
            } => {
                if canvas.present(Some(predicted_presentation_timestamp))? {
                    return Ok(refresh_interval);
                }
                endpoint.request_frame()?;
            }
            WindowEvent::Destroyed => return Err(Error::WindowDestroyed),
            _ => {}
        }
    }
}

fn resize_probe(
    endpoint: &mut dyn WindowEndpoint,
    canvas: &Canvas,
    dispatch: EventLoopDispatcher,
    video: video::Video,
) -> Result<(), Error> {
    // Each resize handshake samples the placement selected before the AppKit callback.
    let live = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let live_callback = live.clone();
    let check = video.clone();
    let id = endpoint.id();
    let wake = endpoint.waker();
    let (done, report) = mpsc::channel();
    dispatch.dispatch(move |_| {
        let result = find(id).ok_or(Error::WindowDestroyed).and_then(|w| {
            check_geometry(&w, MOVED)?;
            w.window.setContentSize(NSSize::new(410.0, 255.0));
            check_geometry(&w, RESIZED)?;
            check.check(&w, video::Sample::Resized)?;
            // Drive the same transaction branch used during an AppKit interactive drag.
            live_callback.store(true, std::sync::atomic::Ordering::Release);
            super::resize::resize_with_mode(&w, true);
            check_geometry(&w, RESIZED)?;
            check.check(&w, video::Sample::LiveResize)?;
            w.chrome.apply(
                &w,
                oxiview_platform::WindowChrome {
                    title_bar: oxiview_platform::TitleBarStyle::Extended,
                    material: oxiview_platform::WindowMaterial::Sidebar,
                },
            );
            check_geometry(&w, RESIZED)
        });
        let _ = done.send(result);
        let _ = wake.wake();
    })?;
    let mut resizes = 0;
    loop {
        match endpoint.wait_event()? {
            WindowEvent::Resized { token, .. } => {
                let sample = if live.load(std::sync::atomic::Ordering::Acquire) {
                    video::Sample::LiveResize
                } else {
                    video::Sample::Resized
                };
                video.stage(endpoint, sample, false)?;
                endpoint.set_underlay_rect(Some(RESIZED))?;
                if !canvas.present(None)? {
                    return Err(failure("resize frame missed"));
                }
                endpoint.acknowledge_resize(token)?;
                resizes += 1;
            }
            WindowEvent::Wake => {
                report
                    .recv()
                    .map_err(|_| failure("resize check disconnected"))??;
                if resizes < 2 {
                    return Err(failure("resize handshake missing"));
                }
                return Ok(());
            }
            WindowEvent::Destroyed => return Err(Error::WindowDestroyed),
            _ => {}
        }
    }
}

fn check_geometry(w: &Native, expected: Rect) -> Result<(), Error> {
    let host = &w.chrome.underlay;
    let rect = w
        .view
        .convertRect_fromView(host.view.bounds(), Some(&host.view));
    let [x, y, _, _] = expected.edges();
    let size = NSSize::new(expected.size().width(), expected.size().height());
    let scale = w.window.backingScaleFactor();
    let logical = NSRect::new(NSPoint::new(x, y), size);
    let parent = host
        .layer
        .superlayer()
        .ok_or_else(|| failure("underlay layer detached"))?;
    let expected_frame = w
        .layer
        .convertRect_toLayer(w.view.convertRectToLayer(logical), Some(&parent));
    if host.layer.frame() != expected_frame
        || host.view.isHidden()
        || rect != logical
        || host.layer.contentsScale() != scale
        || host.layer.bounds().size != size
        || host.layer.drawableSize() != NSSize::new(size.width * scale, size.height * scale)
        || w.layer.drawableSize()
            != NSSize::new(
                w.view.bounds().size.width * scale,
                w.view.bounds().size.height * scale,
            )
    {
        return Err(failure("UI and underlay geometry disagree at presentation"));
    }
    Ok(())
}
