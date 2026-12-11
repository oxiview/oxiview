use super::*;
use oxiview_base::Point;
use oxiview_base::{Color, Rect, Size};
use std::path::PathBuf;
use std::sync::{Barrier, mpsc};

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}
fn attributes() -> WindowAttributes {
    WindowAttributes {
        title: "headless".into(),
        logical_size: Size::new(100.0, 50.0),
        resize_timeout: ms(100),
    }
}
fn token(event: WindowEvent) -> ResizeToken {
    match event {
        WindowEvent::Resized { token, .. } => token,
        other => panic!("expected resize: {other:?}"),
    }
}
fn run(test: impl FnOnce(Box<dyn WindowEndpoint>, Driver) + Send) {
    let (platform, driver) = HeadlessPlatform::new(ms(10)).unwrap();
    thread::scope(|scope| {
        platform
            .run(|ctx| {
                assert_eq!(ctx.capabilities(), capabilities());
                let mut created = ctx.create_window(attributes())?;
                assert_eq!(created.main.id(), created.endpoint.id());
                // No initial resize can appear before initialization returns.
                assert_eq!(created.endpoint.poll_event()?, None);
                scope.spawn(move || {
                    let mut endpoint = created.endpoint;
                    let initial_event = endpoint.wait_event().unwrap();
                    assert!(matches!(initial_event, WindowEvent::Resized { predicted_presentation_timestamp, refresh_interval, .. } if predicted_presentation_timestamp == ms(10) && refresh_interval == ms(10)));
                    let initial = token(initial_event);
                    endpoint.acknowledge_resize(initial).unwrap();
                    test(endpoint, driver);
                });
                Ok(())
            })
            .unwrap();
    });
}

#[test]
fn idle_and_coalesced_vsync_policy_surface_and_clock() {
    run(|mut e, d| {
        assert_eq!(e.capabilities(), capabilities());
        assert!(
            e.capabilities()
                .system_preferences
                .contains(&SystemPreference::TextScale)
        );
        assert_eq!(e.capabilities().system_preferences.len(), 5);
        assert_eq!(e.preferences(), SystemPreferences::default());
        assert!(!e.capabilities().underlay_surface);
        assert!(e.underlay_surface_handle().unwrap().is_none());
        assert!(e.native_surface_handle().unwrap().is_none());
        d.advance_by(ms(10_000)).unwrap();
        assert_eq!(d.now().unwrap(), e.now());
        assert_eq!(e.poll_event().unwrap(), None);
        assert_eq!(d.counters(e.id()).unwrap().frames, 0);
        e.request_frame().unwrap();
        e.request_frame().unwrap();
        for policy in [
            FramePolicy::ContinuousWindow,
            FramePolicy::ContinuousLayer(LayerId::allocate()),
        ] {
            assert!(e.capabilities().supports_frame_policy(policy));
            e.set_frame_policy(policy).unwrap();
        }
        e.set_frame_policy(FramePolicy::OnDemand).unwrap();
        d.advance_by(ms(9)).unwrap();
        assert_eq!(e.poll_event().unwrap(), None);
        d.advance_by(ms(100)).unwrap();
        assert_eq!(
            e.wait_event().unwrap(),
            WindowEvent::Frame {
                predicted_presentation_timestamp: ms(10_010),
                refresh_interval: ms(10),
            }
        );
        assert_eq!(d.counters(e.id()).unwrap().frames, 1);
        e.set_frame_policy(FramePolicy::OnDemand).unwrap();
        d.advance_by(ms(1000)).unwrap();
        assert_eq!(e.poll_event().unwrap(), None);
        e.request_frame().unwrap();
        d.advance_to(ms(11_110)).unwrap();
        assert!(
            matches!(e.wait_event().unwrap(), WindowEvent::Frame { predicted_presentation_timestamp, .. } if predicted_presentation_timestamp == ms(11_110))
        );
    });
}

#[path = "frame_policy_tests.rs"]
mod frame_policy_tests;

#[test]
fn injected_events_preserve_capture_time_and_fifo() {
    run(|mut e, d| {
        let p = Point::new(2.0, 3.0);
        d.advance_to(ms(20)).unwrap();
        d.pointer_moved(e.id(), p, Some(ms(3))).unwrap();
        d.pointer_button(e.id(), PointerButton::Primary, true, p, None)
            .unwrap();
        let keys = [
            (KeyAction::Press, true, false, Some(ms(1))),
            (KeyAction::Repeat, true, true, Some(ms(2))),
            (KeyAction::Release, false, false, None),
        ];
        for (action, _, _, timestamp) in keys {
            d.key(e.id(), KeyCode::KeyA, action, timestamp).unwrap();
        }
        d.request_redraw(e.id()).unwrap();
        d.request_user_close(e.id()).unwrap();
        assert_eq!(
            e.wait_event().unwrap(),
            WindowEvent::PointerMoved {
                position: p,
                timestamp: ms(3)
            }
        );
        assert_eq!(
            e.wait_event().unwrap(),
            WindowEvent::PointerButton {
                button: PointerButton::Primary,
                pressed: true,
                position: p,
                timestamp: ms(20)
            }
        );
        for (_, pressed, repeat, timestamp) in keys {
            assert_eq!(
                e.wait_event().unwrap(),
                WindowEvent::Key {
                    code: KeyCode::KeyA,
                    logical: LogicalKey::Character("a".into()),
                    modifiers: KeyModifiers::default(),
                    pressed,
                    repeat,
                    timestamp: timestamp.unwrap_or(ms(20))
                }
            );
        }
        assert_eq!(e.wait_event().unwrap(), WindowEvent::RedrawRequested);
        assert_eq!(e.wait_event().unwrap(), WindowEvent::CloseRequested);
        assert_eq!(e.poll_event().unwrap(), None);
        assert_eq!(d.counters(e.id()).unwrap().frames, 0);
    });
}

#[test]
fn rich_key_replay_preserves_independent_identities_and_modifiers() {
    run(|mut endpoint, driver| {
        let id = endpoint.id();
        driver.advance_to(ms(50)).unwrap();
        let key = KeyTransition {
            code: KeyCode::KeyQ,
            logical: LogicalKey::Character("a".into()),
            modifiers: KeyModifiers {
                shift: true,
                control: false,
                alt: true,
                meta: true,
            },
            pressed: true,
            repeat: false,
            timestamp: Some(ms(30)),
        };
        let transitions = [
            key.clone(),
            KeyTransition {
                repeat: true,
                timestamp: Some(ms(41)),
                ..key.clone()
            },
            KeyTransition {
                logical: LogicalKey::Unidentified,
                modifiers: KeyModifiers::default(),
                pressed: false,
                timestamp: None,
                ..key
            },
        ];
        for transition in &transitions {
            driver.key_transition(id, transition.clone()).unwrap();
        }
        for transition in transitions {
            assert_eq!(
                endpoint.wait_event().unwrap(),
                WindowEvent::Key {
                    code: transition.code,
                    logical: transition.logical,
                    modifiers: transition.modifiers,
                    pressed: transition.pressed,
                    repeat: transition.repeat,
                    timestamp: transition.timestamp.unwrap_or(ms(50)),
                }
            );
        }
        assert_eq!(endpoint.poll_event().unwrap(), None);
        assert_eq!(driver.counters(id).unwrap().frames, 0);
    });
}

#[test]
fn preference_snapshots_are_ordered_across_initial_resize() {
    let initial = SystemPreferences {
        appearance: Some(SystemAppearance::Light),
        accent_color: Some(Color::from_rgba8(0, 110, 190, 255)),
        increased_contrast: Some(false),
        reduced_motion: Some(false),
        text_scale: Some(1.125),
    };
    let startup = SystemPreferences {
        appearance: Some(SystemAppearance::Dark),
        accent_color: Some(Color::from_rgba8(225, 145, 40, 255)),
        increased_contrast: Some(true),
        reduced_motion: Some(true),
        text_scale: None,
    };
    let unavailable = SystemPreferences::default();
    let (platform, driver) = HeadlessPlatform::new_with_preferences(ms(10), initial).unwrap();
    thread::scope(|scope| {
        platform
            .run(|ctx| {
                let created = ctx.create_window(attributes())?;
                let id = created.endpoint.id();
                driver.preferences_changed(id, startup)?;
                driver.preferences_changed(id, startup)?;

                scope.spawn(move || {
                    let mut endpoint = created.endpoint;
                    assert_eq!(endpoint.preferences(), initial);
                    for _ in 0..2 {
                        assert_eq!(
                            endpoint.wait_event().unwrap(),
                            WindowEvent::PreferencesChanged {
                                preferences: startup,
                            }
                        );
                    }
                    let initial_resize = token(endpoint.wait_event().unwrap());
                    endpoint.acknowledge_resize(initial_resize).unwrap();
                    driver.preferences_changed(id, unavailable).unwrap();
                    assert_eq!(
                        endpoint.wait_event().unwrap(),
                        WindowEvent::PreferencesChanged {
                            preferences: unavailable,
                        }
                    );
                    assert_eq!(endpoint.preferences(), initial);
                    assert_eq!(endpoint.poll_event().unwrap(), None);
                    assert_eq!(driver.counters(id).unwrap().frames, 0);
                });
                Ok(())
            })
            .unwrap();
    });
}

#[test]
fn pointer_exit_and_interruption_remain_distinct_and_preserve_fifo() {
    run(|mut endpoint, driver| {
        let id = endpoint.id();
        let outside = Point::new(-24.0, 85.0);
        driver.advance_to(ms(20)).unwrap();
        driver.pointer_left(id, Some(ms(4))).unwrap();
        driver.pointer_moved(id, outside, Some(ms(5))).unwrap();
        driver
            .pointer_button(id, PointerButton::Primary, false, outside, Some(ms(6)))
            .unwrap();
        driver.activation_changed(id, false, Some(ms(7))).unwrap();
        driver.visibility_changed(id, false, Some(ms(8))).unwrap();
        driver.pointer_interrupted(id, None).unwrap();
        driver.visibility_changed(id, true, None).unwrap();
        driver.activation_changed(id, true, None).unwrap();

        let expected = [
            WindowEvent::PointerLeft { timestamp: ms(4) },
            WindowEvent::PointerMoved {
                position: outside,
                timestamp: ms(5),
            },
            WindowEvent::PointerButton {
                button: PointerButton::Primary,
                pressed: false,
                position: outside,
                timestamp: ms(6),
            },
            WindowEvent::ActivationChanged {
                active: false,
                timestamp: ms(7),
            },
            WindowEvent::VisibilityChanged {
                visible: false,
                timestamp: ms(8),
            },
            WindowEvent::PointerInterrupted { timestamp: ms(20) },
            WindowEvent::VisibilityChanged {
                visible: true,
                timestamp: ms(20),
            },
            WindowEvent::ActivationChanged {
                active: true,
                timestamp: ms(20),
            },
        ];
        for event in expected {
            assert_eq!(endpoint.wait_event().unwrap(), event);
        }
        assert_eq!(endpoint.poll_event().unwrap(), None);
        assert_eq!(driver.counters(id).unwrap().frames, 0);
    });
}

#[test]
fn lifecycle_input_is_rejected_after_window_destruction() {
    run(|mut endpoint, driver| {
        let id = endpoint.id();
        endpoint.request_close().unwrap();
        assert_eq!(endpoint.wait_event().unwrap(), WindowEvent::Destroyed);
        for result in [
            driver.pointer_left(id, None),
            driver.activation_changed(id, false, None),
            driver.visibility_changed(id, false, None),
            driver.pointer_interrupted(id, None),
            driver.preferences_changed(id, SystemPreferences::default()),
        ] {
            assert!(matches!(
                result,
                Err(DriverError::Platform(Error::WindowDestroyed))
            ));
        }
    });
}

#[test]
fn resize_ack_supersession_zero_size_and_main_thread_wait() {
    let (platform, d) = HeadlessPlatform::new(ms(10)).unwrap();
    thread::scope(|scope| {
        let (tx, rx) = mpsc::channel();
        let controller = d.clone();
        scope.spawn(move || {
            let (id, initial) = rx.recv().unwrap();
            controller.wait_until_blocked(id, WaitKind::Resize).unwrap();
            // Frame requests remain serviceable while the simulated main thread waits.
            controller.advance_by(ms(10)).unwrap();
            assert_eq!(
                controller.wait_resize(id, initial).unwrap(),
                ResizeOutcome::Acknowledged
            );
        });
        platform
            .run(|ctx| {
                let created = ctx.create_window(attributes())?;
                let id = created.main.id();
                // Exercise a blocking main-thread wait after startup using a separate
                // controller designated as main for resize, as the port has no pump callback.
                let d = d.clone();
                scope.spawn(move || {
                    let mut e = created.endpoint;
                    let initial = token(e.wait_event().unwrap());
                    let waiter = d.clone();
                    e.request_frame().unwrap();
                    thread::scope(|scope| {
                        scope.spawn(move || {
                            tx.send((id, initial)).unwrap();
                            assert_eq!(
                                waiter.wait_resize(id, initial).unwrap(),
                                ResizeOutcome::Acknowledged
                            );
                        });
                        d.wait_until_blocked(id, WaitKind::Resize).unwrap();
                        assert!(matches!(e.wait_event().unwrap(), WindowEvent::Frame { .. }));
                        e.acknowledge_resize(initial).unwrap();
                    });
                    assert!(matches!(
                        e.acknowledge_resize(initial),
                        Err(Error::InvalidResizeToken)
                    ));
                    assert!(matches!(
                        e.acknowledge_resize(ResizeToken::new(WindowId::new(999), 1)),
                        Err(Error::InvalidResizeToken)
                    ));
                    let size = PhysicalSize {
                        width: 0,
                        height: 0,
                    };
                    let first = d.resize(id, size, 2.0).unwrap();
                    assert_eq!(
                        e.wait_event().unwrap(),
                        WindowEvent::ScaleFactorChanged { scale_factor: 2.0 }
                    );
                    assert_eq!(
                        e.wait_event().unwrap(),
                        WindowEvent::Resized {
                            display_sync: false,
                            physical_size: size,
                            scale_factor: 2.0,
                            predicted_presentation_timestamp: ms(20),
                            refresh_interval: ms(10),
                            token: first
                        }
                    );
                    let second = d.resize(id, size, 2.0).unwrap();
                    assert_ne!(first, second);
                    assert_eq!(d.wait_resize(id, first).unwrap(), ResizeOutcome::Superseded);
                    assert!(matches!(
                        e.acknowledge_resize(first),
                        Err(Error::InvalidResizeToken)
                    ));
                    assert_eq!(token(e.wait_event().unwrap()), second);
                    e.acknowledge_resize(second).unwrap();
                    assert_eq!(
                        d.resize_outcome(id, second).unwrap(),
                        Some(ResizeOutcome::Acknowledged)
                    );
                    assert_eq!(d.counters(id).unwrap().resize_acknowledgements, 2);
                });
                Ok(())
            })
            .unwrap();
    });
}

#[test]
fn virtual_timeout_releases_wait_and_invalidates_token() {
    run(|mut e, d| {
        let id = e.id();
        let t = d
            .resize(
                id,
                PhysicalSize {
                    width: 20,
                    height: 30,
                },
                1.0,
            )
            .unwrap();
        assert_eq!(token(e.wait_event().unwrap()), t);
        thread::scope(|scope| {
            let waiter = d.clone();
            let handle = scope.spawn(move || waiter.wait_resize(id, t).unwrap());
            d.wait_until_blocked(id, WaitKind::Resize).unwrap();
            d.advance_by(ms(99)).unwrap();
            assert_eq!(d.resize_outcome(id, t).unwrap(), None);
            d.advance_by(ms(1)).unwrap();
            assert_eq!(handle.join().unwrap(), ResizeOutcome::TimedOut);
        });
        assert_eq!(d.counters(id).unwrap().resize_timeouts, 1);
        assert!(matches!(
            e.acknowledge_resize(t),
            Err(Error::InvalidResizeToken)
        ));
        d.advance_by(ms(1000)).unwrap();
        assert_eq!(d.counters(id).unwrap().resize_timeouts, 1);
    });
}

#[test]
fn deadline_waits_virtual_time_event_precedence_and_termination() {
    run(|mut e, d| {
        let id = e.id();
        thread::scope(|scope| {
            let d2 = d.clone();
            scope.spawn(move || {
                d2.wait_until_blocked(id, WaitKind::Event).unwrap();
                d2.advance_to(ms(25)).unwrap();
            });
            assert_eq!(e.wait_event_until(ms(25)).unwrap(), None);
        });
        thread::scope(|scope| {
            let d2 = d.clone();
            scope.spawn(move || {
                d2.wait_until_blocked(id, WaitKind::Event).unwrap();
                d2.request_redraw(id).unwrap();
            });
            assert_eq!(
                e.wait_event_until(ms(100)).unwrap(),
                Some(WindowEvent::RedrawRequested)
            );
        });
        d.request_redraw(id).unwrap();
        assert_eq!(
            e.wait_event_until(Duration::ZERO).unwrap(),
            Some(WindowEvent::RedrawRequested)
        );
        e.request_close().unwrap();
        e.request_close().unwrap();
        assert_eq!(
            e.wait_event_until(Duration::ZERO).unwrap(),
            Some(WindowEvent::Destroyed)
        );
        assert!(matches!(
            e.wait_event_until(Duration::ZERO),
            Err(Error::WindowDestroyed)
        ));
        assert!(matches!(e.wait_event(), Err(Error::WindowDestroyed)));
        assert!(matches!(e.poll_event(), Err(Error::WindowDestroyed)));
        assert!(matches!(
            e.underlay_surface_handle(),
            Err(Error::WindowDestroyed)
        ));
        assert!(matches!(
            e.native_surface_handle(),
            Err(Error::WindowDestroyed)
        ));
        assert!(matches!(e.request_frame(), Err(Error::WindowDestroyed)));
        assert!(matches!(e.waker().wake(), Err(Error::WindowDestroyed)));
    });
}

#[test]
fn cross_thread_wakes_coalesce_and_unblock_both_waits() {
    run(|mut e, d| {
        let id = e.id();
        let w = e.waker();
        thread::scope(|scope| {
            scope.spawn(|| {
                d.wait_until_blocked(id, WaitKind::Event).unwrap();
                w.wake().unwrap();
            });
            assert_eq!(e.wait_event().unwrap(), WindowEvent::Wake);
        });
        let barrier = Arc::new(Barrier::new(3));
        thread::scope(|scope| {
            for w in [w.clone(), e.waker()] {
                let barrier = barrier.clone();
                scope.spawn(move || {
                    barrier.wait();
                    w.wake().unwrap();
                });
            }
            barrier.wait();
        });
        assert_eq!(e.poll_event().unwrap(), Some(WindowEvent::Wake));
        assert_eq!(e.poll_event().unwrap(), None);
        w.wake().unwrap();
        w.presentation_ready().unwrap();
        w.wake().unwrap();
        assert_eq!(e.poll_event().unwrap(), Some(WindowEvent::Wake));
        assert_eq!(
            e.poll_event().unwrap(),
            Some(WindowEvent::PresentationReady)
        );
        assert_eq!(e.poll_event().unwrap(), None);
        thread::scope(|scope| {
            scope.spawn(|| {
                d.wait_until_blocked(id, WaitKind::Event).unwrap();
                w.wake().unwrap();
            });
            assert_eq!(
                e.wait_event_until(ms(100)).unwrap(),
                Some(WindowEvent::Wake)
            );
        });
        drop(e);
        assert!(matches!(w.wake(), Err(Error::WindowDestroyed)));
        assert!(matches!(
            w.presentation_ready(),
            Err(Error::WindowDestroyed)
        ));
    });
}

#[test]
fn event_notifier_capture_can_reenter_backend_on_replacement_and_endpoint_drop() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct ReadClockOnDrop(Driver, Arc<AtomicUsize>);
    impl Drop for ReadClockOnDrop {
        fn drop(&mut self) {
            assert_eq!(self.0.now().unwrap(), Duration::ZERO);
            self.1.fetch_add(1, Ordering::Relaxed);
        }
    }

    let (done, finished) = mpsc::channel();
    // A mutex reentry regression must time out without joining the blocked worker.
    let worker = thread::spawn(move || {
        run(|mut endpoint, driver| {
            let drops = Arc::new(AtomicUsize::new(0));
            let notifications = Arc::new(AtomicUsize::new(0));
            for expected_drops in 0..2 {
                let capture = ReadClockOnDrop(driver.clone(), drops.clone());
                let notified = notifications.clone();
                endpoint
                    .set_event_notifier(Arc::new(move || {
                        let _ = &capture;
                        notified.fetch_add(1, Ordering::Relaxed);
                    }))
                    .unwrap();
                assert_eq!(drops.load(Ordering::Relaxed), expected_drops);
                assert_eq!(notifications.load(Ordering::Relaxed), expected_drops + 1);
            }
            let waker = endpoint.waker();
            waker.wake().unwrap();
            waker.wake().unwrap();
            assert_eq!(notifications.load(Ordering::Relaxed), 3);
            drop(endpoint);
            assert_eq!(notifications.load(Ordering::Relaxed), 4);
            assert_eq!(drops.load(Ordering::Relaxed), 2);
        });
        done.send(()).unwrap();
    });
    finished
        .recv_timeout(Duration::from_secs(5))
        .expect("event notifier replacement or endpoint teardown stalled");
    worker.join().unwrap();
}

#[test]
fn main_close_exit_and_initialization_error_cleanup() {
    for mode in 0..3 {
        let (p, _) = HeadlessPlatform::new(ms(10)).unwrap();
        thread::scope(|scope| {
            let result = p.run(|ctx| {
                let mut first = ctx.create_window(attributes())?;
                let second = ctx.create_window(attributes())?;
                assert_ne!(first.main.id(), second.main.id());
                if mode == 0 {
                    first.main.request_close()?;
                    first.main.request_close()?;
                    let mut main = second.main;
                    main.request_close()?;
                } else if mode == 1 {
                    ctx.request_exit()?;
                    ctx.request_exit()?;
                    assert!(ctx.create_window(attributes()).is_err());
                }
                for mut e in [first.endpoint, second.endpoint] {
                    scope.spawn(move || {
                        assert_eq!(e.wait_event().unwrap(), WindowEvent::Destroyed);
                        assert!(matches!(e.wait_event(), Err(Error::WindowDestroyed)));
                    });
                }
                if mode == 2 {
                    Err(Error::OperationFailed("initialization failed".into()))
                } else {
                    Ok(())
                }
            });
            assert_eq!(result.is_err(), mode == 2);
        });
    }
}

#[test]
fn invalid_configuration_and_clock_are_rejected_without_changes() {
    assert!(HeadlessPlatform::new(Duration::ZERO).is_err());
    let (p, _) = HeadlessPlatform::new(ms(10)).unwrap();
    p.run(|ctx| {
        for mut a in [attributes(), attributes(), attributes()] {
            a.title = "bad\0title".into();
            assert!(matches!(
                ctx.create_window(a),
                Err(Error::InvalidWindowAttributes(_))
            ));
        }
        let mut a = attributes();
        a.logical_size = Size::new(f64::NAN, 0.0);
        assert!(ctx.create_window(a).is_err());
        let mut a = attributes();
        a.resize_timeout = Duration::ZERO;
        assert!(ctx.create_window(a).is_err());
        Ok(())
    })
    .unwrap();
    run(|e, d| {
        d.advance_by(ms(2)).unwrap();
        assert!(d.advance_to(ms(1)).is_err());
        assert!(d.advance_by(Duration::MAX).is_err());
        assert_eq!(d.now().unwrap(), ms(2));
        assert!(
            d.resize(
                e.id(),
                PhysicalSize {
                    width: 1,
                    height: 1
                },
                f64::NAN
            )
            .is_err()
        );
    });
}

#[test]
fn poisoned_state_is_an_explicit_error() {
    let (p, d) = HeadlessPlatform::new(ms(10)).unwrap();
    thread::scope(|scope| {
        let shared = d.shared.clone();
        assert!(
            scope
                .spawn(move || {
                    let _guard = shared.state.lock().unwrap();
                    panic!("intentional poison");
                })
                .join()
                .is_err()
        );
    });
    assert!(matches!(d.now(), Err(DriverError::Poisoned)));
    assert!(matches!(p.run(|_| Ok(())), Err(Error::OperationFailed(_))));
}

#[test]
fn timeout_trace_contains_window_token_and_timeout() {
    use std::sync::atomic::{AtomicBool, Ordering};
    struct Capture(Arc<AtomicBool>);
    impl tracing::Subscriber for Capture {
        fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
            true
        }
        fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
            tracing::span::Id::from_u64(1)
        }
        fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
        fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
        fn event(&self, event: &tracing::Event<'_>) {
            struct Fields(Vec<String>);
            impl tracing::field::Visit for Fields {
                fn record_debug(
                    &mut self,
                    field: &tracing::field::Field,
                    value: &dyn std::fmt::Debug,
                ) {
                    self.0.push(format!("{}={value:?}", field.name()));
                }
            }
            let mut fields = Fields(Vec::new());
            event.record(&mut fields);
            let text = fields.0.join(" ");
            if text.contains("window=WindowId")
                && text.contains("token=ResizeToken")
                && text.contains("timeout=100ms")
                && text.contains("headless resize timed out")
            {
                self.0.store(true, Ordering::SeqCst);
            }
        }
        fn enter(&self, _: &tracing::span::Id) {}
        fn exit(&self, _: &tracing::span::Id) {}
    }
    run(|mut e, d| {
        let captured = Arc::new(AtomicBool::new(false));
        let dispatch = tracing::Dispatch::new(Capture(captured.clone()));
        let t = d
            .resize(
                e.id(),
                PhysicalSize {
                    width: 1,
                    height: 1,
                },
                1.0,
            )
            .unwrap();
        assert_eq!(token(e.wait_event().unwrap()), t);
        tracing::dispatcher::with_default(&dispatch, || d.advance_by(ms(100)).unwrap());
        assert!(captured.load(Ordering::SeqCst));
    });
}

#[test]
fn pending_wait_is_released_by_destruction() {
    let (p, d) = HeadlessPlatform::new(ms(10)).unwrap();
    thread::scope(|scope| {
        p.run(|ctx| {
            let created = ctx.create_window(attributes())?;
            let mut main = created.main;
            let id = main.id();
            scope.spawn(move || {
                let mut e = created.endpoint;
                assert_eq!(
                    e.wait_event_until(ms(100)).unwrap(),
                    Some(WindowEvent::Destroyed)
                );
                assert!(matches!(
                    e.wait_event_until(ms(100)),
                    Err(Error::WindowDestroyed)
                ));
            });
            d.wait_until_blocked(id, WaitKind::Event).unwrap();
            main.request_close()?;
            Ok(())
        })
        .unwrap();
    });
}

#[test]
fn dropping_main_alone_keeps_window_alive_and_drop_endpoint_closes_loop() {
    let (p, d) = HeadlessPlatform::new(ms(10)).unwrap();
    let (tx, rx) = mpsc::channel();
    thread::scope(|scope| {
        p.run(|ctx| {
            let created = ctx.create_window(attributes())?;
            drop(created.main);
            scope.spawn(move || {
                let mut e = created.endpoint;
                let initial = token(e.wait_event().unwrap());
                e.acknowledge_resize(initial).unwrap();
                d.request_redraw(e.id()).unwrap();
                assert_eq!(e.wait_event().unwrap(), WindowEvent::RedrawRequested);
                tx.send(e.waker()).unwrap();
                // Endpoint drop alone ends the loop.
            });
            Ok(())
        })
        .unwrap();
    });
    assert!(matches!(
        rx.recv().unwrap().wake(),
        Err(Error::WindowDestroyed)
    ));
}

#[test]
fn resize_prediction_between_and_on_boundaries() {
    run(|mut e, d| {
        for (now, prediction) in [(ms(3), ms(10)), (ms(10), ms(20))] {
            d.advance_to(now).unwrap();
            let token = d
                .resize(
                    e.id(),
                    PhysicalSize {
                        width: 12,
                        height: 8,
                    },
                    1.0,
                )
                .unwrap();
            assert!(
                matches!(e.wait_event().unwrap(), WindowEvent::Resized { predicted_presentation_timestamp, refresh_interval, .. } if predicted_presentation_timestamp == prediction && refresh_interval == ms(10))
            );
            e.acknowledge_resize(token).unwrap();
        }
    });
}

#[test]
fn editor_services_inject_reordered_replies_and_stale_input() {
    run(|mut endpoint, driver| {
        use oxiview_base::Rect;

        let id = endpoint.id();
        let paste = RequestId(1);
        let cut = RequestId(2);
        let open = RequestId(3);
        let save = RequestId(4);
        let snapshot = TextInputSnapshot {
            session: TextInputSession(19),
            revision: 2,
            acknowledged: 0,
            text: "你😀".into(),
            selection: 3..7,
            marked: None,
            caret: Rect::new(30.0, 2.0, 31.0, 18.0),
            geometry: Vec::new(),
            read_only: false,
            secure: false,
            can_undo: false,
            can_redo: false,
        };
        let read = ClipboardRequest::Read { id: paste };
        let write = ClipboardRequest::Write {
            id: cut,
            text: "😀".into(),
        };
        let open_request = FilePanelRequest {
            id: open,
            kind: FilePanelKind::Open,
        };
        let save_request = FilePanelRequest {
            id: save,
            kind: FilePanelKind::Save {
                suggested_name: Some("你好.md".into()),
            },
        };
        endpoint
            .flush_platform(vec![
                PlatformCommand::TextInput(Some(snapshot.clone())),
                PlatformCommand::Clipboard(read.clone()),
                PlatformCommand::Clipboard(write.clone()),
                PlatformCommand::FilePanel(open_request.clone()),
                PlatformCommand::FilePanel(save_request.clone()),
            ])
            .unwrap();
        assert_eq!(endpoint.editor_capabilities(), EditorCapabilities::all());
        assert_eq!(driver.text_input_snapshot(id).unwrap(), Some(snapshot));
        assert_eq!(driver.clipboard_requests(id).unwrap(), [read, write]);
        assert_eq!(
            driver.file_panel_requests(id).unwrap(),
            [open_request, save_request]
        );

        assert_editor_replies(&mut *endpoint, &driver, [paste, cut, open, save]);

        assert_eq!(driver.counters(id).unwrap().frames, 0);
        endpoint
            .flush_platform(vec![PlatformCommand::TextInput(None)])
            .unwrap();
        assert_eq!(driver.text_input_snapshot(id).unwrap(), None);
    });
}

fn assert_editor_replies(
    endpoint: &mut dyn WindowEndpoint,
    driver: &Driver,
    [paste, cut, open, save]: [RequestId; 4],
) {
    let id = endpoint.id();
    let late_edit = TextInputEvent {
        session: TextInputSession(13),
        revision: 1,
        sequence: 5,
        timestamp: ms(7),
        edit: TextInputEdit::Commit {
            range: 1..2,
            text: "stale".into(),
            kind: TextCommitKind::Composition,
        },
    };
    let position = Point::new(4.0, 5.0);
    driver.text_input(id, late_edit.clone()).unwrap();
    driver
        .wheel(id, position, -12.0, 24.0, Some(ms(8)))
        .unwrap();
    driver
        .clipboard_reply(id, cut, Err("board changed".into()))
        .unwrap();
    driver.file_panel_reply(id, save, Ok(None)).unwrap();
    driver
        .file_panel_reply(id, open, Ok(Some(PathBuf::from("/notes/你好.md"))))
        .unwrap();
    driver
        .clipboard_reply(
            id,
            paste,
            Ok(ClipboardResponse::Read(Some("中文 😀".into()))),
        )
        .unwrap();
    driver
        .clipboard_reply(id, paste, Ok(ClipboardResponse::Read(None)))
        .expect_err("identity is retired after its reply");

    let expected = [
        WindowEvent::TextInput(late_edit),
        WindowEvent::Wheel {
            position,
            delta_x: -12.0,
            delta_y: 24.0,
            timestamp: ms(8),
        },
        WindowEvent::Clipboard {
            id: cut,
            result: Err("board changed".into()),
        },
        WindowEvent::FilePanel {
            id: save,
            result: Ok(None),
        },
        WindowEvent::FilePanel {
            id: open,
            result: Ok(Some(PathBuf::from("/notes/你好.md"))),
        },
        WindowEvent::Clipboard {
            id: paste,
            result: Ok(ClipboardResponse::Read(Some("中文 😀".into()))),
        },
    ];
    for event in expected {
        assert_eq!(endpoint.wait_event().unwrap(), event);
    }
}

fn run_two(test: impl FnOnce(Box<dyn WindowEndpoint>, Box<dyn WindowEndpoint>, Driver) + Send) {
    let (platform, driver) = HeadlessPlatform::new(ms(10)).unwrap();
    thread::scope(|scope| {
        platform
            .run(|ctx| {
                let mut first = ctx.create_window(attributes())?.endpoint;
                let mut second = ctx.create_window(attributes())?.endpoint;
                assert_ne!(first.id(), second.id());
                scope.spawn(move || {
                    for endpoint in [&mut first, &mut second] {
                        let initial = token(endpoint.wait_event().unwrap());
                        endpoint.acknowledge_resize(initial).unwrap();
                    }
                    test(first, second, driver);
                });
                Ok(())
            })
            .unwrap();
    });
}

#[test]
fn pointer_cursor_commands_update_only_their_window() {
    run_two(|mut first, second, driver| {
        let id = first.id();
        let peer = second.id();
        assert!(!DesktopCapabilities::default().pointer_cursor);
        assert!(first.capabilities().desktop.pointer_cursor);
        assert_eq!(driver.pointer_cursor(id).unwrap(), PointerCursor::Default);
        assert_eq!(driver.pointer_cursor_commands(id).unwrap(), 0);

        let cursors = [
            PointerCursor::NotAllowed,
            PointerCursor::Text,
            PointerCursor::Hand,
            PointerCursor::ColResize,
            PointerCursor::RowResize,
            PointerCursor::Crosshair,
            PointerCursor::Grab,
            PointerCursor::Grabbing,
            PointerCursor::Default,
        ];
        for cursor in cursors {
            first
                .flush_platform(vec![PlatformCommand::SetPointerCursor(cursor)])
                .unwrap();
            assert_eq!(driver.pointer_cursor(id).unwrap(), cursor);
        }
        assert_eq!(driver.pointer_cursor(peer).unwrap(), PointerCursor::Default);
        assert_eq!(driver.pointer_cursor_commands(peer).unwrap(), 0);

        let command = PlatformCommand::SetPointerCursor(PointerCursor::NotAllowed);
        first
            .flush_platform(vec![command.clone(), command])
            .unwrap();
        let commands = cursors.len() as u64 + 2;
        assert_eq!(driver.pointer_cursor_commands(id).unwrap(), commands);
        first.request_close().unwrap();
        assert_eq!(driver.pointer_cursor(id).unwrap(), PointerCursor::Default);
        assert_eq!(driver.pointer_cursor_commands(id).unwrap(), commands);
    });
}

fn desktop_command(id: u64, command: DesktopCommand) -> PlatformCommand {
    PlatformCommand::Desktop(DesktopRequest {
        id: RequestId(id),
        command,
    })
}

fn desktop_response(
    id: u64,
    result: std::result::Result<DesktopResponse, DesktopError>,
) -> WindowEvent {
    WindowEvent::Desktop(DesktopEvent::Response {
        id: RequestId(id),
        result,
    })
}

#[test]
fn desktop_clipboard_is_shared_and_plain_text_writes_require_fixture_success() {
    run_two(|mut first, mut second, driver| {
        assert_eq!(first.capabilities().desktop, DesktopCapabilities::all());
        let contents = ClipboardContents {
            text: Some("中文 😀".into()),
            png: Some(vec![1, 2, 3]),
        };
        first
            .flush_platform(vec![desktop_command(
                1,
                DesktopCommand::WriteClipboard(contents.clone()),
            )])
            .unwrap();
        assert_eq!(
            first.poll_event().unwrap(),
            Some(desktop_response(1, Ok(DesktopResponse::Applied)))
        );
        assert_eq!(second.poll_event().unwrap(), None);

        let first_id = first.id();
        for (id, result) in [
            (2, Err("clipboard changed".into())),
            (3, Ok(ClipboardResponse::Written)),
        ] {
            let write = ClipboardRequest::Write {
                id: RequestId(id),
                text: "plain".into(),
            };
            first
                .flush_platform(vec![PlatformCommand::Clipboard(write.clone())])
                .unwrap();
            assert_eq!(driver.clipboard_requests(first_id).unwrap(), [write]);
            assert_eq!(first.poll_event().unwrap(), None);
            driver
                .clipboard_reply(first_id, RequestId(id), result.clone())
                .unwrap();
            assert_eq!(
                first.poll_event().unwrap(),
                Some(WindowEvent::Clipboard {
                    id: RequestId(id),
                    result
                })
            );
            second
                .flush_platform(vec![desktop_command(id, DesktopCommand::ReadClipboard)])
                .unwrap();
            let expected = if id == 2 {
                contents.clone()
            } else {
                ClipboardContents {
                    text: Some("plain".into()),
                    png: None,
                }
            };
            assert_eq!(
                second.poll_event().unwrap(),
                Some(desktop_response(
                    id,
                    Ok(DesktopResponse::Clipboard(expected))
                ))
            );
        }
    });
}

#[test]
fn desktop_panels_reject_same_window_overlap_and_share_exclusion_with_file_panels() {
    run(|mut endpoint, driver| {
        let window = endpoint.id();
        let [blocked_by_legacy, active, blocked_by_desktop] = [1, 2, 3].map(|id| DesktopRequest {
            id: RequestId(id),
            command: DesktopCommand::OpenPanel(OpenPanelKind::Folder),
        });
        let legacy = FilePanelRequest {
            id: active.id,
            kind: FilePanelKind::Open,
        };
        let overlapping_legacy_id = RequestId(3);
        let busy = "A panel is already open for this window";
        endpoint
            .flush_platform(vec![
                PlatformCommand::FilePanel(legacy.clone()),
                PlatformCommand::Desktop(blocked_by_legacy.clone()),
            ])
            .unwrap();
        assert_eq!(
            endpoint.poll_event().unwrap(),
            Some(desktop_response(1, Err(DesktopError::Failed(busy.into()))))
        );
        assert_eq!(
            driver.file_panel_requests(window).unwrap().as_slice(),
            std::slice::from_ref(&legacy)
        );
        assert!(
            driver
                .desktop_panel_reply(window, legacy.id, Ok(None))
                .is_err()
        );
        driver
            .file_panel_reply(window, legacy.id, Ok(None))
            .unwrap();
        assert_eq!(
            endpoint.poll_event().unwrap(),
            Some(WindowEvent::FilePanel {
                id: legacy.id,
                result: Ok(None),
            })
        );

        endpoint
            .flush_platform(vec![
                PlatformCommand::Desktop(active.clone()),
                PlatformCommand::Desktop(blocked_by_desktop.clone()),
                PlatformCommand::FilePanel(FilePanelRequest {
                    id: overlapping_legacy_id,
                    kind: FilePanelKind::Open,
                }),
            ])
            .unwrap();
        assert_eq!(
            endpoint.poll_event().unwrap(),
            Some(desktop_response(3, Err(DesktopError::Failed(busy.into()))))
        );
        assert_eq!(
            endpoint.poll_event().unwrap(),
            Some(WindowEvent::FilePanel {
                id: overlapping_legacy_id,
                result: Err(busy.into()),
            })
        );
        assert!(driver.file_panel_requests(window).unwrap().is_empty());
        assert!(
            driver
                .file_panel_reply(window, overlapping_legacy_id, Ok(None))
                .is_err()
        );
        assert!(
            driver
                .desktop_panel_reply(window, blocked_by_desktop.id, Ok(None))
                .is_err()
        );
        assert_eq!(
            driver.take_desktop_requests(window).unwrap(),
            [blocked_by_legacy, active.clone(), blocked_by_desktop]
        );
        assert_eq!(endpoint.poll_event().unwrap(), None);
        driver
            .desktop_panel_reply(window, active.id, Ok(None))
            .unwrap();
        assert_eq!(
            endpoint.poll_event().unwrap(),
            Some(desktop_response(2, Ok(DesktopResponse::Panel(None))))
        );
        assert_eq!(endpoint.poll_event().unwrap(), None);
    });
}

#[test]
fn desktop_panel_fixtures_correlate_by_window_and_retire_on_completion_or_close() {
    run_two(|mut first, mut second, driver| {
        let first_id = first.id();
        let second_id = second.id();
        let open = |id, kind| desktop_command(id, DesktopCommand::OpenPanel(kind));
        first
            .flush_platform(vec![open(1, OpenPanelKind::Folder)])
            .unwrap();
        second
            .flush_platform(vec![open(1, OpenPanelKind::MultipleFiles)])
            .unwrap();
        assert_eq!(first.poll_event().unwrap(), None);
        assert_eq!(second.poll_event().unwrap(), None);

        let paths = vec![PathBuf::from("/one.md"), PathBuf::from("/two.md")];
        assert!(
            driver
                .desktop_panel_reply(first_id, RequestId(1), Ok(Some(paths.clone())))
                .is_err()
        );
        assert!(
            driver
                .desktop_panel_reply(second_id, RequestId(1), Ok(Some(Vec::new())))
                .is_err()
        );
        assert!(
            driver
                .desktop_panel_reply(second_id, RequestId(2), Ok(None))
                .is_err()
        );
        driver
            .desktop_panel_reply(second_id, RequestId(1), Ok(Some(paths.clone())))
            .unwrap();
        assert_eq!(
            second.poll_event().unwrap(),
            Some(desktop_response(1, Ok(DesktopResponse::Panel(Some(paths)))))
        );
        assert_eq!(first.poll_event().unwrap(), None);
        assert!(
            driver
                .desktop_panel_reply(second_id, RequestId(1), Ok(None))
                .is_err()
        );

        let folder = vec![PathBuf::from("/notes/数学")];
        driver
            .desktop_panel_reply(first_id, RequestId(1), Ok(Some(folder.clone())))
            .unwrap();
        assert_eq!(
            first.poll_event().unwrap(),
            Some(desktop_response(
                1,
                Ok(DesktopResponse::Panel(Some(folder)))
            ))
        );
        first
            .flush_platform(vec![open(2, OpenPanelKind::MultipleFiles)])
            .unwrap();
        assert!(
            driver
                .desktop_panel_reply(first_id, RequestId(1), Ok(None))
                .is_err()
        );
        let failure = DesktopError::Failed("panel unavailable".into());
        driver
            .desktop_panel_reply(first_id, RequestId(2), Err(failure.clone()))
            .unwrap();
        assert_eq!(
            first.poll_event().unwrap(),
            Some(desktop_response(2, Err(failure)))
        );
        first
            .flush_platform(vec![open(3, OpenPanelKind::Folder)])
            .unwrap();
        first.request_close().unwrap();
        assert_eq!(first.poll_event().unwrap(), Some(WindowEvent::Destroyed));
        assert!(matches!(
            driver.desktop_panel_reply(first_id, RequestId(3), Ok(None)),
            Err(DriverError::Platform(Error::WindowDestroyed))
        ));
        assert_eq!(second.poll_event().unwrap(), None);
    });
}

#[test]
fn menu_drop_and_chrome_observe_applied_desktop_requests() {
    run(|mut endpoint, driver| {
        let id = endpoint.id();
        assert_eq!(driver.window_chrome(id).unwrap(), WindowChrome::default());
        let action = MenuItemId(1);
        let disabled = MenuItemId(2);
        let menus = vec![Menu {
            title: "File".into(),
            items: vec![
                MenuItem::Action {
                    id: action,
                    title: "Open".into(),
                    enabled: true,
                },
                MenuItem::Separator,
                MenuItem::Action {
                    id: disabled,
                    title: "Save".into(),
                    enabled: false,
                },
            ],
        }];
        let chrome = WindowChrome {
            title_bar: TitleBarStyle::Extended,
            material: WindowMaterial::Sidebar,
        };
        let requests = [
            DesktopCommand::SetMenu(menus),
            DesktopCommand::SetDropAcceptance(DropAcceptance {
                files: true,
                text: false,
            }),
            DesktopCommand::SetWindowChrome(chrome),
        ]
        .into_iter()
        .zip(1..)
        .map(|(command, id)| DesktopRequest {
            id: RequestId(id),
            command,
        })
        .collect::<Vec<_>>();
        endpoint
            .flush_platform(
                requests
                    .iter()
                    .cloned()
                    .map(PlatformCommand::Desktop)
                    .collect(),
            )
            .unwrap();
        assert_eq!(driver.take_desktop_requests(id).unwrap(), requests);
        assert!(driver.take_desktop_requests(id).unwrap().is_empty());
        assert_eq!(driver.window_chrome(id).unwrap(), chrome);
        for request in requests {
            assert_eq!(
                endpoint.poll_event().unwrap(),
                Some(desktop_response(request.id.0, Ok(DesktopResponse::Applied)))
            );
        }

        assert!(driver.menu_activate(id, disabled).is_err());
        assert!(driver.menu_activate(id, MenuItemId(99)).is_err());
        driver.menu_activate(id, action).unwrap();
        assert_eq!(
            endpoint.poll_event().unwrap(),
            Some(WindowEvent::Desktop(DesktopEvent::MenuActivated(action)))
        );
        assert_drop_acceptance_changes(&mut *endpoint, &driver, action);
    });
}

fn assert_drop_acceptance_changes(
    endpoint: &mut dyn WindowEndpoint,
    driver: &Driver,
    action: MenuItemId,
) {
    let id = endpoint.id();
    let position = Point::new(10.0, 20.0);
    let payload = DropPayload {
        files: vec![PathBuf::from("/notes.md")],
        text: Some("notes".into()),
    };
    driver.drop_payload(id, position, payload.clone()).unwrap();
    assert_eq!(
        endpoint.poll_event().unwrap(),
        Some(WindowEvent::Desktop(DesktopEvent::Dropped {
            position,
            payload: DropPayload {
                files: payload.files.clone(),
                text: None
            },
        }))
    );
    endpoint
        .flush_platform(vec![
            desktop_command(4, DesktopCommand::SetMenu(Vec::new())),
            desktop_command(
                5,
                DesktopCommand::SetDropAcceptance(DropAcceptance {
                    files: false,
                    text: true,
                }),
            ),
        ])
        .unwrap();
    for id in [4, 5] {
        assert_eq!(
            endpoint.poll_event().unwrap(),
            Some(desktop_response(id, Ok(DesktopResponse::Applied)))
        );
    }
    assert!(driver.menu_activate(id, action).is_err());
    driver
        .drop_payload(
            id,
            position,
            DropPayload {
                files: payload.files.clone(),
                text: None,
            },
        )
        .unwrap();
    assert_eq!(endpoint.poll_event().unwrap(), None);
    driver.drop_payload(id, position, payload.clone()).unwrap();
    assert_eq!(
        endpoint.poll_event().unwrap(),
        Some(WindowEvent::Desktop(DesktopEvent::Dropped {
            position,
            payload: DropPayload {
                files: Vec::new(),
                text: payload.text
            },
        }))
    );
}

#[test]
fn title_bar_drag_regions_are_per_window_and_keep_unclipped_snapshots() {
    run_two(|mut first, mut second, driver| {
        let first_id = first.id();
        let second_id = second.id();
        assert!(first.capabilities().desktop.extended_title_bar);
        assert_eq!(driver.title_bar_drag_regions(first_id).unwrap(), None);
        assert_eq!(driver.title_bar_drag_regions(second_id).unwrap(), None);

        let regions = vec![
            Rect::new(-10.0, -5.0, 200.0, 100.0),
            Rect::new(20.0, 4.0, 20.0, 4.0),
        ];
        for (endpoint, request, setting) in [
            (&mut first, 1, Some(regions.clone())),
            (&mut second, 1, Some(Vec::new())),
        ] {
            endpoint
                .flush_platform(vec![desktop_command(
                    request,
                    DesktopCommand::SetTitleBarDragRegions(setting.clone()),
                )])
                .unwrap();
            assert_eq!(
                endpoint.poll_event().unwrap(),
                Some(desktop_response(request, Ok(DesktopResponse::Applied)))
            );
            assert_eq!(
                driver.title_bar_drag_regions(endpoint.id()).unwrap(),
                setting
            );
        }

        let snapshot = driver.title_bar_drag_regions(first_id).unwrap();
        first
            .flush_platform(vec![desktop_command(
                2,
                DesktopCommand::SetTitleBarDragRegions(None),
            )])
            .unwrap();
        assert_eq!(
            first.poll_event().unwrap(),
            Some(desktop_response(2, Ok(DesktopResponse::Applied)))
        );
        assert_eq!(driver.title_bar_drag_regions(first_id).unwrap(), None);
        assert_eq!(
            driver.title_bar_drag_regions(second_id).unwrap(),
            Some(Vec::new())
        );
        assert_eq!(snapshot, Some(regions));
        assert_eq!(second.poll_event().unwrap(), None);
    });
}

#[test]
fn title_bar_drag_regions_reject_invalid_geometry_without_replacing_the_setting() {
    run(|mut endpoint, driver| {
        let window = endpoint.id();
        let regions = Some(vec![Rect::new(10.0, 0.0, 90.0, 20.0)]);
        endpoint
            .flush_platform(vec![desktop_command(
                1,
                DesktopCommand::SetTitleBarDragRegions(regions.clone()),
            )])
            .unwrap();
        assert_eq!(
            endpoint.poll_event().unwrap(),
            Some(desktop_response(1, Ok(DesktopResponse::Applied)))
        );

        let invalid_rects = [
            Rect::new(f64::NAN, 0.0, 10.0, 20.0),
            Rect::new(0.0, 0.0, 10.0, f64::INFINITY),
            Rect::new(10.0, 0.0, 0.0, 20.0),
            Rect::new(0.0, 20.0, 10.0, 0.0),
            Rect::new(-f64::MAX, 0.0, f64::MAX, 20.0),
            Rect::new(0.0, -f64::MAX, 10.0, f64::MAX),
        ];
        for (request, invalid) in (2..).zip(invalid_rects) {
            endpoint
                .flush_platform(vec![desktop_command(
                    request,
                    DesktopCommand::SetTitleBarDragRegions(Some(vec![
                        Rect::new(5.0, 0.0, 15.0, 20.0),
                        invalid,
                    ])),
                )])
                .unwrap();
            assert!(matches!(
                endpoint.poll_event().unwrap(),
                Some(WindowEvent::Desktop(DesktopEvent::Response {
                    id: RequestId(id),
                    result: Err(DesktopError::Failed(_)),
                })) if id == request
            ));
            assert_eq!(driver.title_bar_drag_regions(window).unwrap(), regions);
        }
        assert_eq!(endpoint.poll_event().unwrap(), None);
    });
}

#[test]
fn desktop_drag_routes_filtered_files_to_target_and_completion_to_source() {
    run_two(|mut source, mut target, driver| {
        assert!(source.capabilities().desktop.drag_source);
        assert!(!DesktopCapabilities::default().drag_source);
        target
            .flush_platform(vec![desktop_command(
                1,
                DesktopCommand::SetDropAcceptance(DropAcceptance {
                    files: true,
                    text: false,
                }),
            )])
            .unwrap();
        assert_eq!(
            target.poll_event().unwrap(),
            Some(desktop_response(1, Ok(DesktopResponse::Applied)))
        );
        let files = vec![PathBuf::from("/one.md"), PathBuf::from("/two.md")];
        source
            .flush_platform(vec![desktop_command(
                1,
                DesktopCommand::BeginDrag(DropPayload {
                    files: files.clone(),
                    text: Some("notes".into()),
                }),
            )])
            .unwrap();
        assert_eq!(
            source.poll_event().unwrap(),
            Some(desktop_response(1, Ok(DesktopResponse::Applied)))
        );
        assert_eq!(target.poll_event().unwrap(), None);

        let position = Point::new(10.25, 20.5);
        driver
            .finish_drag(source.id(), RequestId(1), Some((target.id(), position)))
            .unwrap();
        assert_eq!(
            target.poll_event().unwrap(),
            Some(WindowEvent::Desktop(DesktopEvent::Dropped {
                position,
                payload: DropPayload { files, text: None },
            }))
        );
        assert_eq!(source.poll_event().unwrap(), Some(drag_ended(1, true)));
        assert_eq!(source.poll_event().unwrap(), None);
        assert_eq!(target.poll_event().unwrap(), None);
    });
}

fn drag_ended(id: u64, dropped: bool) -> WindowEvent {
    WindowEvent::Desktop(DesktopEvent::DragEnded {
        id: RequestId(id),
        dropped,
    })
}

#[test]
fn desktop_drag_cancel_retires_only_the_started_request() {
    run(|mut source, driver| {
        let payload = DropPayload {
            text: Some("notes".into()),
            ..DropPayload::default()
        };
        source
            .flush_platform(vec![
                desktop_command(1, DesktopCommand::BeginDrag(DropPayload::default())),
                desktop_command(2, DesktopCommand::BeginDrag(payload.clone())),
                desktop_command(3, DesktopCommand::BeginDrag(payload.clone())),
            ])
            .unwrap();
        assert!(matches!(
            source.poll_event().unwrap(),
            Some(WindowEvent::Desktop(DesktopEvent::Response {
                id: RequestId(1),
                result: Err(DesktopError::Failed(_)),
            }))
        ));
        assert_eq!(
            source.poll_event().unwrap(),
            Some(desktop_response(2, Ok(DesktopResponse::Applied)))
        );
        assert!(matches!(
            source.poll_event().unwrap(),
            Some(WindowEvent::Desktop(DesktopEvent::Response {
                id: RequestId(3),
                result: Err(DesktopError::Failed(_)),
            }))
        ));
        driver.finish_drag(source.id(), RequestId(2), None).unwrap();
        assert_eq!(source.poll_event().unwrap(), Some(drag_ended(2, false)));
        assert_eq!(source.poll_event().unwrap(), None);
        source
            .flush_platform(vec![desktop_command(4, DesktopCommand::BeginDrag(payload))])
            .unwrap();
        assert_eq!(
            source.poll_event().unwrap(),
            Some(desktop_response(4, Ok(DesktopResponse::Applied)))
        );
        assert!(matches!(
            driver.finish_drag(source.id(), RequestId(2), None),
            Err(DriverError::Invalid(_))
        ));
        driver.finish_drag(source.id(), RequestId(4), None).unwrap();
        assert_eq!(source.poll_event().unwrap(), Some(drag_ended(4, false)));
    });
}

#[test]
fn desktop_drag_invalid_completions_preserve_both_pending_drags() {
    run_two(|mut first, mut second, driver| {
        let first_id = first.id();
        let second_id = second.id();
        let unknown = WindowId::new(99);
        let position = Point::new(10.0, 20.0);
        for (source, id) in [(&mut first, 1), (&mut second, 2)] {
            source
                .flush_platform(vec![desktop_command(
                    id,
                    DesktopCommand::BeginDrag(DropPayload {
                        text: Some("notes".into()),
                        ..DropPayload::default()
                    }),
                )])
                .unwrap();
            assert_eq!(
                source.poll_event().unwrap(),
                Some(desktop_response(id, Ok(DesktopResponse::Applied)))
            );
        }
        for (source, request, target) in [
            (first_id, 2, None),
            (second_id, 1, None),
            (unknown, 1, None),
            (first_id, 1, Some((unknown, position))),
            (first_id, 1, Some((second_id, Point::new(f64::NAN, 0.0)))),
        ] {
            assert!(matches!(
                driver.finish_drag(source, RequestId(request), target),
                Err(DriverError::Invalid(_))
            ));
        }
        assert_eq!(first.poll_event().unwrap(), None);
        assert_eq!(second.poll_event().unwrap(), None);

        driver.finish_drag(first_id, RequestId(1), None).unwrap();
        assert_eq!(first.poll_event().unwrap(), Some(drag_ended(1, false)));
        assert!(matches!(
            driver.finish_drag(first_id, RequestId(1), None),
            Err(DriverError::Invalid(_))
        ));
        driver.finish_drag(second_id, RequestId(2), None).unwrap();
        assert_eq!(second.poll_event().unwrap(), Some(drag_ended(2, false)));
    });
}

#[test]
fn desktop_drag_same_window_delivers_drop_before_completion() {
    run(|mut endpoint, driver| {
        let source = endpoint.id();
        let position = Point::new(10.0, 20.0);
        let payload = DropPayload {
            text: Some("notes".into()),
            ..DropPayload::default()
        };
        for (acceptance_id, drag_id, text) in [(1, 2, false), (3, 4, true)] {
            endpoint
                .flush_platform(vec![
                    desktop_command(
                        acceptance_id,
                        DesktopCommand::SetDropAcceptance(DropAcceptance { files: false, text }),
                    ),
                    desktop_command(drag_id, DesktopCommand::BeginDrag(payload.clone())),
                ])
                .unwrap();
            driver
                .finish_drag(source, RequestId(drag_id), Some((source, position)))
                .unwrap();
            for id in [acceptance_id, drag_id] {
                assert_eq!(
                    endpoint.poll_event().unwrap(),
                    Some(desktop_response(id, Ok(DesktopResponse::Applied)))
                );
            }
            if text {
                assert_eq!(
                    endpoint.poll_event().unwrap(),
                    Some(WindowEvent::Desktop(DesktopEvent::Dropped {
                        position,
                        payload: payload.clone(),
                    }))
                );
            }
            assert_eq!(
                endpoint.poll_event().unwrap(),
                Some(drag_ended(drag_id, text))
            );
            assert_eq!(endpoint.poll_event().unwrap(), None);
        }
    });
}

#[test]
fn desktop_drag_destroyed_window_receives_no_events() {
    run_two(|mut source, mut target, driver| {
        let position = Point::new(10.0, 20.0);
        let payload = DropPayload {
            text: Some("notes".into()),
            ..DropPayload::default()
        };
        for endpoint in [&mut source, &mut target] {
            endpoint
                .flush_platform(vec![
                    desktop_command(
                        1,
                        DesktopCommand::SetDropAcceptance(DropAcceptance {
                            files: false,
                            text: true,
                        }),
                    ),
                    desktop_command(2, DesktopCommand::BeginDrag(payload.clone())),
                ])
                .unwrap();
        }
        target.request_close().unwrap();
        assert_eq!(target.poll_event().unwrap(), Some(WindowEvent::Destroyed));
        assert!(matches!(
            driver.finish_drag(target.id(), RequestId(2), Some((source.id(), position))),
            Err(DriverError::Platform(Error::WindowDestroyed))
        ));
        driver
            .finish_drag(source.id(), RequestId(2), Some((target.id(), position)))
            .unwrap();
        for id in [1, 2] {
            assert_eq!(
                source.poll_event().unwrap(),
                Some(desktop_response(id, Ok(DesktopResponse::Applied)))
            );
        }
        assert_eq!(source.poll_event().unwrap(), Some(drag_ended(2, false)));
        assert_eq!(source.poll_event().unwrap(), None);
        assert!(matches!(target.poll_event(), Err(Error::WindowDestroyed)));
    });
}

#[test]
fn native_scroll_phases_keep_fractional_distances_and_capture_order() {
    run(|mut endpoint, driver| {
        let id = endpoint.id();
        let position = Point::new(35.25, 42.5);
        driver.advance_to(ms(20)).unwrap();
        let stream = [
            (
                ScrollPhase::Begin(ScrollMomentum::Native),
                0.0,
                1.25,
                Some(ms(1)),
            ),
            (ScrollPhase::Update, -2.5, 3.25, Some(ms(7))),
            (ScrollPhase::End, 0.0, 0.0, Some(ms(8))),
            (ScrollPhase::MomentumBegin, 0.0, 3.0, Some(ms(10))),
            (ScrollPhase::MomentumUpdate, -0.25, 0.5, Some(ms(15))),
            (ScrollPhase::MomentumEnd, 0.0, 0.0, None),
        ];
        for (phase, x, y, time) in stream {
            driver
                .scroll(id, position, ScrollDelta { x, y }, phase, time)
                .unwrap();
        }
        assert!(matches!(
            driver.scroll(
                id,
                position,
                ScrollDelta {
                    x: f64::INFINITY,
                    y: 0.0
                },
                ScrollPhase::Update,
                None
            ),
            Err(DriverError::Invalid(_))
        ));
        for (phase, delta_x, delta_y, timestamp) in stream {
            assert_eq!(
                endpoint.wait_event().unwrap(),
                WindowEvent::Scroll {
                    position,
                    delta_x,
                    delta_y,
                    phase,
                    timestamp: timestamp.unwrap_or(ms(20)),
                }
            );
        }
        assert!(endpoint.poll_event().unwrap().is_none());
        assert_eq!(driver.counters(id).unwrap().frames, 0);
    });
}
