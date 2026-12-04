//! Local video playback with an AppKit player view in the media adapter.
#![cfg(target_os = "macos")]
#![expect(
    unsafe_code,
    reason = "AVPlayerView and AVPlayer Objective-C bindings are confined to this macOS media adapter"
)]

mod main_loop;
mod playback;
use playback::Snapshot;

use objc2::{MainThreadMarker, rc::Retained};
use objc2_av_foundation::AVPlayer;
use objc2_av_kit::{AVPlayerView, AVPlayerViewControlsStyle};
use objc2_core_media::{CMTime, kCMTimeZero};
use objc2_foundation::NSURL;
use oxiview_base::{NativeViewHandle, NativeViewKeepAlive};
use std::{
    num::NonZeroUsize,
    path::{Path, PathBuf},
    ptr::NonNull,
    sync::{Arc, Mutex},
    time::Duration,
};

/// Recoverable failures opening or controlling a local player.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The path does not identify a readable local file.
    #[error("invalid local media file: {0}")]
    InvalidFile(PathBuf),
    /// The main thread did not service the request within two seconds.
    #[error("media operation timed out waiting for the main run loop")]
    MainThreadUnavailable,
    /// The system view no longer contains a player.
    #[error("player unavailable")]
    PlayerUnavailable,
    /// The requested position exceeds the supported media time range.
    #[error("media position out of range")]
    InvalidPosition,
}

/// Current transport state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaybackState {
    /// The current playback rate is zero.
    Paused,
    /// The current playback rate is nonzero.
    Playing,
}

/// Built-in controls shown over the video.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use]
pub enum PlayerControlsStyle {
    /// Show the platform's inline transport.
    Inline,
    /// Hide the platform's transport.
    Hidden,
}

struct Owner(NonZeroUsize);
impl NativeViewKeepAlive for Owner {}
impl Drop for Owner {
    fn drop(&mut self) {
        let address = self.0;
        main_loop::schedule(move |_| {
            let ptr = std::ptr::with_exposed_provenance_mut::<AVPlayerView>(address.get());
            // SAFETY: Owner holds the unique +1 from into_raw. This callback consumes
            // that retain exactly once, on the process main thread after final use.
            drop(unsafe { Retained::from_raw(ptr) });
        });
    }
}

/// A muted-by-default local video player. Operations can be called from either window or main threads.
#[derive(Clone, Debug)]
pub struct VideoPlayer {
    handle: NativeViewHandle,
    last_sample: Arc<Mutex<Snapshot>>,
}

impl VideoPlayer {
    /// Opens a local file and creates its system view on the main thread.
    pub fn open(path: &Path) -> Result<Self, Error> {
        if !path.is_file() {
            return Err(Error::InvalidFile(path.to_owned()));
        }
        let path = path.to_owned();
        main_loop::call(move |main| Self::create(&path, main))
    }

    fn create(path: &Path, main: MainThreadMarker) -> Result<Self, Error> {
        let url = NSURL::from_file_path(path).ok_or_else(|| Error::InvalidFile(path.to_owned()))?;
        // SAFETY: All objects are created on the main thread with a live local URL.
        // The view retains its player, and Owner transfers its +1 to main-thread release.
        unsafe {
            let player = AVPlayer::playerWithURL(&url, main);
            player.setMuted(true);
            let view = AVPlayerView::new(main);
            view.setPlayer(Some(&player));
            let address = NonNull::from(&*view).expose_provenance();
            let _ = Retained::into_raw(view);
            Ok(Self {
                last_sample: Default::default(),
                handle: NativeViewHandle::from_macos_ns_view(address, Arc::new(Owner(address))),
            })
        }
    }

    /// Returns the same mountable view identity on every call.
    pub fn native_view_handle(&self) -> NativeViewHandle {
        self.handle.clone()
    }

    fn with_player<T: Send + 'static>(
        &self,
        op: impl FnOnce(&AVPlayerView, &AVPlayer) -> T + Send + 'static,
    ) -> Result<T, Error> {
        let handle = self.handle.clone();
        main_loop::call(move |_| {
            let address = handle.address().ok_or(Error::PlayerUnavailable)?;
            // SAFETY: Only create constructs this handle. Its retained owner spans the
            // entire callback. AVKit access occurs exclusively on the main run loop.
            let view =
                unsafe { &*std::ptr::with_exposed_provenance::<AVPlayerView>(address.get()) };
            // SAFETY: The live view's player getter returns an owned retain on the main thread.
            let player = unsafe { view.player() }.ok_or(Error::PlayerUnavailable)?;
            Ok(op(view, &player))
        })
    }

    /// Starts playback at the current position.
    pub fn play(&self) -> Result<(), Error> {
        // SAFETY: with_player supplies a retained player on the main thread.
        self.with_player(|_, player| unsafe { player.play() })
    }
    /// Pauses playback at the current position.
    pub fn pause(&self) -> Result<(), Error> {
        // SAFETY: with_player supplies a retained player on the main thread.
        self.with_player(|_, player| unsafe { player.pause() })
    }
    /// Requests an exact seek in the local item.
    pub fn seek(&self, position: Duration) -> Result<(), Error> {
        let micros = i64::try_from(position.as_micros()).map_err(|_| Error::InvalidPosition)?;
        // SAFETY: The time scale is positive and both tolerances are valid CMTime zeros.
        self.with_player(move |_, player| unsafe {
            player.seekToTime_toleranceBefore_toleranceAfter(
                CMTime::new(micros, 1_000_000),
                kCMTimeZero,
                kCMTimeZero,
            );
        })
    }
    fn sample(&self) -> Snapshot {
        let cache = self.last_sample.clone();
        self.with_player(move |_, player| {
            let sample = Snapshot::read(player);
            *cache.lock().unwrap_or_else(|e| e.into_inner()) = sample;
            sample
        })
        .unwrap_or_else(|_| *self.last_sample.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// Reads the transport state. While the main run loop is unavailable, returns the last sample.
    pub fn state(&self) -> PlaybackState {
        self.sample().state()
    }

    /// Reads the current position, or the last sampled position while the main loop is unavailable.
    pub fn position(&self) -> Duration {
        self.sample().position
    }

    /// Reads the duration once loaded, retaining the last sample while the main loop is unavailable.
    pub fn duration(&self) -> Option<Duration> {
        self.sample().duration
    }

    /// Changes the audio mute state.
    pub fn set_muted(&self, muted: bool) -> Result<(), Error> {
        // SAFETY: with_player supplies a retained player on the main thread.
        self.with_player(move |_, player| unsafe { player.setMuted(muted) })
    }
    /// Chooses the system transport style.
    pub fn set_controls_style(&self, style: PlayerControlsStyle) -> Result<(), Error> {
        let style = match style {
            PlayerControlsStyle::Hidden => AVPlayerViewControlsStyle::None,
            PlayerControlsStyle::Inline => AVPlayerViewControlsStyle::Inline,
        };
        // SAFETY: The main-thread view receives a supported AVKit enum value.
        self.with_player(move |view, _| unsafe { view.setControlsStyle(style) })
    }
    /// Shows or hides the system transport.
    pub fn set_controls_visible(&self, visible: bool) -> Result<(), Error> {
        self.set_controls_style(if visible {
            PlayerControlsStyle::Inline
        } else {
            PlayerControlsStyle::Hidden
        })
    }
}
