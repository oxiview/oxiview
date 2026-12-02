//! Public floating controls exercised through retained window input and layout.

#![cfg(feature = "overlay")]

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

    fn logical(&mut self, code: KeyCode, logical: LogicalKey) -> TestResult {
        for pressed in [true, false] {
            self.send(|timestamp| WindowEvent::Key {
                code,
                logical: logical.clone(),
                modifiers: KeyModifiers::default(),
                repeat: false,
                pressed,
                timestamp,
            })?;
        }
        Ok(())
    }

    fn key(&mut self, code: KeyCode) -> TestResult {
        self.logical(code, LogicalKey::Named(code))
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

mod action_menus {
    use super::*;
    use oxiview_core::{
        Action, FocusPolicy, KeyBinding, KeyChord, Keymap, NodeSemantics, OverlayPlacement,
        PointerEventKind, SemanticRole, node,
    };
    use oxiview_scene::{EncodedNode, Primitive};
    use oxiview_style::{AppearanceMode, Edges, LayoutPatch, Length, Position, StylePatch};
    use oxiview_widgets::{ContextMenu, DropdownMenu, IconName, MenuEntry};
    use std::cell::Cell;

    fn target(x: f64, y: f64, width: f64, height: f64) -> View {
        node()
            .semantics(NodeSemantics::new(SemanticRole::Button, "Actions"))
            .style_patch(StylePatch {
                layout: LayoutPatch {
                    position: Some(Position::Absolute),
                    inset: Some(Edges {
                        left: Length::Points(x),
                        top: Length::Points(y),
                        ..Edges::all(Length::Auto)
                    }),
                    width: Some(Length::Points(width)),
                    height: Some(Length::Points(height)),
                    ..Default::default()
                },
                ..Default::default()
            })
    }

    fn entries(selected: &Rc<Cell<&'static str>>) -> Vec<MenuEntry> {
        let copy = selected.clone();
        let unavailable = selected.clone();
        let remove = selected.clone();
        vec![
            MenuEntry::item("Copy", move || copy.set("Copy"))
                .icon(IconName::Copy)
                .shortcut("⌘C"),
            MenuEntry::separator(),
            MenuEntry::item("Paste", move || unavailable.set("Paste")).disabled(true),
            MenuEntry::item("Remove", move || remove.set("Remove")).destructive(true),
        ]
    }

    fn click(f: &mut Fixture, at: Point) -> TestResult {
        f.pointer(at, PointerButton::Primary, true)?;
        f.pointer(at, PointerButton::Primary, false)
    }

    #[test]
    fn dropdown_navigation_skips_dividers_and_disabled_commands() -> TestResult {
        let mut f = Fixture::new()?;
        let selected = Rc::new(Cell::new(""));
        let trigger =
            f.mount(DropdownMenu::new(target(16., 20., 100., 32.), entries(&selected)).view())?;
        let trigger = f.labeled(trigger, "Actions")?;
        f.tree.focus(trigger)?;
        f.key(KeyCode::Space)?;
        let panel = f.panel()?;
        assert_eq!(f.tree.semantics(panel)?.unwrap().role, SemanticRole::Menu);
        let copy = f.labeled(panel, "Copy")?;
        let keycap = f.labeled(copy, "⌘C")?;
        assert!(!f.tree.style(keycap)?.hit_test);
        let disabled = f.labeled(panel, "Paste")?;
        assert!(f.tree.interaction_state(disabled)?.disabled);
        let [x0, y0, x1, y1] = f.tree.bounds(disabled)?.edges();
        click(&mut f, Point::new(x0.midpoint(x1), y0.midpoint(y1)))?;
        assert_eq!(f.panel()?, panel);
        assert_eq!(selected.get(), "");

        f.key(KeyCode::Home)?;
        f.key(KeyCode::ArrowDown)?;
        f.key(KeyCode::Space)?;
        assert_eq!(selected.get(), "Remove");
        assert!(f.tree.active_overlays().is_empty());
        assert_eq!(f.tree.focused_node(), Some(trigger));

        f.key(KeyCode::Enter)?;
        f.key(KeyCode::End)?;
        f.key(KeyCode::ArrowUp)?;
        f.key(KeyCode::Enter)?;
        assert_eq!(selected.get(), "Copy");
        assert!(f.tree.active_overlays().is_empty());
        click(&mut f, Point::new(28., 28.))?;
        let remove = f.labeled(f.panel()?, "Remove")?;
        let [x0, y0, x1, y1] = f.tree.bounds(remove)?.edges();
        click(&mut f, Point::new(x0.midpoint(x1), y0.midpoint(y1)))?;
        assert_eq!(selected.get(), "Remove");
        assert!(f.tree.active_overlays().is_empty());
        Ok(())
    }

    #[test]
    fn dropdown_escape_and_outside_press_close_without_activation() -> TestResult {
        let mut f = Fixture::new()?;
        let selected = Rc::new(Cell::new(""));
        let at = Point::new(28., 28.);
        let trigger =
            f.mount(DropdownMenu::new(target(16., 20., 100., 32.), entries(&selected)).view())?;
        let trigger = f.labeled(trigger, "Actions")?;
        click(&mut f, at)?;
        f.panel()?;
        f.key(KeyCode::Escape)?;
        assert!(f.tree.active_overlays().is_empty());
        assert_eq!(f.tree.focused_node(), Some(trigger));
        click(&mut f, at)?;
        f.panel()?;
        f.pointer(Point::new(398., 298.), PointerButton::Primary, true)?;
        assert!(f.tree.active_overlays().is_empty());
        assert_eq!(selected.get(), "");
        Ok(())
    }

    #[test]
    fn dropdown_shared_initial_cycles_with_shift_and_preserves_trigger_shortcuts() -> TestResult {
        let mut f = Fixture::new()?;
        let called = Rc::new(Cell::new(false));
        let invoked = called.clone();
        let keymap = Keymap::new([KeyBinding::new(
            "edit.rename",
            [KeyChord::logical(
                LogicalKey::Named(KeyCode::F2),
                KeyModifiers::default(),
            )],
        )])?;
        let trigger = target(8., 8., 96., 32.).keymap(keymap).on_action(
            Action::new("edit.rename", "Rename"),
            move |_, _, _| {
                invoked.set(true);
            },
        );
        let entries = ["Open", "Éditer", "épingle"].map(|label| MenuEntry::item(label, || {}));
        let trigger = f.mount(DropdownMenu::new(trigger, entries.into()).view())?;
        let trigger = f.labeled(trigger, "Actions")?;
        f.tree.focus(trigger)?;
        f.key(KeyCode::F2)?;
        assert!(called.get());
        assert!(f.tree.active_overlays().is_empty());
        f.key(KeyCode::ArrowDown)?;
        let panel = f.panel()?;
        for (shift, expected) in [(false, "Éditer"), (true, "épingle"), (false, "Éditer")] {
            for pressed in [true, false] {
                f.send(|timestamp| WindowEvent::Key {
                    code: KeyCode::Unidentified,
                    logical: LogicalKey::Character("é".into()),
                    modifiers: KeyModifiers {
                        shift,
                        ..Default::default()
                    },
                    repeat: false,
                    pressed,
                    timestamp,
                })?;
            }
            assert_eq!(f.tree.focused_node(), Some(f.labeled(panel, expected)?));
        }
        Ok(())
    }

    #[test]
    fn menu_confirmation_and_escape_take_precedence_over_window_shortcuts() -> TestResult {
        let mut f = Fixture::new()?;
        let window_calls = Rc::new(Cell::new(0));
        let count = window_calls.clone();
        let window = f.tree.root();
        f.tree
            .register_action(window, Action::new("window.run", "Run"), move |_, _, _| {
                count.set(count.get() + 1);
            })?;
        let shortcuts = [KeyCode::Enter, KeyCode::Space, KeyCode::Escape].map(|key| {
            KeyBinding::new(
                "window.run",
                [KeyChord::logical(
                    LogicalKey::Named(key),
                    KeyModifiers::default(),
                )],
            )
        });
        f.tree.set_keymap(window, Keymap::new(shortcuts)?)?;
        let selected = Rc::new(Cell::new(""));
        let trigger =
            f.mount(DropdownMenu::new(target(8., 8., 96., 32.), entries(&selected)).view())?;
        let trigger = f.labeled(trigger, "Actions")?;
        f.tree.focus(trigger)?;
        f.key(KeyCode::Escape)?;
        assert_eq!(window_calls.get(), 1);
        for (open, choose) in [
            (KeyCode::Space, KeyCode::Enter),
            (KeyCode::Enter, KeyCode::Space),
        ] {
            f.key(open)?;
            f.panel()?;
            f.key(KeyCode::End)?;
            f.key(choose)?;
            assert_eq!(selected.replace(""), "Remove");
            assert!(f.tree.active_overlays().is_empty());
            assert_eq!(f.tree.focused_node(), Some(trigger));
            assert_eq!(window_calls.get(), 1);
        }

        let disabled = vec![
            MenuEntry::separator(),
            MenuEntry::item("Unavailable", || {}).disabled(true),
        ];
        f.mount(ContextMenu::new(target(200., 100., 80., 28.), disabled).view())?;
        let at = Point::new(212., 108.);
        f.pointer(at, PointerButton::Secondary, true)?;
        f.pointer(at, PointerButton::Secondary, false)?;
        let panel = f.panel()?;
        for key in [
            KeyCode::Home,
            KeyCode::ArrowDown,
            KeyCode::Enter,
            KeyCode::Space,
        ] {
            f.key(key)?;
            assert_eq!(f.panel()?, panel);
            assert_eq!(f.tree.focused_node(), Some(panel));
        }
        f.key(KeyCode::Escape)?;
        assert!(f.tree.active_overlays().is_empty());
        assert_eq!(f.tree.focused_node(), Some(trigger));
        assert_eq!(window_calls.get(), 1);
        Ok(())
    }

    #[test]
    fn context_menu_secondary_press_uses_window_point_and_preserves_target_handler() -> TestResult {
        let mut f = Fixture::new()?;
        let editor = f.mount(
            node()
                .focusable(FocusPolicy::Tab)
                .semantics(NodeSemantics::new(SemanticRole::TextBox, "Document")),
        )?;
        let pressed = Rc::new(Cell::new(0));
        let observed = pressed.clone();
        let selected = Rc::new(Cell::new(""));
        let region = target(350., 260., 46., 32.).on_pointer(move |event, _, _| {
            if event.kind == PointerEventKind::Down {
                observed.set(observed.get() + 1);
            }
        });
        f.mount(ContextMenu::new(region, entries(&selected)).view())?;
        let at = Point::new(390., 285.);
        click(&mut f, at)?;
        assert!(f.tree.active_overlays().is_empty());
        f.tree.focus(editor)?;
        f.pointer(at, PointerButton::Secondary, true)?;
        assert_eq!(pressed.get(), 2);
        let panel = f.panel()?;
        let options = f.tree.overlay(panel)?.ok_or("missing context overlay")?;
        let OverlayPlacement::AtPoint(placement) = options.placement else {
            return Err("expected point placement for secondary press".into());
        };
        assert_eq!(placement.point, at);
        let [x0, y0, x1, y1] = f.tree.bounds(panel)?.edges();
        assert!(0. <= x0 && x0 < x1 && x1 <= f.viewport.width());
        assert!(0. <= y0 && y0 < y1 && y1 <= f.viewport.height());
        let separator = f.tree.children(panel)?[1];
        assert_eq!(
            f.tree.semantics(separator)?.unwrap().role.as_str(),
            "separator"
        );
        assert!(!f.tree.style(separator)?.hit_test);
        for appearance in [AppearanceMode::Light, AppearanceMode::Dark] {
            f.tree.set_appearance_mode(appearance)?;
            let danger = f.tree.linear_palette().error;
            let painted = f.tree.paint(f.viewport, 8.)?;
            assert!(
                painted
                    .scene
                    .encode(painted.root)?
                    .nodes
                    .iter()
                    .any(|draw| matches!(
                        draw, EncodedNode::Draw { primitive: Primitive::Glyph(glyph), .. }
                            if glyph.color == danger
                    ))
            );
        }
        f.pointer(at, PointerButton::Secondary, false)?;
        f.key(KeyCode::Escape)?;
        assert!(f.tree.active_overlays().is_empty());
        assert_eq!(f.tree.focused_node(), Some(editor));
        f.pointer(at, PointerButton::Secondary, true)?;
        f.pointer(at, PointerButton::Secondary, false)?;
        f.panel()?;
        click(&mut f, Point::new(2., 2.))?;
        assert!(f.tree.active_overlays().is_empty());
        assert_eq!(selected.get(), "");

        f.pointer(at, PointerButton::Secondary, true)?;
        f.pointer(at, PointerButton::Secondary, false)?;
        f.key(KeyCode::ArrowDown)?;
        f.key(KeyCode::Enter)?;
        assert!(f.tree.active_overlays().is_empty());
        assert_eq!(selected.get(), "Remove");
        assert_eq!(f.tree.focused_node(), Some(editor));
        Ok(())
    }
}

mod select {
    use super::*;
    use oxiview_base::Color;
    use oxiview_core::{NodeSemantics, SemanticRole};
    use oxiview_reactive::{Signal, signal};
    use oxiview_style::{AppearanceMode, Edges, LayoutPatch, Length, Position, StylePatch, Theme};
    use oxiview_widgets::{IconName, Select, SelectOption};

    fn picker(value: Signal<i32>) -> Select<i32> {
        Select::new(
            value,
            vec![
                SelectOption::new(10, "Amber").icon(IconName::Folder),
                SelectOption::new(20, "Bronze").disabled(true),
                SelectOption::new(30, "Copper"),
                SelectOption::new(40, "Zinc"),
            ],
        )
        .label("Metal")
        .placeholder("Choose a metal")
    }

    fn semantics(tree: &UiTree, id: NodeId) -> TestResult<&NodeSemantics> {
        tree.semantics(id)?
            .ok_or_else(|| "missing control semantics".into())
    }

    fn click(f: &mut Fixture, node: NodeId) -> TestResult {
        let [left, top, right, bottom] = f.tree.bounds(node)?.edges();
        let point = Point::new(left.midpoint(right), top.midpoint(bottom));
        f.pointer(point, PointerButton::Primary, true)?;
        f.pointer(point, PointerButton::Primary, false)
    }

    #[test]
    fn select_keyboard_roaming_and_typeahead_commit_only_on_enter() -> TestResult {
        let mut f = Fixture::new()?;
        let value = signal(10)?;
        let trigger = f.mount(picker(value).view())?;
        assert_eq!(semantics(&f.tree, trigger)?.role, SemanticRole::ComboBox);
        assert_eq!(semantics(&f.tree, trigger)?.value, "Amber");
        f.key(KeyCode::Tab)?;
        assert_eq!(f.tree.focused_node(), Some(trigger));
        f.key(KeyCode::ArrowDown)?;
        let panel = f.panel()?;
        assert_eq!(semantics(&f.tree, panel)?.role, SemanticRole::ListBox);
        assert_eq!(semantics(&f.tree, trigger)?.expanded, Some(true));
        let amber = f.labeled(panel, "Amber")?;
        let copper = f.labeled(panel, "Copper")?;
        let zinc = f.labeled(panel, "Zinc")?;
        assert_eq!(f.tree.focused_node(), Some(amber));
        assert_eq!(semantics(&f.tree, amber)?.selected, Some(true));
        for (key, target) in [
            (KeyCode::ArrowDown, copper),
            (KeyCode::ArrowUp, amber),
            (KeyCode::End, zinc),
            (KeyCode::Home, amber),
        ] {
            f.key(key)?;
            assert_eq!(f.tree.focused_node(), Some(target));
            assert_eq!(value.get()?, 10);
        }
        f.logical(KeyCode::KeyZ, LogicalKey::Character("z".into()))?;
        assert_eq!(f.tree.focused_node(), Some(zinc));
        assert_eq!(semantics(&f.tree, zinc)?.selected, Some(false));
        assert_eq!(semantics(&f.tree, amber)?.selected, Some(true));
        f.key(KeyCode::Enter)?;
        assert_eq!(value.get()?, 40);
        assert_eq!(semantics(&f.tree, trigger)?.value, "Zinc");
        assert_eq!(semantics(&f.tree, trigger)?.expanded, Some(false));
        assert!(f.tree.active_overlays().is_empty());
        assert_eq!(f.tree.focused_node(), Some(trigger));
        Ok(())
    }

    #[test]
    fn select_at_bottom_flips_and_cancels_without_writing() -> TestResult {
        let mut f = Fixture::new()?;
        let value = signal(30)?;
        let trigger = f.mount(picker(value).view().style_patch(StylePatch {
            layout: LayoutPatch {
                position: Some(Position::Absolute),
                width: Some(Length::Points(150.)),
                inset: Some(Edges {
                    left: Length::Points(20.),
                    bottom: Length::Points(8.),
                    ..Edges::all(Length::Auto)
                }),
                ..Default::default()
            },
            ..Default::default()
        }))?;
        click(&mut f, trigger)?;
        let panel = f.panel()?;
        let [_, trigger_top, _, trigger_bottom] = f.tree.bounds(trigger)?.edges();
        let [_, panel_top, _, panel_bottom] = f.tree.bounds(panel)?.edges();
        assert_eq!(trigger_bottom - trigger_top, 32.);
        assert!(panel_top >= 0. && panel_bottom <= trigger_top);
        f.key(KeyCode::Home)?;
        f.key(KeyCode::Escape)?;
        assert_eq!(value.get()?, 30);
        assert_eq!(f.tree.focused_node(), Some(trigger));
        assert!(f.tree.active_overlays().is_empty());
        f.key(KeyCode::Space)?;
        f.panel()?;
        f.pointer(Point::new(390., 10.), PointerButton::Primary, true)?;
        assert!(f.tree.active_overlays().is_empty());
        assert_eq!(value.get()?, 30);
        Ok(())
    }

    #[test]
    fn select_external_value_updates_open_rows_and_unmatched_caption() -> TestResult {
        let mut f = Fixture::new()?;
        let value = signal(-1)?;
        let trigger = f.mount(picker(value).view())?;
        let caption = *f.tree.children(trigger)?.first().ok_or("missing caption")?;
        assert_eq!(f.tree.text_source(caption)?, "Choose a metal");
        assert!(semantics(&f.tree, trigger)?.value.is_empty());
        f.tree.focus(trigger)?;
        f.key(KeyCode::Enter)?;
        let panel = f.panel()?;
        let copper = f.labeled(panel, "Copper")?;
        value.set(30)?;
        f.move_to(Point::new(390., 290.))?;
        assert_eq!(f.tree.text_source(caption)?, "Copper");
        assert_eq!(semantics(&f.tree, copper)?.selected, Some(true));
        assert_eq!(semantics(&f.tree, trigger)?.expanded, Some(true));
        value.set(-1)?;
        f.move_to(Point::new(389., 290.))?;
        assert_eq!(f.tree.text_source(caption)?, "Choose a metal");
        assert_eq!(semantics(&f.tree, copper)?.selected, Some(false));
        let bronze = f.labeled(panel, "Bronze")?;
        click(&mut f, bronze)?;
        assert_eq!(f.panel()?, panel);
        assert_eq!(value.get()?, -1);
        click(&mut f, copper)?;
        assert_eq!(value.get()?, 30);
        assert_eq!(f.tree.focused_node(), Some(trigger));
        Ok(())
    }

    #[test]
    fn select_disabled_trigger_skips_keyboard_and_pointer_activation() -> TestResult {
        let mut f = Fixture::new()?;
        let value = signal(10)?;
        let trigger = f.mount(picker(value).disabled(true).view())?;
        assert!(f.tree.interaction_state(trigger)?.disabled);
        f.key(KeyCode::Tab)?;
        assert_ne!(f.tree.focused_node(), Some(trigger));
        click(&mut f, trigger)?;
        assert!(f.tree.active_overlays().is_empty());
        assert_eq!(value.get()?, 10);
        Ok(())
    }

    #[test]
    fn select_in_host_theme_keeps_overrides_and_adapts_panel_in_dark_mode() -> TestResult {
        let mut f = Fixture::new()?;
        f.tree.set_theme(Theme::from_toml(
            "version = 1\n[rules.overlay-select]\nbackground = '#123456'",
        )?)?;
        oxiview_widgets::theme::install_theme(&mut f.tree)?;
        let trigger = f.mount(picker(signal(30)?).view())?;
        let custom = Color::from_rgba8(0x12, 0x34, 0x56, 255);
        assert_eq!(f.tree.style(trigger)?.background, custom);
        f.tree.focus(trigger)?;
        f.key(KeyCode::Enter)?;
        let panel = f.panel()?;
        let light = f.tree.style(panel)?.background;
        f.tree.set_appearance_mode(AppearanceMode::Dark)?;
        let dark = f.tree.style(panel)?;
        assert_ne!(dark.background, light);
        for fill in [light, dark.background] {
            let alpha = fill.to_srgb()[3];
            assert!(alpha > 0.5 && alpha < 1.);
        }
        assert_eq!(dark.backdrop_blur, 12.);
        assert_eq!(dark.box_shadow.len(), 2);
        assert_eq!(dark.layout.border_width, Edges::all(1.));
        assert_eq!(f.tree.style(trigger)?.background, custom);
        Ok(())
    }
}

mod tooltip {
    use super::{Fixture, KeyCode, Point, PointerButton, TestResult, View};
    use oxiview_core::{
        AnchorPlacement, FocusPolicy, NodeSemantics, PointerEventKind, SemanticRole, node,
    };
    use oxiview_style::{LayoutPatch, Length::Points, StylePatch};
    use oxiview_widgets::Tooltip;
    use std::{cell::Cell, rc::Rc};

    fn target(label: &str) -> View {
        node()
            .semantics(NodeSemantics::new(SemanticRole::Button, label))
            .focusable(FocusPolicy::Tab)
            .style_patch(StylePatch {
                layout: LayoutPatch {
                    width: Some(Points(80.)),
                    height: Some(Points(32.)),
                    ..Default::default()
                },
                ..Default::default()
            })
    }

    #[test]
    fn tooltip_hover_and_press_preserve_target_input_and_pass_through_the_keycap() -> TestResult {
        let mut f = Fixture::new()?;
        let presses = Rc::new(Cell::new(0));
        let observed = Rc::clone(&presses);
        let trigger = target("Search").on_pointer(move |event, _, _| {
            if event.kind == PointerEventKind::Down {
                observed.set(observed.get() + 1);
            }
        });
        let root = f.mount(
            Tooltip::new(trigger, "Search project")
                .shortcut("⌘K")
                .placement(AnchorPlacement::BottomStart)
                .view(),
        )?;
        let target = f.labeled(root, "Search")?;
        let origin = f.tree.bounds(target)?.origin();
        let inside = Point::new(origin.x() + 10., origin.y() + 10.);
        assert!(f.tree.active_overlays().is_empty());

        f.move_to(inside)?;
        let panel = f.panel()?;
        f.tree.layout(f.viewport)?;
        assert_eq!(
            f.tree.resolved_anchor_placement(panel)?,
            Some(AnchorPlacement::BottomStart)
        );
        assert_eq!(
            f.tree.semantics(panel)?.map(|s| &s.role),
            Some(&SemanticRole::Tooltip)
        );
        assert!(!f.tree.style(panel)?.hit_test);
        let cap = f.tree.bounds(f.labeled(panel, "⌘K")?)?;
        let over_cap = Point::new(
            cap.origin().x() + cap.size().width() * 0.5,
            cap.origin().y() + cap.size().height() * 0.5,
        );
        let through_bubble = f.tree.hit_test(over_cap)?;
        f.move_to(over_cap)?;
        assert!(f.tree.active_overlays().is_empty());
        assert_eq!(f.tree.hit_test(over_cap)?, through_bubble);

        f.move_to(inside)?;
        assert_eq!(f.panel()?, panel);
        f.pointer(inside, PointerButton::Primary, true)?;
        assert!(f.tree.active_overlays().is_empty());
        assert_eq!(presses.get(), 1);
        f.pointer(inside, PointerButton::Primary, false)?;
        assert!(f.tree.active_overlays().is_empty());
        Ok(())
    }

    #[test]
    fn tooltip_descendant_menu_owns_the_open_surface_until_escape() -> TestResult {
        use oxiview_widgets::{ContextMenu, DropdownMenu, MenuEntry};

        for secondary in [false, true] {
            let mut f = Fixture::new()?;
            let entries = vec![MenuEntry::item("Open file", || {})];
            let trigger = target("File");
            let menu = if secondary {
                ContextMenu::new(trigger, entries).view()
            } else {
                DropdownMenu::new(trigger, entries).view()
            };
            f.mount(Tooltip::new(menu, "File actions").view())?;
            let inside = Point::new(10., 14.);
            if secondary {
                f.move_to(inside)?;
                assert_eq!(
                    f.tree.semantics(f.panel()?)?.map(|s| &s.role),
                    Some(&SemanticRole::Tooltip)
                );
                f.pointer(inside, PointerButton::Secondary, true)?;
                f.pointer(inside, PointerButton::Secondary, false)?;
            } else {
                f.key(KeyCode::Tab)?;
                assert_eq!(
                    f.tree.semantics(f.panel()?)?.map(|s| &s.role),
                    Some(&SemanticRole::Tooltip)
                );
                f.key(KeyCode::Enter)?;
            }
            assert_eq!(
                f.tree.semantics(f.panel()?)?.map(|s| &s.role),
                Some(&SemanticRole::Menu)
            );
            f.move_to(Point::new(380., 280.))?;
            f.move_to(inside)?;
            assert_eq!(
                f.tree.semantics(f.panel()?)?.map(|s| &s.role),
                Some(&SemanticRole::Menu)
            );
            f.key(KeyCode::Escape)?;
            assert!(f.tree.active_overlays().is_empty());
        }
        Ok(())
    }

    #[test]
    fn tooltip_target_or_ancestor_removal_retires_panel_and_queued_visibility() -> TestResult {
        for remove_wrapper in [false, true] {
            let mut f = Fixture::new()?;
            let wrapper = f.mount(Tooltip::new(target("Toolbar"), "Tools").view())?;
            f.move_to(Point::new(10., 14.))?;
            let panel = f.panel()?;
            let removed = if remove_wrapper {
                wrapper
            } else {
                f.labeled(wrapper, "Toolbar")?
            };
            f.tree.remove(removed)?;
            f.move_to(Point::new(380., 280.))?;
            assert!(f.tree.active_overlays().is_empty());
            assert!(!f.tree.contains(panel));
        }
        Ok(())
    }

    #[test]
    fn tooltip_intrinsic_target_at_an_offset_dismisses_before_consumed_presses() -> TestResult {
        use oxiview_core::{OverlayPlacement, linear_text_style, text};
        use oxiview_style::{
            Edges, Length, Position,
            linear::{LinearPalette, TypeRole},
        };

        for position in [Position::Relative, Position::Absolute] {
            let mut f = Fixture::new()?;
            let mut typography =
                linear_text_style(TypeRole::LabelSm, LinearPalette::light().text_primary);
            typography.family = Some("Noto Sans".to_owned());
            let trigger = text("Intrinsic anchor", typography)
                .semantics(NodeSemantics::new(SemanticRole::Label, "Reference"))
                .style_patch(StylePatch {
                    layout: LayoutPatch {
                        position: Some(position),
                        margin: Some(Edges::all(Points(12.))),
                        inset: Some(Edges {
                            left: Points(28.),
                            top: Points(40.),
                            ..Edges::all(Length::Auto)
                        }),
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .on_pointer(|event, _, commands| {
                    if event.kind == PointerEventKind::Down {
                        commands.stop_propagation();
                    }
                });
            let root = f.mount(Tooltip::new(trigger, "Read more").view())?;
            let target = f.labeled(root, "Reference")?;
            let bounds = f.tree.bounds(target)?;
            assert!(bounds.size().width() > 30.);
            let inside = Point::new(bounds.origin().x() + 4., bounds.origin().y() + 4.);
            for button in [PointerButton::Primary, PointerButton::Secondary] {
                f.move_to(Point::new(380., 280.))?;
                f.move_to(inside)?;
                let panel = f.panel()?;
                f.tree.layout(f.viewport)?;
                let Some(OverlayPlacement::Anchored(anchor)) =
                    f.tree.overlay(panel)?.map(|options| options.placement)
                else {
                    return Err("expected an anchored Tooltip".into());
                };
                assert_eq!(f.tree.bounds(anchor.anchor)?, bounds);
                f.pointer(inside, button, true)?;
                assert!(f.tree.active_overlays().is_empty());
                f.pointer(inside, button, false)?;
            }
        }
        Ok(())
    }

    #[test]
    fn tooltip_keyboard_focus_opens_for_descendant_and_escape_keeps_its_focus() -> TestResult {
        let mut f = Fixture::new()?;
        let wrapper = f.mount(Tooltip::new(node().child(target("Find")), "Find in file").view())?;
        let find = f.labeled(wrapper, "Find")?;
        let next = f.mount(target("Next"))?;
        f.key(KeyCode::Tab)?;
        assert_eq!(f.tree.focused_node(), Some(find));
        let panel = f.panel()?;
        assert_eq!(f.labeled(panel, "Find in file")?, panel);
        f.key(KeyCode::Escape)?;
        assert!(f.tree.active_overlays().is_empty());
        assert_eq!(f.tree.focused_node(), Some(find));
        f.key(KeyCode::Tab)?;
        assert_eq!(f.tree.focused_node(), Some(next));
        f.key(KeyCode::Tab)?;
        assert_eq!(f.panel()?, panel);
        f.key(KeyCode::Tab)?;
        assert!(f.tree.active_overlays().is_empty());
        Ok(())
    }
}

#[test]
fn long_select_keeps_the_focused_option_inside_the_viewport() -> TestResult {
    use oxiview_reactive::signal;
    use oxiview_widgets::{Select, SelectOption};

    let mut f = Fixture::new()?;
    let value = signal(0)?;
    let options = (0..40)
        .map(|i| SelectOption::new(i, format!("Item {i}")))
        .collect();
    let trigger = f.mount(Select::new(value, options).view())?;
    f.tree.focus(trigger)?;
    f.key(KeyCode::Enter)?;
    let panel = f.panel()?;
    for (key, label) in [(KeyCode::End, "Item 39"), (KeyCode::Home, "Item 0")] {
        f.key(key)?;
        let row = f.labeled(panel, label)?;
        assert_eq!(f.tree.focused_node(), Some(row));
        let [_, top, _, bottom] = f.tree.bounds(row)?.edges();
        let [_, visible_top, _, visible_bottom] = f.tree.bounds(panel)?.edges();
        assert!(
            top >= visible_top && bottom <= visible_bottom,
            "{top}..{bottom} outside {visible_top}..{visible_bottom}"
        );
        assert!(visible_top >= 8. && visible_bottom <= f.viewport.height() - 8.);
    }
    assert_eq!(value.get()?, 0);
    Ok(())
}

#[test]
fn tab_out_of_a_menu_closes_it_and_keeps_the_new_focus() -> TestResult {
    use oxiview_core::{FocusPolicy, node};
    use oxiview_reactive::signal;
    use oxiview_widgets::{Select, SelectOption};

    let mut f = Fixture::new()?;
    let value = signal(2)?;
    let trigger = f.mount(
        Select::new(
            value,
            vec![SelectOption::new(1, "One"), SelectOption::new(2, "Two")],
        )
        .view(),
    )?;
    let next = f.mount(node().focusable(FocusPolicy::Tab))?;
    f.tree.focus(trigger)?;
    f.key(KeyCode::ArrowDown)?;
    f.key(KeyCode::Home)?;
    f.key(KeyCode::Tab)?;
    assert_eq!(f.tree.focused_node(), Some(next));
    assert!(f.tree.active_overlays().is_empty());
    assert_eq!(value.get()?, 2);
    Ok(())
}

#[test]
fn dropdown_preserves_intrinsic_trigger_geometry_while_open() -> TestResult {
    use oxiview_core::{TextStyle, text};
    use oxiview_widgets::{DropdownMenu, MenuEntry};

    let mut f = Fixture::new()?;
    let host = f.mount(
        DropdownMenu::new(
            text(
                "Actions",
                TextStyle {
                    family: Some("Noto Sans".into()),
                    ..Default::default()
                },
            ),
            vec![MenuEntry::item("Open", || {})],
        )
        .view(),
    )?;
    let trigger = *f.tree.children(host)?.first().ok_or("missing trigger")?;
    f.tree.focus(host)?;
    let before = f.tree.bounds(trigger)?;
    assert!(before.size().width() > 0.);
    f.key(KeyCode::Enter)?;
    f.panel()?;
    assert_eq!(f.tree.bounds(trigger)?, before);
    f.tree.remove(trigger)?;
    f.move_to(Point::new(390., 290.))?;
    assert!(f.tree.active_overlays().is_empty());
    Ok(())
}
