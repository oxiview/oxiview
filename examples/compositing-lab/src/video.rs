//! Owned transport and a mountable native view for the local HEVC fixture.

use crate::Result;
use oxiview::NativeViewHandle;
#[cfg(target_os = "macos")]
use oxiview::media::{PlaybackState, VideoPlayer};
use std::time::Duration;

const LENGTH: Duration = Duration::from_secs(2);

pub(crate) struct Video {
    clock: Duration,
    pub handle: NativeViewHandle,
    pub muted: bool,
    playing: bool,
    position: Duration,
    #[cfg(target_os = "macos")]
    player: Option<VideoPlayer>,
}

impl Video {
    pub(crate) fn open(native: bool) -> Result<Self> {
        #[cfg(target_os = "macos")]
        if native {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../crates/oxiview-media-macos/fixtures/m10-hevc-fixture.mp4");
            let player = VideoPlayer::open(&path)?;
            player.set_controls_visible(false)?;
            return Ok(Self {
                handle: player.native_view_handle(),
                muted: true,
                clock: Duration::ZERO,
                playing: false,
                position: Duration::ZERO,
                player: Some(player),
            });
        }
        debug_assert!(!native);
        Ok(Self {
            handle: NativeViewHandle::placeholder(),
            clock: Duration::ZERO,
            muted: true,
            playing: false,
            position: Duration::ZERO,
            #[cfg(target_os = "macos")]
            player: None,
        })
    }

    // Virtual presentation time advances only through backend events.
    pub(crate) fn advance(&mut self, now: Duration) {
        let elapsed = now.saturating_sub(self.clock);
        self.clock = now;
        if matches!(self.handle.kind(), oxiview::NativeViewKind::Placeholder) && self.playing {
            self.position = (self.position + elapsed).min(LENGTH);
            self.playing = self.position < LENGTH;
        }
    }
    pub(crate) fn play(&mut self, playing: bool) -> Result<()> {
        if playing && self.sample().1 >= LENGTH {
            self.seek(Duration::ZERO)?;
        }
        #[cfg(target_os = "macos")]
        if let Some(player) = &self.player {
            if playing {
                player.play()?;
            } else {
                player.pause()?;
            }
        }
        self.playing = playing;
        Ok(())
    }
    pub(crate) fn seek(&mut self, at: Duration) -> Result<()> {
        #[cfg(target_os = "macos")]
        if let Some(player) = &self.player {
            player.seek(at)?;
        }
        self.position = at;
        Ok(())
    }
    pub(crate) fn mute(&mut self) -> Result<()> {
        #[cfg(target_os = "macos")]
        if let Some(player) = &self.player {
            player.set_muted(!self.muted)?;
        }
        self.muted = !self.muted;
        Ok(())
    }
    pub(crate) fn sample(&self) -> (bool, Duration) {
        #[cfg(target_os = "macos")]
        if let Some(player) = &self.player {
            return (player.state() == PlaybackState::Playing, player.position());
        }
        (self.playing, self.position)
    }
}
