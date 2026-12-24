//! Decision gates and worker lifetime during the interactive installation flow.
use super::*;
use crate::ui::{Action, CANCELLED};
use std::sync::Mutex;

fn scoped(test: impl FnOnce() -> Check) -> Check {
    let scope = Scope::new()?;
    scope.run(|| Ok(test()))?
}

#[test]
fn license_blocks_install_and_retains_choice_on_return() -> Check {
    scoped(|| {
        let mut p = Product::example(false);
        p.license = Some("Test terms\n".repeat(100));
        let mut tree = UiTree::new()?;
        let (waker, _rx) = channel();
        let mut host = Host::<Task>::mount(&mut tree, p, Page::Welcome, None)?;
        raster(&mut tree)?;
        for (button, action) in [
            (host.ui.primary.node(), Action::Next),
            (host.ui.terms.node(), Action::License),
        ] {
            click(&mut tree, &mut host, &waker, button)?;
            match action {
                Action::Next => require(
                    matches!(host.page, Page::Welcome),
                    "Started without accepting terms",
                )?,
                _ => require(matches!(host.page, Page::License), "Terms not shown")?,
            }
        }
        raster(&mut tree)?;
        let back = host.ui.secondary.node();
        click(&mut tree, &mut host, &waker, back)?;
        raster(&mut tree)?;
        let license = host.ui.license.node();
        click(&mut tree, &mut host, &waker, license)?;
        raster(&mut tree)?;
        let next = host.ui.primary.node();
        click(&mut tree, &mut host, &waker, next)?;
        require(
            matches!(host.page, Page::PreviewProgress { .. }),
            "License acceptance lost",
        )
    })
}

#[test]
fn worker_wakes_and_honors_cancellation_until_commit() -> Check {
    scoped(|| {
        for cancellable in [true, false] {
            let (send, recv) = mpsc::channel();
            let recv = Mutex::new(recv);
            let worker = move |_: Choices, progress: Progress| {
                progress.update("staging", Some(0.4), cancellable);
                recv.lock()
                    .map_err(|e| e.to_string())?
                    .recv_timeout(Duration::from_secs(6))
                    .map_err(|e| e.to_string())?;
                if progress.cancelled() {
                    Err(CANCELLED.into())
                } else {
                    Ok(PathBuf::from("Launcher.exe"))
                }
            };
            let (waker, rx) = channel();
            let mut tree = UiTree::new()?;
            let mut host = Host::mount(
                &mut tree,
                Product::example(false),
                Page::Welcome,
                Some(worker),
            )?;
            host.begin(&mut tree, &waker, Duration::ZERO)?;
            rx.recv_timeout(Duration::from_secs(5))?;
            host.receive(&mut tree)?;
            require(
                !host.should_close(&mut tree),
                "Window closed during installation",
            )?;
            raster(&mut tree)?;
            host.act(&mut tree, &waker, Action::Dismiss, Duration::ZERO)?;
            send.send(())?;
            rx.recv_timeout(Duration::from_secs(5))?;
            host.receive(&mut tree)?;
            require(
                matches!(
                    (&host.page, cancellable),
                    (Page::Cancelled, true) | (Page::Installed(_), false)
                ),
                "Unexpected cancellation result",
            )?;
            require(host.should_close(&mut tree), "Window remained trapped")?;
            raster(&mut tree)?;
        }
        Ok(())
    })
}

#[test]
fn worker_failure_can_retry_and_rollback_preview_is_indeterminate() -> Check {
    scoped(|| {
        let mut tree = UiTree::new()?;
        let (waker, rx) = channel();
        let mut host = Host::mount(
            &mut tree,
            Product::example(true),
            Page::Welcome,
            Some(|_: Choices, _: Progress| Err("disk full".into())),
        )?;
        host.begin(&mut tree, &waker, Duration::ZERO)?;
        rx.recv_timeout(Duration::from_secs(5))?;
        host.receive(&mut tree)?;
        require(matches!(host.page, Page::Failed(_)), "Missing failure page")?;
        raster(&mut tree)?;
        let retry = host.ui.primary.node();
        click(&mut tree, &mut host, &waker, retry)?;
        require(matches!(host.page, Page::Welcome), "Retry did not recover")?;
        host.switch(&mut tree, Page::PreviewRollback)?;
        raster(&mut tree)?;
        Ok(())
    })
}

fn press(tree: &mut UiTree, code: oxiview::desktop::KeyCode, control: bool) -> Check {
    use oxiview::desktop::{KeyModifiers, LogicalKey};
    for pressed in [true, false] {
        tree.dispatch(
            &WindowEvent::Key {
                code,
                logical: LogicalKey::Named(code),
                modifiers: KeyModifiers {
                    control,
                    ..Default::default()
                },
                pressed,
                repeat: false,
                timestamp: Duration::ZERO,
            },
            SIZE,
            |_, _, _| {},
        )?;
    }
    Ok(())
}

#[test]
fn shortcut_rows_accept_space_and_restore_the_options_invoker() -> Check {
    use oxiview::desktop::KeyCode;
    scoped(|| {
        let (waker, _rx) = channel();
        let mut tree = UiTree::new()?;
        let mut host = Host::<Task>::mount(&mut tree, Product::example(true), Page::Options, None)?;
        raster(&mut tree)?;
        let menu = host.ui.menu_choice.node().ok_or("Missing start menu row")?;
        let desktop = host.ui.desktop_choice.node().ok_or("Missing desktop row")?;
        for id in [menu, desktop] {
            let [x, y, r, b] = tree.bounds(id)?.edges();
            assert_eq!((r - x, b - y), (508., 44.));
            assert!(tree.interaction_state(id)?.checked == (id == menu));
            tree.focus(id)?;
            press(&mut tree, KeyCode::Space, false)?;
            raster(&mut tree)?;
            assert_eq!(tree.interaction_state(id)?.checked, id == desktop);
        }
        host.act(&mut tree, &waker, Action::Dismiss, Duration::ZERO)?;
        raster(&mut tree)?;
        assert_eq!(tree.focused_node(), host.ui.options.node());
        assert_eq!(
            host.ui.choices()?,
            Choices {
                start_menu: false,
                desktop_shortcut: true
            }
        );
        Ok(())
    })
}

#[test]
fn installation_path_wraps_without_changing_clipboard_text() -> Check {
    use oxiview::desktop::{ClipboardRequest, KeyCode, PlatformCommand};
    scoped(|| {
        let mut tree = UiTree::new()?;
        for user in ["Alex", "中文 用户", "A\u{200B}B"] {
            let mut p = Product::example(false);
            p.destination = p.destination.replace("Alex", user);
            let original = p.destination.clone();
            let mut host = Host::<Task>::mount(&mut tree, p, Page::Welcome, None)?;
            raster(&mut tree)?;
            let id = host
                .ui
                .path_label
                .get()
                .ok_or("Missing installation path")?;
            tree.focus(id)?;
            press(&mut tree, KeyCode::KeyA, true)?;
            press(&mut tree, KeyCode::KeyC, true)?;
            let mut commands = Vec::new();
            host.flush_platform(&mut tree, SIZE, &mut commands)?;
            tree.drain_text_clipboard_commands(&mut commands);
            let [PlatformCommand::Clipboard(ClipboardRequest::Write { text, .. })] =
                commands.as_slice()
            else {
                return Err("Expected a single path clipboard write".into());
            };
            assert_eq!(text, &original);
        }
        Ok(())
    })
}

#[test]
fn appearance_and_scale_changes_keep_the_footer_accessible() -> Check {
    use oxiview::desktop::SystemPreferences;
    scoped(|| {
        let mut p = Product::example(false);
        p.machine = true;
        p.name = "A very long application title ".repeat(6);
        p.publisher = "中文发布者".repeat(12);
        p.destination = format!(r"C:\Program Files\Oxiview Apps\{}\stable", "app".repeat(32));
        p.license = Some("Example terms".into());
        let mut tree = UiTree::new()?;
        tree.set_appearance_mode(AppearanceMode::Light)?;
        let host = Host::<Task>::mount(&mut tree, p, Page::Welcome, None)?;
        let light = raster(&mut tree)?;
        tree.set_appearance_mode(AppearanceMode::Dark)?;
        assert_ne!(light, raster(&mut tree)?);
        tree.set_system_preferences(SystemPreferences {
            reduced_motion: Some(true),
            increased_contrast: Some(true),
            text_scale: Some(1.5),
            ..Default::default()
        })?;
        raster(&mut tree)?;
        for button in [&host.ui.options, &host.ui.secondary, &host.ui.primary] {
            let [x, y, r, b] = tree
                .bounds(button.node().ok_or("Footer button missing")?)?
                .edges();
            assert!(x >= 0. && r <= SIZE.width() && b <= SIZE.height() && b - y >= 32.);
        }
        Ok(())
    })
}

#[test]
fn preview_cancel_disarms_the_simulated_finish_deadline() -> Check {
    scoped(|| {
        let (waker, _rx) = channel();
        let mut tree = UiTree::new()?;
        let mut host = Host::<Task>::mount(&mut tree, Product::example(true), Page::Welcome, None)?;
        host.begin(&mut tree, &waker, Duration::from_secs(7))?;
        let finish = host.next_deadline().ok_or("Missing simulated finish")?;
        host.advance_preview(&mut tree, finish - Duration::from_millis(1))?;
        assert!(matches!(host.page, Page::PreviewProgress { .. }));
        host.act(&mut tree, &waker, Action::Dismiss, finish)?;
        host.advance_preview(&mut tree, finish)?;
        assert!(matches!(host.page, Page::PreviewRollback));
        assert!(host.next_deadline().is_none());
        Ok(())
    })
}
