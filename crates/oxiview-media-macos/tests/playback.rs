//! Exercise AVKit on the process main thread without constructing an NSWindow.

#[cfg(target_os = "macos")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use objc2_foundation::{MainThreadMarker, NSDate, NSRunLoop};
    use oxiview_media_macos::{Error, PlaybackState, VideoPlayer};
    use std::{
        path::Path,
        time::{Duration, Instant},
    };

    assert!(MainThreadMarker::new().is_some());
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/m10-hevc-fixture.mp4");
    assert!(matches!(
        VideoPlayer::open(&fixture.with_extension("missing")),
        Err(Error::InvalidFile(_))
    ));
    let player = VideoPlayer::open(&fixture)?;
    let pump =
        || NSRunLoop::mainRunLoop().runUntilDate(&NSDate::dateWithTimeIntervalSinceNow(0.01));
    let until =
        |check: &dyn Fn() -> Result<bool, Error>| -> Result<(), Box<dyn std::error::Error>> {
            let deadline = Instant::now() + Duration::from_secs(5);
            while !check()? {
                if Instant::now() >= deadline {
                    return Err("playback deadline expired".into());
                }
                pump();
            }
            Ok(())
        };
    until(&|| {
        Ok(player
            .duration()
            .is_some_and(|d| d > Duration::from_secs(1)))
    })?;
    player.set_muted(true)?;
    player.set_controls_visible(false)?;
    player.seek(Duration::from_millis(750))?;
    until(&|| {
        Ok(player.position().abs_diff(Duration::from_millis(750)) < Duration::from_millis(40))
    })?;
    player.pause()?;
    assert_eq!(player.state(), PlaybackState::Paused);
    drop(player);
    let stopped = fixture.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    let blocked = std::thread::spawn(move || {
        let _ = tx.send(matches!(
            VideoPlayer::open(&stopped),
            Err(Error::MainThreadUnavailable)
        ));
    });
    assert!(rx.recv_timeout(Duration::from_secs(5))?);
    blocked.join().map_err(|_| "timeout worker unwound")?;
    let worker = std::thread::spawn(move || -> Result<(), Error> {
        let player = VideoPlayer::open(&fixture)?;
        player.set_controls_visible(true)?;
        drop(player);
        Ok(())
    });
    let deadline = Instant::now() + Duration::from_secs(5);
    while !worker.is_finished() {
        if Instant::now() >= deadline {
            return Err("resize-mode worker timed out".into());
        }
        NSRunLoop::mainRunLoop().runMode_beforeDate(
            objc2_foundation::ns_string!("oxiview.resize"),
            &NSDate::dateWithTimeIntervalSinceNow(0.01),
        );
    }
    worker.join().map_err(|_| "worker unwound")??;
    pump();
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn main() {}
