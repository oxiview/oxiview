//! AVKit fixture and main-thread observations for the native compositing probe.

use super::{Canvas, Native, failure, find, present_opportunity};
use block2::RcBlock;
use objc2::{MainThreadOnly, rc::Retained};
use objc2_app_kit::{NSEvent, NSEventModifierFlags, NSEventType};
use objc2_av_foundation::AVPlayer;
use objc2_av_kit::AVPlayerView;
use objc2_core_media::{CMTime, kCMTimeZero};
use objc2_foundation::{
    MainThreadMarker, NSOperationQueue, NSPoint, NSRect, NSSize, NSURL, ns_string,
};
use oxiview_base::{NativeViewHandle, NativeViewKeepAlive, NativeViewLease, Rect};
use oxiview_platform::{
    Error, EventLoopDispatcher, KeyCode, NativeChildViewPlacement, NativeChildViews,
    WindowEndpoint, WindowEvent, WindowId,
};
use std::{
    num::NonZeroUsize,
    path::Path,
    ptr::NonNull,
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

struct Owner(NonZeroUsize);
impl NativeViewKeepAlive for Owner {}
impl Drop for Owner {
    fn drop(&mut self) {
        let address = self.0;
        let release = move || {
            let ptr = std::ptr::with_exposed_provenance_mut::<AVPlayerView>(address.get());
            // SAFETY: This closure consumes the sole +1 from into_raw once on main.
            drop(unsafe { Retained::from_raw(ptr) });
        };
        if MainThreadMarker::new().is_some() {
            release();
        } else {
            // SAFETY: Foundation copies and runs this zero-argument block once on main.
            unsafe {
                NSOperationQueue::mainQueue().addOperationWithBlock(&RcBlock::new(release));
            }
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum Sample {
    Full,
    Scrolled,
    Resized,
    LiveResize,
}

impl Sample {
    fn rects(self) -> (Rect, Rect) {
        match self {
            Self::Full => (
                Rect::new(10., 10., 330., 190.),
                Rect::new(10., 10., 330., 190.),
            ),
            Self::Scrolled => (
                Rect::new(10., -65., 330., 115.),
                Rect::new(10., 25., 330., 115.),
            ),
            Self::LiveResize => (
                Rect::new(32., -20., 352., 160.),
                Rect::new(32., 35., 352., 160.),
            ),
            Self::Resized => (
                Rect::new(25., -40., 345., 140.),
                Rect::new(25., 20., 345., 140.),
            ),
        }
    }
}

#[derive(Clone)]
pub(super) struct Video(Arc<NativeViewLease>);

impl Video {
    fn create(w: &Native) -> Result<Self, Error> {
        let file = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../oxiview-media-macos/fixtures/m10-hevc-fixture.mp4");
        let url =
            NSURL::from_file_path(file).ok_or_else(|| failure("invalid HEVC fixture path"))?;
        // SAFETY: The main-thread NSView retains its player. Owner takes the view's +1
        // and releases it on main after the final attachment and handle retire.
        unsafe {
            let main = w.view.mtm();
            let player = AVPlayer::playerWithURL(&url, main);
            player.setMuted(true);
            let view = AVPlayerView::new(main);
            view.setPlayer(Some(&player));
            let address = NonNull::from(&*view).expose_provenance();
            let _ = Retained::into_raw(view);
            NativeViewHandle::from_macos_ns_view(address, Arc::new(Owner(address)))
                .try_acquire()
                .map(|lease| Self(Arc::new(lease)))
                .ok_or_else(|| failure("probe view unavailable"))
        }
    }

    fn view(&self, _: MainThreadMarker) -> Result<&AVPlayerView, Error> {
        let address = self
            .0
            .handle()
            .address()
            .ok_or_else(|| failure("probe view missing"))?;
        // SAFETY: Only create constructs Video. Its lease owns the AVPlayerView and
        // the borrowed result cannot outlive it. The marker proves main-thread access.
        Ok(unsafe { &*std::ptr::with_exposed_provenance(address.get()) })
    }

    pub(super) fn stage(
        &self,
        endpoint: &mut dyn WindowEndpoint,
        sample: Sample,
        focused: bool,
    ) -> Result<(), Error> {
        let (frame, clip) = sample.rects();
        endpoint.set_native_child_views(&NativeChildViews {
            placements: vec![NativeChildViewPlacement {
                lease: self.0.clone(),
                frame,
                clip,
                visible: true,
            }],
            focused: focused.then(|| self.0.handle().id()),
        })
    }

    pub(super) fn check(&self, w: &Native, sample: Sample) -> Result<(), Error> {
        let view = self.view(w.view.mtm())?;
        // SAFETY: Hosts retains the hierarchy and this check runs on main, outside teardown.
        let container = unsafe { view.superview() }.ok_or_else(|| failure("player detached"))?;
        let (frame, clip) = sample.rects();
        let size = |r: Rect| NSSize::new(r.size().width(), r.size().height());
        let logical = NSRect::new(
            NSPoint::new(clip.origin().x(), clip.origin().y()),
            size(clip),
        );
        let origin = NSPoint::new(
            frame.origin().x() - clip.origin().x(),
            frame.origin().y() - clip.origin().y(),
        );
        // SAFETY: The container is retained and Chrome owns its root on the main thread.
        if unsafe { container.superview() }.as_deref() != Some(&*w.chrome.root)
            || container.isHidden()
            || !container.isFlipped()
            || !container.clipsToBounds()
            || container.frame() != w.view.convertRect_toView(logical, Some(&w.chrome.root))
            || view.frame() != NSRect::new(origin, size(frame))
        {
            return Err(failure(
                "player clip or full-size frame lagged the presented UI",
            ));
        }
        Ok(())
    }
}

fn on_main<T: Send + 'static>(
    dispatch: &EventLoopDispatcher,
    id: WindowId,
    f: impl FnOnce(&Native) -> Result<T, Error> + Send + 'static,
) -> Result<T, Error> {
    let (send, recv) = mpsc::channel();
    dispatch.dispatch(move |_| {
        let _ = send.send(find(id).ok_or(Error::WindowDestroyed).and_then(|w| f(&w)));
    })?;
    recv.recv_timeout(Duration::from_secs(4))
        .map_err(|_| failure("main-thread probe timed out"))?
}

pub(super) fn exercise(
    endpoint: &mut dyn WindowEndpoint,
    canvas: &Canvas,
    dispatch: &EventLoopDispatcher,
) -> Result<Video, Error> {
    let id = endpoint.id();
    let video = on_main(dispatch, id, Video::create)?;
    for sample in [Sample::Full, Sample::Scrolled] {
        video.stage(endpoint, sample, true)?;
        endpoint.request_frame()?;
        present_opportunity(endpoint, canvas)?;
        let check = video.clone();
        on_main(dispatch, id, move |w| check.check(w, sample))?;
    }
    let focused = video.0.handle().id();
    on_main(dispatch, id, move |w| {
        if w.chrome.children.responder(w) != Some(focused) {
            return Err(failure("player did not acquire responder focus"));
        }
        for kind in [NSEventType::KeyDown, NSEventType::KeyUp] {
            let tab = ns_string!("\t");
            let key = NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
                kind, NSPoint::ZERO, NSEventModifierFlags::empty(), super::super::native_time().as_secs_f64(), w.window.windowNumber(),
                None, tab, tab, false, 0x30).ok_or_else(|| failure("cannot create Tab event"))?;
            w.window.sendEvent(&key);
        }
        Ok(())
    })?;
    let deadline = endpoint.now() + Duration::from_secs(3);
    for expected in [true, false] {
        loop {
            match endpoint.wait_event_until(deadline)? {
                Some(WindowEvent::Key {
                    code: KeyCode::Tab,
                    pressed,
                    ..
                }) if pressed == expected => break,
                Some(WindowEvent::Destroyed) | None => return Err(failure("player swallowed Tab")),
                _ => {}
            }
        }
    }
    video.stage(endpoint, Sample::Scrolled, false)?;
    endpoint.request_frame()?;
    present_opportunity(endpoint, canvas)?;
    on_main(dispatch, id, |w| {
        if w.window.firstResponder().as_deref() != Some(&w.view) {
            return Err(failure("Tab did not restore canvas responder"));
        }
        Ok(())
    })?;
    playback(&video, dispatch, id)?;
    Ok(video)
}

fn playback(video: &Video, dispatch: &EventLoopDispatcher, id: WindowId) -> Result<(), Error> {
    let video = video.clone();
    let sample = |action: fn(&AVPlayer) -> bool| {
        let video = video.clone();
        on_main(dispatch, id, move |w| {
            // SAFETY: The probe samples a retained player on the process main thread.
            let player = unsafe { video.view(w.view.mtm())?.player() }
                .ok_or_else(|| failure("missing AVPlayer"))?;
            Ok(action(&player))
        })
    };
    // SAFETY: sample supplies the live main-thread fixture player.
    sample(|player| unsafe {
        player.play();
        true
    })?;
    wait_for(|| {
        sample(|player| {
            // SAFETY: currentTime returns a CMTime value on the retained player.
            unsafe { player.currentTime().seconds() > 0.12 }
        })
    })?;
    // SAFETY: Pause is synchronous and the seek uses a valid position with exact tolerances.
    if !sample(|player| unsafe {
        player.pause();
        player.seekToTime_toleranceBefore_toleranceAfter(
            CMTime::new(1, 1),
            kCMTimeZero,
            kCMTimeZero,
        );
        player.rate() == 0.
    })? {
        return Err(failure("player failed to pause"));
    }
    wait_for(|| {
        sample(|player| {
            // SAFETY: The player and its time value remain live throughout the read.
            unsafe { (player.currentTime().seconds() - 1.).abs() < 0.04 && player.rate() == 0. }
        })
    })
}

fn wait_for(check: impl Fn() -> Result<bool, Error>) -> Result<(), Error> {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !check()? {
        if Instant::now() >= deadline {
            return Err(failure("HEVC playback deadline expired"));
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Ok(())
}
