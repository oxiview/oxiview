use super::*;
use oxiview_base::{Color, NativeViewHandle, PixelSize, Point, RgbaImage};
use oxiview_platform::{
    ClipboardResponse, DesktopEvent, EditAction, KeyCode, KeyModifiers, LogicalKey, MenuItemId,
    PhysicalSize, PointerButton, RequestId, ResizeToken, ScrollMomentum, ScrollPhase,
    SystemAppearance, SystemPreferences, TextCommitKind, TextEditingCommand, TextInputEdit,
    TextInputEvent, TextInputSession, WindowEvent, WindowId,
};
use std::{path::PathBuf, time::Duration};

fn ms(value: u64) -> Duration {
    Duration::from_millis(value)
}

fn sample_preferences() -> SystemPreferences {
    SystemPreferences {
        appearance: Some(SystemAppearance::Dark),
        accent_color: Some(Color::from_rgba8(0x3b, 0x82, 0xf6, 0xff)),
        increased_contrast: Some(true),
        reduced_motion: Some(false),
        text_scale: Some(1.25),
    }
}

fn sample_pointer_and_text_events() -> Vec<WindowEvent> {
    vec![
        WindowEvent::PointerMoved {
            position: Point::new(12.5, 24.0),
            timestamp: ms(16),
        },
        WindowEvent::PointerButton {
            button: PointerButton::Primary,
            pressed: true,
            position: Point::new(12.5, 24.0),
            timestamp: ms(17),
        },
        WindowEvent::PointerButton {
            button: PointerButton::Other(4),
            pressed: false,
            position: Point::new(12.5, 24.0),
            timestamp: ms(18),
        },
        WindowEvent::PointerLeft { timestamp: ms(19) },
        WindowEvent::PointerInterrupted { timestamp: ms(20) },
        WindowEvent::Wheel {
            position: Point::new(40.0, 50.0),
            delta_x: -2.0,
            delta_y: 12.5,
            timestamp: ms(21),
        },
        WindowEvent::Scroll {
            position: Point::new(40.0, 50.0),
            delta_x: 0.0,
            delta_y: 8.0,
            phase: ScrollPhase::Begin(ScrollMomentum::Native),
            timestamp: ms(22),
        },
        WindowEvent::Key {
            code: KeyCode::KeyK,
            logical: LogicalKey::Character("k".into()),
            modifiers: KeyModifiers {
                shift: false,
                control: false,
                alt: true,
                meta: true,
            },
            pressed: true,
            repeat: false,
            timestamp: ms(23),
        },
        WindowEvent::TextInput(TextInputEvent {
            session: TextInputSession(1),
            revision: 1,
            sequence: 1,
            timestamp: ms(24),
            edit: TextInputEdit::SetMarked {
                range: 0..0,
                text: "ni".into(),
                selection: 2..2,
            },
        }),
        WindowEvent::TextInput(TextInputEvent {
            session: TextInputSession(1),
            revision: 1,
            sequence: 2,
            timestamp: ms(25),
            edit: TextInputEdit::Commit {
                range: 0..2,
                text: "你".into(),
                kind: TextCommitKind::Composition,
            },
        }),
        WindowEvent::TextInput(TextInputEvent {
            session: TextInputSession(1),
            revision: 2,
            sequence: 3,
            timestamp: ms(26),
            edit: TextInputEdit::Cancel,
        }),
        WindowEvent::TextInput(TextInputEvent {
            session: TextInputSession(1),
            revision: 2,
            sequence: 4,
            timestamp: ms(27),
            edit: TextInputEdit::Command(TextEditingCommand::MoveWordRight { select: true }),
        }),
    ]
}

fn sample_window_and_service_events() -> Vec<WindowEvent> {
    vec![
        WindowEvent::ActivationChanged {
            active: false,
            timestamp: ms(28),
        },
        WindowEvent::VisibilityChanged {
            visible: true,
            timestamp: ms(29),
        },
        WindowEvent::PreferencesChanged {
            preferences: sample_preferences(),
        },
        WindowEvent::Resized {
            display_sync: false,
            physical_size: PhysicalSize {
                width: 1280,
                height: 720,
            },
            scale_factor: 1.5,
            predicted_presentation_timestamp: ms(48),
            refresh_interval: ms(16),
            token: ResizeToken::new(WindowId::new(1), 2),
        },
        WindowEvent::EditAction {
            action: EditAction::Paste,
            timestamp: ms(32),
        },
        WindowEvent::Clipboard {
            id: RequestId(7),
            result: Ok(ClipboardResponse::Read(Some("copied".into()))),
        },
        WindowEvent::Clipboard {
            id: RequestId(8),
            result: Ok(ClipboardResponse::Written),
        },
        WindowEvent::Clipboard {
            id: RequestId(9),
            result: Err("denied".into()),
        },
        WindowEvent::FilePanel {
            id: RequestId(10),
            result: Ok(Some(PathBuf::from("/tmp/example.oxirec.json"))),
        },
        WindowEvent::FilePanel {
            id: RequestId(11),
            result: Ok(None),
        },
        WindowEvent::FilePanel {
            id: RequestId(12),
            result: Err("cancelled by os".into()),
        },
        WindowEvent::RedrawRequested,
        WindowEvent::CloseRequested,
        WindowEvent::Desktop(DesktopEvent::MenuActivated(MenuItemId(1))),
        WindowEvent::NativeViewFocusChanged {
            id: NativeViewHandle::placeholder().id(),
            focused: true,
        },
    ]
}

#[test]
fn recording_json_round_trip_preserves_all_event_variants() {
    let mut recorder = EventRecorder::started(
        WindowId::new(1),
        PhysicalSize {
            width: 800,
            height: 600,
        },
        1.0,
        sample_preferences(),
    );
    // Initial resize updates window metadata without adding a resize event.
    recorder.observe(
        &WindowEvent::Resized {
            display_sync: false,
            physical_size: PhysicalSize {
                width: 1600,
                height: 1200,
            },
            scale_factor: 2.0,
            predicted_presentation_timestamp: ms(16),
            refresh_interval: ms(16),
            token: ResizeToken::new(WindowId::new(1), 1),
        },
        ms(0),
    );
    let mut events = sample_pointer_and_text_events();
    events.extend(sample_window_and_service_events());
    for event in &events {
        recorder.observe(event, ms(32));
    }
    // Internal events should be ignored.
    recorder.observe(&WindowEvent::Wake, ms(40));
    recorder.observe(&WindowEvent::PresentationReady, ms(40));
    recorder.observe(
        &WindowEvent::ScaleFactorChanged { scale_factor: 2.0 },
        ms(40),
    );
    recorder.observe(
        &WindowEvent::Frame {
            predicted_presentation_timestamp: ms(64),
            refresh_interval: ms(16),
        },
        ms(64),
    );
    recorder.observe(&WindowEvent::Destroyed, ms(64));

    let recording = recorder.stop();
    assert_eq!(recording.format_version, FORMAT_VERSION);
    assert_eq!(recording.windows.len(), 1);
    assert_eq!(
        recording.windows[0].initial_size,
        RecordedSize {
            width: 1600,
            height: 1200,
        }
    );
    assert_eq!(recording.windows[0].scale_factor, 2.0);
    assert_eq!(recording.events.len(), events.len());
    assert_eq!(recording.unsupported_count(), 2);
    assert_eq!(recording.duration_us, 64_000);

    let json = to_json(&recording).unwrap();
    let decoded = from_json(&json).unwrap();
    assert_eq!(decoded, recording);
}

#[test]
fn from_json_version_mismatch_returns_typed_error() {
    let future_json = r#"{
        "format_version": 99,
        "windows": [],
        "events": [{ "future_field": true }]
    }"#;
    let err = from_json(future_json).unwrap_err();
    assert_eq!(
        err,
        RecordingError::UnsupportedVersion {
            found: 99,
            expected: FORMAT_VERSION,
        }
    );
}

#[test]
fn from_json_invalid_json_returns_owned_json_error() {
    let err = from_json("{ not valid json").unwrap_err();
    let cloned = err.clone();
    assert_eq!(err, cloned);
    match err {
        RecordingError::Json(message) => assert!(!message.is_empty()),
        other => panic!("expected RecordingError::Json, got {other:?}"),
    }
}

#[test]
fn recorder_disabled_records_no_events_until_started() {
    let mut recorder = EventRecorder::new(
        WindowId::new(1),
        PhysicalSize {
            width: 100,
            height: 100,
        },
        1.0,
        SystemPreferences::default(),
    );
    assert!(!recorder.is_recording());
    recorder.observe(
        &WindowEvent::PointerMoved {
            position: Point::new(5.0, 5.0),
            timestamp: ms(10),
        },
        ms(10),
    );
    assert_eq!(recorder.event_count(), 0);

    recorder.start(
        WindowId::new(1),
        PhysicalSize {
            width: 100,
            height: 100,
        },
        1.0,
        SystemPreferences::default(),
    );
    recorder.observe(
        &WindowEvent::PointerMoved {
            position: Point::new(6.0, 7.0),
            timestamp: ms(20),
        },
        ms(20),
    );
    assert_eq!(recorder.event_count(), 1);
    let recording = recorder.stop();
    assert!(!recorder.is_recording());
    assert_eq!(recording.events.len(), 1);
}

#[test]
fn recorder_keeps_each_pointer_sample_and_its_input_timestamp() {
    let mut recorder = EventRecorder::started(
        WindowId::new(9),
        PhysicalSize {
            width: 120,
            height: 80,
        },
        1.0,
        SystemPreferences::default(),
    );
    for x in [12.5, 13.0] {
        recorder.observe(
            &WindowEvent::PointerMoved {
                position: Point::new(x, 24.0),
                timestamp: ms(3),
            },
            ms(50),
        );
    }
    let recording = recorder.stop();
    assert_eq!(recording.duration_us, 3_000);
    assert_eq!(
        recording.events,
        [12.5, 13.0].map(|x| RecordedEventEntry {
            window_id: 9,
            timestamp_us: 3_000,
            event: RecordedEvent::PointerMoved { x, y: 24.0 },
        })
    );
}

#[test]
fn scene_digest_is_deterministic_and_detects_pixel_changes() {
    let image_a = RgbaImage::new(
        PixelSize {
            width: 2,
            height: 1,
        },
        vec![10, 20, 30, 255, 40, 50, 60, 255],
    )
    .unwrap();
    let image_b = RgbaImage::new(
        PixelSize {
            width: 2,
            height: 1,
        },
        vec![10, 20, 30, 255, 40, 50, 60, 255],
    )
    .unwrap();
    let image_c = RgbaImage::new(
        PixelSize {
            width: 2,
            height: 1,
        },
        vec![10, 20, 30, 255, 40, 50, 61, 255],
    )
    .unwrap();

    let digest_a = SceneDigest::from_rgba_image(&image_a);
    let digest_b = SceneDigest::from_rgba_image(&image_b);
    let digest_c = SceneDigest::from_rgba_image(&image_c);

    assert_eq!(digest_a, digest_b);
    assert_ne!(digest_a, digest_c);
    assert_eq!(digest_a.to_hex().len(), 16);
}
