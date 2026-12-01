//! Window-free coverage for AppKit pointer-button and scroll phase translation.

use super::*;

#[test]
fn maps_appkit_wheel_direct_and_momentum_phases() {
    use NSEventPhase as NativePhase;

    for (direct, momentum, expected) in [
        (NativePhase::None, NativePhase::None, None),
        (
            NativePhase::MayBegin,
            NativePhase::None,
            Some(ScrollPhase::Cancel),
        ),
        (
            NativePhase::Began,
            NativePhase::None,
            Some(ScrollPhase::Begin(ScrollMomentum::Native)),
        ),
        (
            NativePhase::Changed,
            NativePhase::None,
            Some(ScrollPhase::Update),
        ),
        (
            NativePhase::Stationary,
            NativePhase::None,
            Some(ScrollPhase::Update),
        ),
        (
            NativePhase::Ended,
            NativePhase::None,
            Some(ScrollPhase::End),
        ),
        (
            NativePhase::Cancelled,
            NativePhase::None,
            Some(ScrollPhase::Cancel),
        ),
        (
            NativePhase::None,
            NativePhase::Began,
            Some(ScrollPhase::MomentumBegin),
        ),
        (
            NativePhase::None,
            NativePhase::Changed,
            Some(ScrollPhase::MomentumUpdate),
        ),
        (
            NativePhase::None,
            NativePhase::Ended,
            Some(ScrollPhase::MomentumEnd),
        ),
    ] {
        assert_eq!(scroll_phase(direct, momentum), expected);
    }
}
