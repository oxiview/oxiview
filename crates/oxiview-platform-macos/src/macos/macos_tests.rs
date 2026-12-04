//! Window-free tests for platform dispatch, clock conversion, and frame cadence.

use super::content_view::button;
use super::{
    MacOsPlatform, capabilities, native_time, presentation_probe,
    resize::{physical, unused_slot},
    seconds,
};
use objc2_foundation::NSSize;
use oxiview_platform::{Error, PhysicalSize, Platform, PointerButton, SystemPreference};
use std::time::Duration;

#[test]
fn capabilities_report_observable_preferences() {
    assert!(capabilities().underlay_surface);
    let fields = capabilities().system_preferences;
    assert_eq!(
        fields,
        [
            SystemPreference::Appearance,
            SystemPreference::AccentColor,
            SystemPreference::IncreasedContrast,
            SystemPreference::ReducedMotion,
        ]
    );
}
#[test]
fn slot_recalibration_does_not_deliver_twice() {
    let interval = Duration::from_millis(10);
    let used = Duration::from_millis(100);
    assert!(!unused_slot(used, used, interval));
    assert!(!unused_slot(
        used + Duration::from_micros(10),
        used,
        interval
    ));
    assert!(!unused_slot(
        used - Duration::from_micros(10),
        used,
        interval
    ));
    assert!(unused_slot(used + interval, used, interval));
    let feedback = presentation_probe::Feedback::default();
    assert_eq!(feedback.offset(), Duration::from_nanos(16_666_667));
}
#[test]
fn pointer_buttons() {
    assert_eq!(button(0), PointerButton::Primary);
    assert_eq!(button(1), PointerButton::Secondary);
    assert_eq!(button(2), PointerButton::Middle);
    assert_eq!(button(4), PointerButton::Other(4));
}
#[test]
fn scale_and_clock_conversion() {
    assert_eq!(
        physical(NSSize::new(100.0, 50.0), 2.0),
        PhysicalSize {
            width: 200,
            height: 100
        }
    );
    assert_eq!(
        physical(NSSize::new(0.0, 50.0), 1.5),
        PhysicalSize {
            width: 0,
            height: 75
        }
    );
    assert_eq!(seconds(1234.125), Duration::from_millis(1234125));
    assert_eq!(seconds(f64::NAN), Duration::ZERO);
    assert!(native_time() <= native_time());
}
#[test]
fn rejects_worker_before_appkit_access() {
    assert!(matches!(
        MacOsPlatform::default().run(|_| Ok(())),
        Err(Error::MainThreadRequired)
    ));
}
