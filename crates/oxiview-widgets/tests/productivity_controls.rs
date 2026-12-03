//! Desktop productivity controls exercised with retained window input and virtual time.

#![cfg(feature = "productivity")]

use oxiview_base::{Point, Size};
use oxiview_core::{NodeId, TextSystem, UiTree, View};
use oxiview_platform::{KeyCode, KeyModifiers, LogicalKey, PointerButton, WindowEvent};
use std::{cell::RefCell, error::Error, rc::Rc, time::Duration};

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

struct Fixture {
    tree: UiTree,
    viewport: Size,
    now: Duration,
}

impl Fixture {
    fn new() -> TestResult<Self> {
        let viewport = Size::new(400., 300.);
        let mut fonts = TextSystem::without_system_fonts();
        fonts.register_font(
            include_bytes!("../../oxiview-text/tests/fonts/NotoSans.ttf").to_vec(),
        )?;
        let mut tree = UiTree::with_text_system(Rc::new(RefCell::new(fonts)))?;
        tree.layout(viewport)?;
        Ok(Self {
            tree,
            viewport,
            now: Duration::ZERO,
        })
    }

    fn mount(&mut self, view: View) -> TestResult<NodeId> {
        Ok(self.tree.mount(self.tree.root(), view)?)
    }

    fn send(&mut self, event: impl FnOnce(Duration) -> WindowEvent) -> TestResult {
        self.now += Duration::from_millis(10);
        let dispatch = self
            .tree
            .dispatch(&event(self.now), self.viewport, |_, _, _| {})?;
        for report in dispatch.reports {
            for outcome in report.outcomes {
                outcome.result?;
            }
        }
        Ok(())
    }

    fn flush(&mut self) -> TestResult {
        for report in self
            .tree
            .flush_updates(self.viewport, |_, _, _| {})?
            .reports
        {
            for outcome in report.outcomes {
                outcome.result?;
            }
        }
        Ok(())
    }

    fn chord(&mut self, code: KeyCode, logical: LogicalKey, modifiers: KeyModifiers) -> TestResult {
        for pressed in [true, false] {
            self.send(|timestamp| WindowEvent::Key {
                code,
                logical: logical.clone(),
                modifiers,
                repeat: false,
                pressed,
                timestamp,
            })?;
        }
        Ok(())
    }

    fn key(&mut self, code: KeyCode) -> TestResult {
        self.chord(code, LogicalKey::Named(code), KeyModifiers::default())
    }

    fn pointer(&mut self, point: Point, button: PointerButton, pressed: bool) -> TestResult {
        self.send(|timestamp| WindowEvent::PointerButton {
            position: point,
            button,
            pressed,
            timestamp,
        })
    }

    fn move_to(&mut self, point: Point) -> TestResult {
        self.send(|timestamp| WindowEvent::PointerMoved {
            position: point,
            timestamp,
        })
    }

    fn labeled(&self, root: NodeId, label: &str) -> TestResult<NodeId> {
        let mut nodes = vec![root];
        while let Some(id) = nodes.pop() {
            if self
                .tree
                .semantics(id)?
                .is_some_and(|sem| sem.label == label)
            {
                return Ok(id);
            }
            nodes.extend(self.tree.children(id)?);
        }
        Err(format!("missing node labeled {label:?}").into())
    }

    fn panel(&self) -> TestResult<NodeId> {
        match self.tree.active_overlays().as_slice() {
            [id] => Ok(*id),
            overlays => Err(format!("expected one overlay, found {overlays:?}").into()),
        }
    }
}

mod shortcuts {
    use super::*;
    use oxiview_core::{FocusPolicy, KeyBinding, KeyChord, Keymap, node};
    use oxiview_reactive::signal;
    use oxiview_widgets::CommandPalette;

    fn primary() -> KeyModifiers {
        KeyModifiers {
            meta: cfg!(target_os = "macos"),
            control: !cfg!(target_os = "macos"),
            ..Default::default()
        }
    }

    #[test]
    fn palette_window_shortcut_opens_from_a_sibling_and_restores_user_bindings() -> TestResult {
        let mut f = Fixture::new()?;
        let root = f.tree.root();
        let mut original = Keymap::new([KeyBinding::new(
            "app.save",
            [KeyChord::logical(
                LogicalKey::Character("s".into()),
                primary(),
            )],
        )])?;
        original.set_overrides([KeyBinding::new(
            "app.save",
            [KeyChord::logical(
                LogicalKey::Character("y".into()),
                primary(),
            )],
        )])?;
        f.tree.set_keymap(root, original.clone())?;
        let caller = f.mount(node().focusable(FocusPolicy::Tab))?;
        f.tree.focus(caller)?;
        let open = signal(false)?;
        let owner = f.mount(CommandPalette::new(open, vec![]).view())?;
        f.chord(KeyCode::KeyK, LogicalKey::Character("k".into()), primary())?;
        assert!(open.get()?);
        f.panel()?;
        f.key(KeyCode::Escape)?;
        assert_eq!(f.tree.focused_node(), Some(caller));
        f.tree.remove(owner)?;
        f.flush()?;
        assert_eq!(f.tree.keymap(root)?, Some(&original));
        f.chord(KeyCode::KeyK, LogicalKey::Character("k".into()), primary())?;
        assert!(!open.get()?);
        Ok(())
    }
}

mod toast {
    use super::*;
    use oxiview_core::{FocusPolicy, OverlayLayer, ReducedMotionPolicy, SemanticRole, node};
    use oxiview_style::{AppearanceMode, Edges, LayoutPatch, Length, Position, StylePatch};
    use oxiview_widgets::{ToastHost, ToastQueue, ToastSpec, ToastTone};
    use std::cell::Cell;

    #[test]
    fn toast_queue_waiting_cards_promote_after_action_click_and_dismissal() -> TestResult {
        let mut fx = Fixture::new()?;
        let invoker = fx.mount(node().focusable(FocusPolicy::Tab).style_patch(StylePatch {
            layout: LayoutPatch {
                position: Some(Position::Absolute),
                inset: Some(Edges::all(Length::Points(0.))),
                ..Default::default()
            },
            ..Default::default()
        }))?;
        fx.tree.focus(invoker)?;
        let queue = ToastQueue::new()?;
        let host = fx.mount(ToastHost::new(queue).max_visible(2).view())?;
        assert!(fx.tree.active_overlays().is_empty());
        let count = Rc::new(Cell::new(0));
        let counter = Rc::clone(&count);
        let saved = queue.push(ToastSpec::new("Saved").tone(ToastTone::Success).action(
            "Undo",
            move || {
                counter.set(counter.get() + 1);
            },
        ))?;
        let failed = queue.push(ToastSpec::new("Upload failed").tone(ToastTone::Error))?;
        let waiting = queue.push(ToastSpec::new("Still syncing").tone(ToastTone::Warning))?;
        fx.flush()?;
        assert_eq!(fx.tree.focused_node(), Some(invoker));
        assert_eq!(fx.tree.active_overlays(), [host]);
        assert_eq!(fx.tree.overlay(host)?.unwrap().layer, OverlayLayer::Toast);
        let [_, _, right, bottom] = fx.tree.bounds(host)?.edges();
        assert_eq!((right, bottom), (384., 284.));
        assert_eq!(fx.tree.children(host)?.len(), 2);
        assert!(fx.labeled(host, "Still syncing").is_err());
        let failed_card = fx.labeled(host, "Upload failed")?;
        let first = fx.labeled(host, "Saved")?;
        let [left, _, right, upper_bottom] = fx.tree.bounds(first)?.edges();
        let lower_top = fx.tree.bounds(failed_card)?.origin().y();
        let gap = Point::new(left.midpoint(right), upper_bottom.midpoint(lower_top));
        assert!(lower_top > upper_bottom);
        assert_eq!(fx.tree.hit_test(gap)?, Some(invoker));
        assert_eq!(
            fx.tree.semantics(failed_card)?.unwrap().role,
            SemanticRole::Alert
        );
        let undo = fx.labeled(host, "Undo")?;
        fx.tree.focus(undo)?;
        fx.key(KeyCode::Enter)?;
        assert_eq!(count.get(), 1);
        assert!(!queue.dismiss(saved)?);
        assert_eq!(fx.labeled(host, "Upload failed")?, failed_card);
        fx.labeled(host, "Still syncing")?;
        let close = fx.labeled(failed_card, "Close")?;
        let [x0, y0, x1, y1] = fx.tree.bounds(close)?.edges();
        for pressed in [true, false] {
            fx.pointer(
                Point::new(x0.midpoint(x1), y0.midpoint(y1)),
                PointerButton::Primary,
                pressed,
            )?;
        }
        assert!(!queue.dismiss(failed)?);
        assert!(queue.dismiss(waiting)?);
        fx.flush()?;
        assert!(fx.tree.active_overlays().is_empty());
        assert!(fx.tree.children(host)?.is_empty());
        Ok(())
    }

    #[test]
    fn toast_entrance_respects_motion_policy_and_preserves_themed_click_targets() -> TestResult {
        for policy in [ReducedMotionPolicy::System, ReducedMotionPolicy::Always] {
            let mut fx = Fixture::new()?;
            fx.tree.set_reduced_motion_policy(policy)?;
            fx.tree.set_appearance_mode(AppearanceMode::Light)?;
            let queue = ToastQueue::new()?;
            queue.push(ToastSpec::new("Connected"))?;
            let host = fx.mount(ToastHost::new(queue).view())?;
            let card = fx.labeled(host, "Connected")?;
            let close = fx.labeled(card, "Close")?;
            let [x0, y0, x1, y1] = fx.tree.bounds(close)?.edges();
            let point = Point::new(x0.midpoint(x1), y0.midpoint(y1));
            assert_eq!(fx.tree.hit_test(point)?, Some(close));
            assert_eq!(
                fx.tree.frame_demand().style_animation,
                policy == ReducedMotionPolicy::System
            );
            fx.tree.advance_style_transitions(Duration::ZERO)?;
            fx.tree
                .advance_style_transitions(Duration::from_millis(150))?;
            assert!(!fx.tree.frame_demand().style_animation);
            let light = fx.tree.style(card)?.background;
            fx.tree.set_appearance_mode(AppearanceMode::Dark)?;
            assert_ne!(fx.tree.style(card)?.background, light);
            fx.now = Duration::from_millis(150);
            for pressed in [true, false] {
                fx.pointer(point, PointerButton::Primary, pressed)?;
            }
            assert!(fx.tree.active_overlays().is_empty());
        }
        Ok(())
    }
}
mod modal {
    use super::{Fixture, TestResult};
    use oxiview_base::Point;
    use oxiview_core::{
        FocusPolicy, NodeId, NodeSemantics, OverlayLayer, SemanticRole, View, node,
    };
    use oxiview_platform::{
        KeyCode, KeyModifiers, LogicalKey, PointerButton, TextCommitKind, TextInputEdit,
        TextInputEvent, TextInputSession,
    };
    use oxiview_reactive::signal;
    use oxiview_widgets::{CommandItem, CommandPalette, Dialog, IconName};
    use std::{cell::Cell, rc::Rc, time::Duration};

    fn tab_stop(label: &str) -> View {
        node()
            .focusable(FocusPolicy::Tab)
            .semantics(NodeSemantics::new(SemanticRole::Button, label))
    }

    fn press(f: &mut Fixture, point: Point) -> TestResult {
        f.pointer(point, PointerButton::Primary, true)?;
        f.pointer(point, PointerButton::Primary, false)
    }

    #[test]
    fn dialog_signal_and_dismissal_trap_and_restore_focus() -> TestResult {
        let mut f = Fixture::new()?;
        let invoker = f.mount(tab_stop("Invoker"))?;
        f.tree.focus(invoker)?;
        let open = signal(false)?;
        let dialog = f.mount(
            Dialog::new(open, "Preferences", tab_stop("First"))
                .description("Workspace settings")
                .footer(tab_stop("Last"))
                .view(),
        )?;
        assert!(f.tree.active_overlays().is_empty());
        assert_eq!(f.tree.focused_node(), Some(invoker));
        open.set(true)?;
        f.flush()?;
        assert_eq!(f.panel()?, dialog);
        assert_eq!(f.tree.overlay(dialog)?.unwrap().layer, OverlayLayer::Modal);
        assert_eq!(
            f.tree.semantics(dialog)?.unwrap().role,
            SemanticRole::Dialog
        );
        let dialog_bounds = f.tree.bounds(dialog)?;
        assert_eq!(dialog_bounds.origin(), Point::new(0., 0.));
        assert_eq!(dialog_bounds.size(), f.viewport);
        assert!(f.tree.style(dialog)?.backdrop_blur > 0.);
        let card = f.tree.children(dialog)?[0];
        let [left, top, right, bottom] = f.tree.bounds(card)?.edges();
        assert!((left + right - f.viewport.width()).abs() <= 1.);
        assert!((top + bottom - f.viewport.height()).abs() <= 1.);
        let first = f.labeled(dialog, "First")?;
        let last = f.labeled(dialog, "Last")?;
        assert_eq!(f.tree.focused_node(), Some(first));
        f.key(KeyCode::Tab)?;
        assert_eq!(f.tree.focused_node(), Some(last));
        f.key(KeyCode::Tab)?;
        assert_eq!(f.tree.focused_node(), Some(first));
        f.chord(
            KeyCode::Tab,
            LogicalKey::Named(KeyCode::Tab),
            KeyModifiers {
                shift: true,
                ..Default::default()
            },
        )?;
        assert_eq!(f.tree.focused_node(), Some(last));
        f.key(KeyCode::Escape)?;
        assert!(!open.get()?);
        assert_eq!(f.tree.focused_node(), Some(invoker));
        open.set(true)?;
        f.flush()?;
        press(&mut f, Point::new(left + 12., top.midpoint(bottom)))?;
        assert!(open.get()?);
        press(&mut f, Point::new(2., 2.))?;
        assert!(!open.get()?);
        assert!(f.tree.active_overlays().is_empty());
        assert_eq!(f.tree.focused_node(), Some(invoker));
        Ok(())
    }

    #[test]
    fn dialog_locked_escape_and_backdrop_preserve_open_state() -> TestResult {
        let mut f = Fixture::new()?;
        let open = signal(true)?;
        f.mount(
            Dialog::new(open, "Confirm", node())
                .dismissible(false)
                .view(),
        )?;
        f.key(KeyCode::Escape)?;
        press(&mut f, Point::new(1., 1.))?;
        assert!(open.get()?);
        f.panel()?;
        Ok(())
    }

    fn edit(
        f: &mut Fixture,
        input: impl FnOnce(std::ops::Range<usize>) -> TextInputEdit,
    ) -> TestResult {
        let state = f
            .tree
            .focused_text_input_snapshot(f.viewport)?
            .ok_or("search editor lacks a session")?;
        f.tree.apply_text_input_event(
            TextInputEvent {
                session: TextInputSession(state.session.0),
                revision: state.revision,
                sequence: state.acknowledged + 1,
                edit: input(state.selection),
                timestamp: Duration::from_millis(40),
            },
            f.viewport,
        )?;
        f.flush()
    }

    fn type_query(f: &mut Fixture, text: &str) -> TestResult {
        edit(f, |range| TextInputEdit::Commit {
            range,
            text: text.into(),
            kind: TextCommitKind::Typing,
        })
    }

    fn items(f: &Fixture, panel: NodeId) -> TestResult<Vec<(String, bool)>> {
        let list = f.labeled(panel, "Commands")?;
        let mut items = Vec::new();
        for row in f.tree.children(list)? {
            let sem = f.tree.semantics(*row)?.ok_or("option lacks semantics")?;
            items.push((sem.label.clone(), sem.selected == Some(true)));
        }
        Ok(items)
    }

    #[test]
    fn palette_committed_queries_rank_filter_and_execute_the_highlighted_command() -> TestResult {
        let mut f = Fixture::new()?;
        let invoker = f.mount(tab_stop("Launcher"))?;
        f.tree.focus(invoker)?;
        let open = signal(true)?;
        let chosen = Rc::new(Cell::new(0));
        let workspace = chosen.clone();
        let entries = vec![
            CommandItem::new("reopen", "Reopen File", || {}),
            CommandItem::new("workspace", "Open Workspace", move || workspace.set(1))
                .group("Workspace")
                .icon(IconName::Search)
                .shortcut("⌘O"),
            CommandItem::new("help", "Help", || {}),
        ];
        f.mount(CommandPalette::new(open, entries).view())?;
        let panel = f.panel()?;
        let card_wrapper = f.tree.children(panel)?[0];
        let card = f.tree.children(card_wrapper)?[0];
        assert_eq!(
            f.tree.style(card)?.background,
            f.tree.linear_palette().elevated
        );
        assert_eq!(f.tree.style(card)?.border_radii.values(), [8.; 4]);
        f.labeled(panel, "Esc")?;
        let search = f.labeled(panel, "Search commands")?;
        assert_eq!(f.tree.focused_node(), Some(search));
        assert_eq!(
            f.tree.semantics(search)?.unwrap().role,
            SemanticRole::SearchBox
        );
        type_query(&mut f, "OPN")?;
        assert_eq!(
            items(&f, panel)?,
            vec![
                ("Open Workspace".into(), true),
                ("Reopen File".into(), false)
            ]
        );
        let workspace = f.labeled(panel, "Open Workspace")?;
        assert_eq!(f.tree.style(workspace)?.layout.border_width.left, 2.);
        assert_eq!(
            f.tree.style(workspace)?.background,
            f.tree.linear_palette().accent_container
        );
        f.labeled(workspace, "⌘O")?;
        f.labeled(workspace, "Workspace")?;
        f.key(KeyCode::ArrowDown)?;
        assert_eq!(items(&f, panel)?[1], ("Reopen File".into(), true));
        assert_eq!(f.tree.focused_node(), Some(search));
        f.key(KeyCode::ArrowUp)?;
        f.key(KeyCode::Enter)?;
        assert_eq!(chosen.get(), 1);
        assert!(!open.get()?);
        assert!(f.tree.active_overlays().is_empty());
        assert_eq!(f.tree.focused_node(), Some(invoker));
        open.set(true)?;
        f.flush()?;
        let panel = f.panel()?;
        assert_eq!(items(&f, panel)?.len(), 3);
        type_query(&mut f, "xyz")?;
        assert!(items(&f, panel)?.is_empty());
        f.key(KeyCode::Enter)?;
        assert!(open.get()?);
        f.key(KeyCode::Escape)?;
        assert!(open.get()?);
        assert_eq!(items(&f, panel)?.len(), 3);
        f.key(KeyCode::Escape)?;
        assert!(!open.get()?);
        Ok(())
    }

    #[test]
    fn palette_composition_commits_before_search_and_pointer_activation() -> TestResult {
        let mut f = Fixture::new()?;
        let open = signal(true)?;
        let invoked = Rc::new(Cell::new(false));
        let called = Rc::clone(&invoked);
        f.mount(
            CommandPalette::new(
                open,
                vec![
                    CommandItem::new("new", "New Document", || {}),
                    CommandItem::new("open", "文档", move || called.set(true)),
                ],
            )
            .view(),
        )?;
        let panel = f.panel()?;
        edit(&mut f, |range| TextInputEdit::SetMarked {
            range,
            text: "wen".into(),
            selection: 3..3,
        })?;
        f.key(KeyCode::Enter)?;
        assert!(open.get()?);
        assert_eq!(items(&f, panel)?.len(), 2);
        edit(&mut f, |_| TextInputEdit::Commit {
            range: 0..3,
            text: "文".into(),
            kind: TextCommitKind::Composition,
        })?;
        assert_eq!(items(&f, panel)?, vec![("文档".into(), true)]);
        let row = f.labeled(panel, "文档")?;
        let [left, top, right, bottom] = f.tree.bounds(row)?.edges();
        press(
            &mut f,
            Point::new(left.midpoint(right), top.midpoint(bottom)),
        )?;
        assert!(invoked.get());
        assert!(!open.get()?);
        Ok(())
    }
}

mod numeric_controls {
    use super::{Fixture, TestResult};
    use oxiview_base::{Color, Point, Rect};
    use oxiview_core::{NumericSemantics, ReducedMotionPolicy, SemanticRole};
    use oxiview_platform::{KeyCode, PointerButton};
    use oxiview_reactive::signal;
    use oxiview_scene::{Brush, EncodedNode, Primitive};
    use oxiview_style::linear::LinearPalette;
    use oxiview_widgets::{Progress, Slider, ToastTone};
    use std::time::Duration;

    fn painted_fill(f: &mut Fixture, ink: Color) -> TestResult<Rect> {
        let frame = f.tree.paint(f.viewport, 1.)?;
        frame
            .scene
            .encode(frame.root)?
            .nodes
            .into_iter()
            .find_map(|draw| match draw {
                EncodedNode::Draw {
                    primitive: Primitive::Fill(rect, _, Brush::Solid(color)),
                    transform,
                    ..
                } if color == ink => {
                    let [x0, y0, x1, y1] = rect.edges();
                    let a = transform.transform_point(Point::new(x0, y0));
                    let b = transform.transform_point(Point::new(x1, y1));
                    Some(Rect::new(a.x(), a.y(), b.x(), b.y()))
                }
                _ => None,
            })
            .ok_or_else(|| "missing indicator in painted scene".into())
    }

    #[test]
    fn slider_captured_drag_quantizes_and_clamps_outside_the_track() -> TestResult {
        let mut f = Fixture::new()?;
        let value = signal(0.)?;
        let id = f.mount(Slider::new(value, 0.0..=10.0).step(2.).label("Zoom").view())?;
        f.tree.layout(f.viewport)?;
        let bounds = f.tree.bounds(id)?;
        let x = bounds.origin().x();
        let y = bounds.origin().y() + 16.;
        f.pointer(
            Point::new(x + bounds.size().width() * 0.55, y),
            PointerButton::Primary,
            true,
        )?;
        assert_eq!(f.tree.capture_holder(), Some(id));
        assert_eq!(value.get()?, 6.);
        f.move_to(Point::new(x - 40., y + 64.))?;
        assert_eq!(value.get()?, 0.);
        let far = Point::new(x + bounds.size().width() + 90., y + 64.);
        f.move_to(far)?;
        assert_eq!(value.get()?, 10.);
        f.pointer(far, PointerButton::Primary, false)?;
        assert_eq!(f.tree.capture_holder(), None);
        assert_eq!(f.tree.focused_node(), Some(id));
        let sem = f.tree.semantics(id)?.ok_or("missing slider semantics")?;
        assert_eq!(sem.label, "Zoom");
        assert_eq!(sem.role, SemanticRole::Slider);
        assert_eq!(sem.numeric, Some(NumericSemantics::new(10.).range(0., 10.)));
        assert!(sem.actions.iter().any(|id| id == "slider.increase"));
        f.tree.set_disabled(id, true)?;
        f.pointer(Point::new(x + 20., y), PointerButton::Primary, true)?;
        assert_eq!(f.tree.capture_holder(), None);
        assert_eq!(value.get()?, 10.);
        Ok(())
    }

    #[test]
    fn slider_all_navigation_keys_respect_steps_and_partial_last_interval() -> TestResult {
        use KeyCode::*;
        let mut f = Fixture::new()?;
        let value = signal(99.)?;
        let id = f.mount(Slider::new(value, 0.0..=41.0).step(2.).view())?;
        f.tree.focus(id)?;
        for (key, expected) in [
            (Home, 0.),
            (ArrowRight, 2.),
            (ArrowUp, 4.),
            (PageUp, 24.),
            (PageDown, 4.),
            (ArrowLeft, 2.),
            (ArrowDown, 0.),
            (PageDown, 0.),
            (End, 41.),
            (ArrowUp, 41.),
            (ArrowLeft, 40.),
            (ArrowRight, 41.),
        ] {
            f.key(key)?;
            assert_eq!(value.get()?, expected, "{key:?}");
        }
        Ok(())
    }

    #[test]
    fn slider_continuous_click_and_hover_preserve_track_geometry() -> TestResult {
        let mut f = Fixture::new()?;
        let value = signal(0.)?;
        let id = f.mount(Slider::new(value, -1.0..=1.0).view())?;
        f.tree.layout(f.viewport)?;
        let bounds = f.tree.bounds(id)?;
        let ink = LinearPalette::light().on_accent;
        let knob = painted_fill(&mut f, ink)?;
        assert_eq!(knob.size().width(), 16.);
        let y = bounds.origin().y() + 16.;
        let w = bounds.size().width() - 16.;
        let target = Point::new(bounds.origin().x() + 8. + w * 0.321, y);
        f.move_to(target)?;
        f.tree
            .advance_style_transitions(Duration::from_millis(100))?;
        assert!((painted_fill(&mut f, ink)?.size().width() - 16. * 1.08).abs() < 0.01);
        f.pointer(target, PointerButton::Primary, true)?;
        f.pointer(target, PointerButton::Primary, false)?;
        assert!((value.get()? - (-1. + 2. * 0.321)).abs() < 0.00001);
        f.tree
            .set_system_preferences(oxiview_platform::SystemPreferences {
                reduced_motion: Some(true),
                ..Default::default()
            })?;
        f.flush()?;
        assert_eq!(painted_fill(&mut f, ink)?.size().width(), 16.);
        Ok(())
    }

    #[test]
    fn progress_determinate_clamps_and_animates_visible_fraction() -> TestResult {
        let mut f = Fixture::new()?;
        let fraction = signal(0.25)?;
        let id = f.mount(
            Progress::determinate(fraction)
                .tone(ToastTone::Success)
                .height(8.)
                .view(),
        )?;
        f.tree.layout(f.viewport)?;
        let ink = LinearPalette::light().diff_add_accent;
        let bounds = f.tree.bounds(id)?;
        assert_eq!(bounds.size().height(), 8.);
        let width = bounds.size().width();
        let start = bounds.origin().x();
        let edge = |rect: Rect| rect.edges()[2] - start;
        assert!((edge(painted_fill(&mut f, ink)?) - width * 0.25).abs() < 0.01);
        fraction.set(2.)?;
        f.flush()?;
        f.tree.advance_style_transitions(Duration::ZERO)?;
        f.tree
            .advance_style_transitions(Duration::from_millis(90))?;
        let halfway = edge(painted_fill(&mut f, ink)?);
        assert!(halfway > width * 0.25 && halfway < width);
        f.tree
            .advance_style_transitions(Duration::from_millis(180))?;
        assert!((edge(painted_fill(&mut f, ink)?) - width).abs() < 0.01);
        for (raw, projected) in [(f64::NAN, 0.), (f64::INFINITY, 1.), (-1., 0.)] {
            fraction.set(raw)?;
            f.flush()?;
            let sem = f.tree.semantics(id)?.ok_or("missing progress semantics")?;
            assert_eq!(sem.role, SemanticRole::ProgressBar);
            assert_eq!(
                sem.numeric,
                Some(NumericSemantics::new(projected).range(0., 1.))
            );
        }
        Ok(())
    }

    #[test]
    fn progress_indeterminate_sweeps_horizontally_and_reduced_motion_centers_it() -> TestResult {
        let mut f = Fixture::new()?;
        let id = f.mount(Progress::indeterminate().view())?;
        f.tree.layout(f.viewport)?;
        let ink = LinearPalette::light().accent;
        let sem = f.tree.semantics(id)?.ok_or("missing progress semantics")?;
        assert!(sem.busy && sem.numeric.is_none());
        f.tree.advance_style_transitions(Duration::ZERO)?;
        let center = painted_fill(&mut f, ink)?;
        let rail = f.tree.bounds(id)?;
        assert_eq!(rail.size().height(), 6.);
        let mid = |r: Rect| r.origin().x() + r.size().width() / 2.;
        assert!((mid(center) - mid(rail)).abs() < 0.01);
        let mut extremes = Vec::new();
        for millis in [550, 1650] {
            f.tree
                .advance_style_transitions(Duration::from_millis(millis))?;
            let bar = painted_fill(&mut f, ink)?;
            assert!((bar.origin().y() - center.origin().y()).abs() < 0.01);
            assert!((bar.size().width() - center.size().width()).abs() < 0.01);
            extremes.push(mid(bar));
        }
        assert!((extremes[0] - extremes[1]).abs() > rail.size().width() / 2.);
        assert!(f.tree.frame_demand().style_animation);
        f.tree
            .set_reduced_motion_policy(ReducedMotionPolicy::Always)?;
        assert_eq!(painted_fill(&mut f, ink)?, center);
        assert!(!f.tree.frame_demand().style_animation);
        Ok(())
    }

    #[test]
    fn slider_and_progress_stay_within_padded_offset_container() -> TestResult {
        use oxiview_style::{Edges, FlexDirection, LayoutPatch, Length, Position, StylePatch};
        let mut f = Fixture::new()?;
        let val = signal(50.0)?;
        let frac = signal(0.5)?;
        let card = f.mount(
            oxiview_core::node()
                .style_patch(StylePatch {
                    layout: LayoutPatch {
                        position: Some(Position::Absolute),
                        inset: Some(Edges {
                            left: Length::Points(48.0),
                            top: Length::Points(64.0),
                            ..Edges::all(Length::Auto)
                        }),
                        width: Some(Length::Points(220.0)),
                        flex_direction: Some(FlexDirection::Column),
                        padding: Some(Edges::all(Length::Points(20.0))),
                        row_gap: Some(Length::Points(12.0)),
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .child(Slider::new(val, 0.0..=100.0).label("Quota").view())
                .child(Progress::determinate(frac).view()),
        )?;
        f.tree.layout(f.viewport)?;
        let [c_l, c_t, c_r, c_b] = f.tree.bounds(card)?.edges();
        let slider = f.labeled(card, "Quota")?;
        let track = f.tree.children(slider)?[0];
        let [t_l, t_t, t_r, t_b] = f.tree.bounds(track)?.edges();
        assert!(
            t_l >= c_l + 20.0 && t_r <= c_r - 20.0,
            "{t_l}..{t_r} vs {c_l}..{c_r}"
        );
        assert!(
            t_t >= c_t + 20.0 && t_b <= c_b - 20.0,
            "{t_t}..{t_b} vs {c_t}..{c_b}"
        );
        let progress = f.labeled(card, "Progress")?;
        let bar = f.tree.children(progress)?[0];
        let [b_l, b_t, b_r, b_b] = f.tree.bounds(bar)?.edges();
        assert_eq!([b_l, b_t, b_r, b_b], f.tree.bounds(progress)?.edges());
        Ok(())
    }
}
