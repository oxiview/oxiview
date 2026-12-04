//! Owned transport values sampled from the system player on main.

use super::PlaybackState;
use objc2_av_foundation::AVPlayer;
use std::time::Duration;

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Snapshot {
    pub(super) position: Duration,
    pub(super) duration: Option<Duration>,
    playing: bool,
}

impl Snapshot {
    pub(super) fn read(player: &AVPlayer) -> Self {
        // SAFETY: The caller holds a main-thread player reference for these property reads.
        // Indefinite media times convert to NaN until AVFoundation finishes loading.
        unsafe {
            Self {
                playing: player.rate() != 0.0,
                position: Duration::try_from_secs_f64(player.currentTime().seconds())
                    .unwrap_or_default(),
                duration: player
                    .currentItem()
                    .and_then(|item| Duration::try_from_secs_f64(item.duration().seconds()).ok()),
            }
        }
    }

    pub(super) fn state(self) -> PlaybackState {
        if self.playing {
            PlaybackState::Playing
        } else {
            PlaybackState::Paused
        }
    }
}
