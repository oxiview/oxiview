use crate::{
    Action, AnchorPlacement, AnchoredPlacement, DismissReason, EditMode, Editable, FocusPolicy,
    KeyBinding, KeyChord, Keymap, NodeId, OverlayLayer, OverlayOptions, OverlayPlacement,
    PointPlacement, TextStyle, TextSystem, UiError, UiTree, ViewportAlign, ViewportPlacement,
    component, editable_text, node,
};
use oxiview_base::{Color, Point, Rect, Size};
use oxiview_platform::{
    KeyCode, KeyModifiers, LogicalKey, PointerButton, PointerCursor, TextInputEdit, TextInputEvent,
    TextInputSession, WindowEvent,
};
use oxiview_scene::{Brush, EncodedNode, Primitive, ResolvedClip};
use oxiview_style::{FlexDirection, Length, Overflow, Position, Style};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

const VP: Size = Size::new(800.0, 600.0);

#[derive(Clone, Default)]
struct IdSlot(Rc<Cell<Option<NodeId>>>);

impl IdSlot {
    fn new() -> Self {
        Self::default()
    }

    fn capture(&self) -> impl FnOnce(NodeId) + 'static {
        let cell = Rc::clone(&self.0);
        move |id| cell.set(Some(id))
    }

    fn get(&self) -> NodeId {
        self.0.get().expect("mounted NodeId slot was not populated")
    }
}

fn fixed_box(w: f64, h: f64) -> Style {
    let mut style = Style::default();
    style.layout.width = Length::Points(w);
    style.layout.height = Length::Points(h);
    style
}

fn abs_box(x: f64, y: f64, w: f64, h: f64) -> Style {
    let mut style = fixed_box(w, h);
    style.layout.position = Position::Absolute;
    style.layout.inset.left = Length::Points(x);
    style.layout.inset.top = Length::Points(y);
    style
}

fn press_key(tree: &mut UiTree, code: KeyCode, modifiers: KeyModifiers, vp: Size) -> bool {
    let mut handled = false;
    for pressed in [true, false] {
        let res = tree
            .dispatch(
                &WindowEvent::Key {
                    code,
                    logical: LogicalKey::Named(code),
                    modifiers,
                    pressed,
                    repeat: false,
                    timestamp: Duration::from_millis(10),
                },
                vp,
                |_, _, _| {},
            )
            .unwrap();
        if pressed {
            handled = res.key_handled;
        }
    }
    handled
}

fn press_char_shortcut(tree: &mut UiTree, ch: &str, modifiers: KeyModifiers, vp: Size) -> bool {
    let mut handled = false;
    for pressed in [true, false] {
        let res = tree
            .dispatch(
                &WindowEvent::Key {
                    code: KeyCode::Unidentified,
                    logical: LogicalKey::Character(ch.into()),
                    modifiers,
                    pressed,
                    repeat: false,
                    timestamp: Duration::from_millis(10),
                },
                vp,
                |_, _, _| {},
            )
            .unwrap();
        if pressed {
            handled = res.key_handled;
        }
    }
    handled
}

fn click_at(tree: &mut UiTree, position: Point, vp: Size) {
    for pressed in [true, false] {
        tree.dispatch(
            &WindowEvent::PointerButton {
                button: PointerButton::Primary,
                pressed,
                position,
                timestamp: Duration::from_millis(15),
            },
            vp,
            |_, _, _| {},
        )
        .unwrap();
    }
}

fn move_to(tree: &mut UiTree, position: Point, vp: Size) {
    tree.dispatch(
        &WindowEvent::PointerMoved {
            position,
            timestamp: Duration::from_millis(12),
        },
        vp,
        |_, _, _| {},
    )
    .unwrap();
}

fn wheel_at(tree: &mut UiTree, position: Point, dy: f64, vp: Size) {
    tree.dispatch(
        &WindowEvent::Wheel {
            position,
            delta_x: 0.0,
            delta_y: dy,
            timestamp: Duration::from_millis(20),
        },
        vp,
        |_, _, _| {},
    )
    .unwrap();
}

type EncodedFill = (Rect, Color, Vec<ResolvedClip>, Vec<f64>);

fn collect_fills(tree: &mut UiTree, vp: Size) -> Vec<EncodedFill> {
    let painted = tree.paint(vp, 1.0).unwrap();
    let encoded = painted.scene.encode(painted.root).unwrap();
    let mut opacities = Vec::new();
    let mut fills = Vec::new();
    for item in encoded.nodes {
        match item {
            EncodedNode::BeginOpacity(op) => opacities.push(op),
            EncodedNode::EndOpacity => {
                opacities.pop();
            }
            EncodedNode::Draw {
                primitive: Primitive::Fill(rect, _, Brush::Solid(color)),
                clips,
                ..
            } => {
                fills.push((rect, color, clips, opacities.clone()));
            }
            _ => {}
        }
    }
    assert!(opacities.is_empty());
    fills
}

// 1. Escape Clipping & Scroll Bleed Isolation
#[test]
fn overlay_escapes_parent_clip_opacity_button_hover_and_scroll_bleed() {
    let mut tree = UiTree::new().unwrap();
    let parent_activated = Rc::new(Cell::new(0_usize));
    let activated_clone = Rc::clone(&parent_activated);

    let mut parent_style = abs_box(20.0, 20.0, 80.0, 40.0);
    parent_style.overflow = Overflow::Clip;
    parent_style.opacity = 0.5;
    parent_style.background = Color::from_rgba8(40, 50, 60, 255);

    let popup_color = Color::from_rgba8(220, 40, 80, 255);
    let mut popup_style = fixed_box(180.0, 120.0);
    popup_style.background = popup_color;

    let popup_slot = IdSlot::new();
    let inner_scroll_slot = IdSlot::new();
    let inner_leaf_slot = IdSlot::new();

    let parent_btn = tree
        .mount(
            tree.root(),
            node()
                .style(parent_style)
                .focusable(FocusPolicy::Tab)
                .on_action(Action::new("btn.press", "Press"), move |_, _, _| {
                    activated_clone.set(activated_clone.get() + 1);
                })
                .activate_with("btn.press")
                .child(
                    node()
                        .style(popup_style)
                        .on_mount(popup_slot.capture())
                        .child(
                            node()
                                .style(fixed_box(160.0, 60.0))
                                .on_mount(inner_scroll_slot.capture())
                                .child(
                                    node()
                                        .style(abs_box(0.0, 90.0, 140.0, 24.0))
                                        .on_mount(inner_leaf_slot.capture()),
                                ),
                        ),
                ),
        )
        .unwrap();

    let popup = popup_slot.get();
    let inner_scroll = inner_scroll_slot.get();
    let inner_leaf = inner_leaf_slot.get();

    // Configure parent AND overlay child as scroll viewports to verify zero scroll chaining.
    tree.set_scroll_content_extent(parent_btn, Size::new(80.0, 400.0))
        .unwrap();
    tree.set_scroll_content_extent(inner_scroll, Size::new(160.0, 200.0))
        .unwrap();
    tree.set_overlay(
        popup,
        Some(
            OverlayOptions::popover(parent_btn, AnchorPlacement::BottomStart)
                .dismiss_on_outside_press(false),
        ),
    )
    .unwrap();

    let fills = collect_fills(&mut tree, VP);
    let (_, _, popup_clips, popup_opacities) = fills
        .iter()
        .find(|(_, c, _, _)| *c == popup_color)
        .expect("overlay background must paint");
    assert!(
        popup_clips.is_empty(),
        "overlay must escape parent Overflow::Clip"
    );
    assert!(
        popup_opacities.is_empty(),
        "overlay must paint at root opacity instead of inheriting parent 0.5 opacity"
    );

    let popup_bounds = tree.bounds(popup).unwrap();
    assert_eq!(popup_bounds, Rect::new(20.0, 64.0, 200.0, 184.0));

    // Point (150, 90) is far outside parent_btn (20..100, 20..60) yet inside popup!
    let outside_parent_pt = Point::new(150.0, 90.0);
    let hit = tree.hit_test(outside_parent_pt).unwrap();
    assert_eq!(hit, Some(inner_scroll));
    assert_eq!(
        tree.cursor_for_hit(inner_scroll).unwrap(),
        PointerCursor::Default,
        "hovering plain node inside popover under Button must not show Hand cursor"
    );

    // Moving and clicking inside the overlay must NOT hover or activate parent_btn.
    move_to(&mut tree, outside_parent_pt, VP);
    assert!(!tree.interaction_state(parent_btn).unwrap().hovered);
    assert!(tree.interaction_state(popup).unwrap().hovered);
    click_at(&mut tree, outside_parent_pt, VP);
    assert_eq!(parent_activated.get(), 0);

    // Wheel scrolling inside the overlay scrolls inner_scroll to max (140) and NEVER bleeds to parent_btn.
    wheel_at(&mut tree, outside_parent_pt, 500.0, VP);
    assert_eq!(
        tree.scroll_offset(inner_scroll).unwrap(),
        Point::new(0.0, 140.0)
    );
    assert_eq!(
        tree.scroll_offset(parent_btn).unwrap(),
        Point::new(0.0, 0.0)
    );

    // reveal_node inside the overlay scrolls only inner_scroll, never parent_btn.
    tree.set_scroll_offset(inner_scroll, Point::new(0.0, 0.0))
        .unwrap();
    assert!(tree.reveal_node(inner_leaf).unwrap());
    assert!(tree.scroll_offset(inner_scroll).unwrap().y() > 0.0);
    assert_eq!(
        tree.scroll_offset(parent_btn).unwrap(),
        Point::new(0.0, 0.0)
    );
}

// 2. Same-Pass 12-Way Anchor Flip, Shift, match_anchor_width & Live Scroll Reposition
#[test]
fn same_pass_anchor_flip_shift_match_width_scroll_sync_and_tiny_viewport() {
    let mut tree = UiTree::new().unwrap();
    let scroller = tree
        .append(tree.root(), abs_box(0.0, 0.0, 800.0, 600.0))
        .unwrap();
    tree.set_scroll_content_extent(scroller, Size::new(800.0, 1400.0))
        .unwrap();

    // Trigger near bottom-right corner at scroll y=0: (710, 520, 790, 552), width=80
    let trigger = tree
        .append(scroller, abs_box(710.0, 520.0, 80.0, 32.0))
        .unwrap();

    // Shrink-to-fit popover (child is 180x140) -> overflows bottom and right!
    let mut col_style = Style::default();
    col_style.layout.flex_direction = FlexDirection::Column;
    let popover = tree.append(scroller, col_style.clone()).unwrap();
    tree.append(popover, fixed_box(180.0, 140.0)).unwrap();
    tree.set_overlay(
        popover,
        Some(OverlayOptions::popover(
            trigger,
            AnchorPlacement::BottomStart,
        )),
    )
    .unwrap();

    // Select dropdown with Auto width + match_anchor_width = true
    let select_list = tree.append(scroller, col_style).unwrap();
    tree.append(select_list, fixed_box(40.0, 90.0)).unwrap();
    tree.set_overlay(
        select_list,
        Some(OverlayOptions::new(
            OverlayLayer::Overlay,
            OverlayPlacement::Anchored(
                AnchoredPlacement::new(trigger, AnchorPlacement::BottomStart)
                    .match_anchor_width(true),
            ),
        )),
    )
    .unwrap();

    tree.layout(VP).unwrap();

    // Popover flipped BottomStart -> TopStart and clamped right edge to 800 - 8 = 792.
    assert_eq!(
        tree.resolved_anchor_placement(popover).unwrap(),
        Some(AnchorPlacement::TopStart)
    );
    let pop_rect = tree.bounds(popover).unwrap();
    assert_eq!(
        pop_rect,
        Rect::new(800.0 - 8.0 - 180.0, 520.0 - 4.0 - 140.0, 792.0, 516.0)
    );

    // Select dropdown matched trigger's exact 80pt width in the same layout pass!
    assert_eq!(
        tree.bounds(select_list).unwrap().size(),
        Size::new(80.0, 90.0)
    );

    // Scroll scroller down by 420pt -> trigger moves to y = 100..132 (plenty of space below, tight above!).
    // Without calling tree.layout(VP), bounds & resolved_anchor_placement update synchronously!
    tree.set_scroll_offset(scroller, Point::new(0.0, 420.0))
        .unwrap();
    assert_eq!(
        tree.resolved_anchor_placement(popover).unwrap(),
        Some(AnchorPlacement::BottomStart)
    );
    assert_eq!(
        tree.bounds(popover).unwrap(),
        Rect::new(612.0, 132.0 + 4.0, 792.0, 276.0)
    );

    // Test horizontal flip (RightStart -> LeftStart) near right edge.
    tree.set_overlay(
        popover,
        Some(OverlayOptions::popover(
            trigger,
            AnchorPlacement::RightStart,
        )),
    )
    .unwrap();
    tree.layout(VP).unwrap();
    assert_eq!(
        tree.resolved_anchor_placement(popover).unwrap(),
        Some(AnchorPlacement::LeftStart)
    );
    assert_eq!(
        tree.bounds(popover).unwrap().origin(),
        Point::new(710.0 - 4.0 - 180.0, 100.0)
    );

    // Tiny 0x0 viewport must never panic in clamp logic!
    tree.layout(Size::new(0.0, 0.0)).unwrap();
    assert_eq!(tree.bounds(popover).unwrap().origin(), Point::new(8.0, 8.0));
}

// 3. AtPoint Context Menu Placement & OutsidePress Dismissal
#[test]
fn context_menu_at_point_flips_clamps_and_dismisses_on_outside_press() {
    let mut tree = UiTree::new().unwrap();
    let reasons: Rc<RefCell<Vec<DismissReason>>> = Rc::new(RefCell::new(Vec::new()));
    let reasons_clone = Rc::clone(&reasons);

    let menu = tree
        .mount(
            tree.root(),
            node()
                .style(fixed_box(150.0, 120.0))
                .overlay(OverlayOptions::context_menu(Point::new(720.0, 530.0)))
                .on_dismiss(move |reason, _, _cmds| {
                    reasons_clone.borrow_mut().push(reason);
                }),
        )
        .unwrap();

    tree.layout(VP).unwrap();
    // (720 + 150 > 792) and (530 + 120 > 592) -> flips both axes to TopEnd!
    assert_eq!(
        tree.resolved_anchor_placement(menu).unwrap(),
        Some(AnchorPlacement::TopEnd)
    );
    assert_eq!(
        tree.bounds(menu).unwrap(),
        Rect::new(570.0, 410.0, 720.0, 530.0)
    );

    // Oversized menu clamps cleanly to [padding, padding].
    let huge = tree
        .mount(
            tree.root(),
            node().style(fixed_box(900.0, 700.0)).overlay(
                OverlayOptions::new(
                    OverlayLayer::Overlay,
                    OverlayPlacement::AtPoint(
                        PointPlacement::new(Point::new(50.0, 50.0)).padding(12.0),
                    ),
                )
                .dismiss_on_outside_press(false),
            ),
        )
        .unwrap();
    tree.layout(VP).unwrap();
    assert_eq!(tree.bounds(huge).unwrap().origin(), Point::new(12.0, 12.0));
    tree.remove(huge).unwrap();

    // Clicking inside menu (600, 450) does NOT dismiss.
    click_at(&mut tree, Point::new(600.0, 450.0), VP);
    assert!(reasons.borrow().is_empty());

    // Clicking outside menu (100, 100) fires DismissReason::OutsidePress.
    click_at(&mut tree, Point::new(100.0, 100.0), VP);
    assert_eq!(*reasons.borrow(), vec![DismissReason::OutsidePress]);
}

// 4. Modal Inertness, Scrim & Focus Trap
#[test]
fn modal_paints_scrim_blocks_background_hit_hover_scroll_focus_and_traps_tab() {
    let mut tree = UiTree::new().unwrap();
    let bg_scroller = tree
        .append(tree.root(), abs_box(0.0, 0.0, 800.0, 600.0))
        .unwrap();
    tree.set_scroll_content_extent(bg_scroller, Size::new(800.0, 1200.0))
        .unwrap();

    let bg_btn_1_slot = IdSlot::new();
    let bg_btn_2_slot = IdSlot::new();
    tree.mount(
        bg_scroller,
        node()
            .style(abs_box(20.0, 20.0, 100.0, 32.0))
            .focusable(FocusPolicy::Tab)
            .on_mount(bg_btn_1_slot.capture()),
    )
    .unwrap();
    tree.mount(
        bg_scroller,
        node()
            .style(abs_box(20.0, 70.0, 100.0, 32.0))
            .focusable(FocusPolicy::Tab)
            .on_mount(bg_btn_2_slot.capture()),
    )
    .unwrap();
    let bg_btn_1 = bg_btn_1_slot.get();
    let bg_btn_2 = bg_btn_2_slot.get();

    // Hover and focus bg_btn_1 before opening Modal.
    tree.focus(bg_btn_1).unwrap();
    move_to(&mut tree, Point::new(40.0, 30.0), VP);
    assert!(tree.interaction_state(bg_btn_1).unwrap().hovered);

    let scrim_color = Color::from_rgba8(0, 0, 0, 56);
    let modal_bg = Color::from_rgba8(250, 250, 252, 255);
    let mut modal_style = fixed_box(300.0, 200.0);
    modal_style.background = modal_bg;

    let m_btn_1_slot = IdSlot::new();
    let m_btn_2_slot = IdSlot::new();
    let modal = tree
        .mount(
            tree.root(),
            node()
                .style(modal_style)
                .overlay(OverlayOptions::modal().scrim(Some(scrim_color)))
                .child(
                    node()
                        .style(fixed_box(80.0, 28.0))
                        .focusable(FocusPolicy::Tab)
                        .on_mount(m_btn_1_slot.capture()),
                )
                .child(
                    node()
                        .style(fixed_box(80.0, 28.0))
                        .focusable(FocusPolicy::Tab)
                        .on_mount(m_btn_2_slot.capture()),
                ),
        )
        .unwrap();
    let m_btn_1 = m_btn_1_slot.get();
    let m_btn_2 = m_btn_2_slot.get();

    // Opening Modal cleared inert hover and auto-focused m_btn_1!
    assert!(!tree.interaction_state(bg_btn_1).unwrap().hovered);
    assert_eq!(tree.focused_node(), Some(m_btn_1));

    // Scrim paints full viewport before modal background.
    assert_modal_scrim(&mut tree, modal, scrim_color, modal_bg);

    // Background hit_test, hover, wheel scroll, and programmatic focus are all blocked!
    assert_eq!(tree.hit_test(Point::new(40.0, 30.0)).unwrap(), None);
    move_to(&mut tree, Point::new(40.0, 30.0), VP);
    assert!(!tree.interaction_state(bg_btn_1).unwrap().hovered);
    wheel_at(&mut tree, Point::new(40.0, 30.0), 200.0, VP);
    assert_eq!(tree.scroll_offset(bg_scroller).unwrap(), Point::default());
    assert_eq!(tree.focus(bg_btn_1), Err(UiError::FocusUnavailable));
    assert_eq!(tree.focus(bg_btn_2), Err(UiError::FocusUnavailable));

    // Tab and Shift+Tab cycle strictly inside Modal!
    assert!(press_key(
        &mut tree,
        KeyCode::Tab,
        KeyModifiers::default(),
        VP
    ));
    assert_eq!(tree.focused_node(), Some(m_btn_2));
    assert!(press_key(
        &mut tree,
        KeyCode::Tab,
        KeyModifiers::default(),
        VP
    ));
    assert_eq!(tree.focused_node(), Some(m_btn_1));

    let shift = KeyModifiers {
        shift: true,
        ..KeyModifiers::default()
    };
    assert!(press_key(&mut tree, KeyCode::Tab, shift, VP));
    assert_eq!(tree.focused_node(), Some(m_btn_2));
}

fn assert_modal_scrim(tree: &mut UiTree, modal: NodeId, scrim_color: Color, modal_bg: Color) {
    let fills = collect_fills(tree, VP);
    let scrim_pos = fills
        .iter()
        .position(|(r, c, _, _)| {
            *r == Rect::from_origin_size(Point::default(), VP) && *c == scrim_color
        })
        .expect("modal scrim must paint");
    let modal_pos = fills
        .iter()
        .position(|(_, c, _, _)| *c == modal_bg)
        .expect("modal surface must paint");
    assert!(scrim_pos < modal_pos);
    assert_eq!(
        tree.bounds(modal).unwrap(),
        Rect::new(250.0, 200.0, 550.0, 400.0)
    );
}

// 5. Nested Overlay Inside Modal + Toast Above Modal
#[test]
fn nested_popover_inside_modal_and_toast_above_modal_stack_focus_and_dismiss_lifo() {
    let mut tree = UiTree::new().unwrap();
    let workspace_btn = tree
        .mount(
            tree.root(),
            node()
                .style(abs_box(20.0, 20.0, 100.0, 32.0))
                .focusable(FocusPolicy::Tab),
        )
        .unwrap();
    tree.focus(workspace_btn).unwrap();

    // Mount Toast first so its open_seq is earlier than Modal — Band 1 must still sort above Modal!
    let toast_color = Color::from_rgba8(20, 180, 90, 255);
    let mut toast_style = fixed_box(180.0, 44.0);
    toast_style.background = toast_color;
    let toast = tree
        .mount(
            tree.root(),
            node().style(toast_style).overlay(OverlayOptions::toast(
                ViewportAlign::End,
                ViewportAlign::End,
            )),
        )
        .unwrap();
    // Toast does NOT steal focus from workspace_btn.
    assert_eq!(tree.focused_node(), Some(workspace_btn));

    let modal_color = Color::from_rgba8(240, 240, 245, 255);
    let pop_color = Color::from_rgba8(255, 255, 255, 255);
    let mut modal_style = fixed_box(360.0, 240.0);
    modal_style.background = modal_color;
    let mut pop_style = fixed_box(140.0, 90.0);
    pop_style.background = pop_color;

    let select_trigger_slot = IdSlot::new();
    let modal_ok_slot = IdSlot::new();
    // Mount Modal first, then open child Select Popover inside Modal.
    let modal = tree
        .mount(
            tree.root(),
            node()
                .style(modal_style)
                .overlay(OverlayOptions::modal())
                .child(
                    node()
                        .style(fixed_box(120.0, 32.0))
                        .focusable(FocusPolicy::Tab)
                        .on_mount(select_trigger_slot.capture()),
                )
                .child(
                    node()
                        .style(fixed_box(80.0, 32.0))
                        .focusable(FocusPolicy::Tab)
                        .on_mount(modal_ok_slot.capture()),
                ),
        )
        .unwrap();
    tree.set_dismiss_handler(modal, move |reason, _, cmds| {
        assert_eq!(reason, DismissReason::Escape);
        cmds.remove(modal);
    })
    .unwrap();

    let select_trigger = select_trigger_slot.get();
    let modal_ok = modal_ok_slot.get();
    assert_eq!(tree.focused_node(), Some(select_trigger));

    let (child_popover, opt_1, opt_2) =
        mount_modal_popover(&mut tree, modal, select_trigger, pop_style);

    assert_eq!(tree.active_overlays(), vec![modal, child_popover, toast]);
    assert_eq!(tree.focused_node(), Some(opt_1));

    assert_nested_overlay_paint_order(&mut tree, [modal_color, pop_color, toast_color]);

    // Clicking inside Toast hits Toast and does NOT trigger OutsidePress dismissal on child_popover!
    let toast_center = Point::new(
        tree.bounds(toast).unwrap().origin().x() + 10.0,
        tree.bounds(toast).unwrap().origin().y() + 10.0,
    );
    assert_eq!(tree.hit_test(toast_center).unwrap(), Some(toast));
    click_at(&mut tree, toast_center, VP);
    assert!(tree.contains(child_popover));

    // Tab cycles across Modal + child_popover (never visiting workspace_btn or toast).
    let mut visited = Vec::new();
    for _ in 0..4 {
        press_key(&mut tree, KeyCode::Tab, KeyModifiers::default(), VP);
        visited.push(tree.focused_node().unwrap());
    }
    assert_eq!(visited, vec![opt_2, select_trigger, modal_ok, opt_1]);

    // First Escape dismisses child_popover and restores focus to select_trigger inside Modal!
    assert!(press_key(
        &mut tree,
        KeyCode::Escape,
        KeyModifiers::default(),
        VP
    ));
    assert!(!tree.contains(child_popover));
    assert!(tree.contains(modal));
    assert_eq!(tree.focused_node(), Some(select_trigger));

    // Second Escape dismisses Modal and restores focus to workspace_btn!
    assert!(press_key(
        &mut tree,
        KeyCode::Escape,
        KeyModifiers::default(),
        VP
    ));
    assert!(!tree.contains(modal));
    assert_eq!(tree.focused_node(), Some(workspace_btn));
}

fn assert_nested_overlay_paint_order(
    tree: &mut UiTree,
    [modal_color, pop_color, toast_color]: [Color; 3],
) {
    // Paint order: Modal -> Child Popover -> Toast.
    let fills = collect_fills(tree, VP);
    let m_idx = fills
        .iter()
        .position(|(_, c, _, _)| *c == modal_color)
        .unwrap();
    let p_idx = fills
        .iter()
        .position(|(_, c, _, _)| *c == pop_color)
        .unwrap();
    let t_idx = fills
        .iter()
        .position(|(_, c, _, _)| *c == toast_color)
        .unwrap();
    assert!(m_idx < p_idx && p_idx < t_idx);
}

fn mount_modal_popover(
    tree: &mut UiTree,
    modal: NodeId,
    select_trigger: NodeId,
    pop_style: Style,
) -> (NodeId, NodeId, NodeId) {
    let opt_1_slot = IdSlot::new();
    let opt_2_slot = IdSlot::new();
    let pop_slot: Rc<Cell<Option<NodeId>>> = Rc::new(Cell::new(None));
    let pop_slot_dismiss = Rc::clone(&pop_slot);
    let child_popover = tree
        .mount(
            modal,
            node()
                .style(pop_style)
                .overlay(
                    OverlayOptions::popover(select_trigger, AnchorPlacement::BottomStart)
                        .auto_focus(true),
                )
                .on_dismiss(move |_, _, cmds| {
                    if let Some(id) = pop_slot_dismiss.get() {
                        cmds.remove(id);
                    }
                })
                .child(
                    node()
                        .style(fixed_box(120.0, 28.0))
                        .focusable(FocusPolicy::Tab)
                        .on_mount(opt_1_slot.capture()),
                )
                .child(
                    node()
                        .style(fixed_box(120.0, 28.0))
                        .focusable(FocusPolicy::Tab)
                        .on_mount(opt_2_slot.capture()),
                ),
        )
        .unwrap();
    pop_slot.set(Some(child_popover));
    let opt_1 = opt_1_slot.get();
    let opt_2 = opt_2_slot.get();

    (child_popover, opt_1, opt_2)
}

// 6. Option 4A-1 Keymap Boundary
#[test]
fn keymap_bubbles_through_non_modal_overlay_and_stops_at_modal_boundary() {
    let mut tree = UiTree::new().unwrap();
    let fired: Rc<RefCell<Vec<&'static str>>> = Rc::new(RefCell::new(Vec::new()));

    let ctrl = KeyModifiers {
        control: true,
        ..KeyModifiers::default()
    };
    let bind = |key: &str, action: &str| {
        Keymap::new([KeyBinding::new(
            action,
            [KeyChord::logical(LogicalKey::Character(key.into()), ctrl)],
        )])
        .unwrap()
    };

    let f_global = Rc::clone(&fired);
    tree.register_action(
        tree.root(),
        Action::new("app.global", "Global"),
        move |_, _, _| {
            f_global.borrow_mut().push("app.global");
        },
    )
    .unwrap();
    tree.set_keymap(tree.root(), bind("g", "app.global"))
        .unwrap();

    let f_panel = Rc::clone(&fired);
    let panel = tree
        .mount(
            tree.root(),
            node().keymap(bind("l", "panel.local")).on_action(
                Action::new("panel.local", "Local"),
                move |_, _, _| {
                    f_panel.borrow_mut().push("panel.local");
                },
            ),
        )
        .unwrap();

    // Non-modal Popover under `panel`: unmatched shortcuts bubble to `panel` and `root`!
    let pop_input_slot = IdSlot::new();
    let popover = tree
        .mount(
            panel,
            node()
                .overlay(
                    OverlayOptions::new(OverlayLayer::Overlay, OverlayPlacement::center())
                        .auto_focus(true),
                )
                .child(
                    node()
                        .focusable(FocusPolicy::Tab)
                        .on_mount(pop_input_slot.capture()),
                ),
        )
        .unwrap();
    assert_eq!(tree.focused_node(), Some(pop_input_slot.get()));
    assert!(press_char_shortcut(&mut tree, "l", ctrl, VP));
    assert!(press_char_shortcut(&mut tree, "g", ctrl, VP));
    assert_eq!(*fired.borrow(), vec!["panel.local", "app.global"]);
    fired.borrow_mut().clear();
    tree.remove(popover).unwrap();

    // Modal under `panel` with child Popover inside Modal:
    let f_modal = Rc::clone(&fired);
    let nested_focus_slot = IdSlot::new();
    let modal = tree
        .mount(
            panel,
            node()
                .overlay(OverlayOptions::modal())
                .keymap(bind("s", "modal.save"))
                .on_action(Action::new("modal.save", "Save"), move |_, _, _| {
                    f_modal.borrow_mut().push("modal.save");
                })
                .child(
                    node()
                        .overlay(
                            OverlayOptions::new(OverlayLayer::Overlay, OverlayPlacement::center())
                                .auto_focus(true),
                        )
                        .child(
                            node()
                                .focusable(FocusPolicy::Tab)
                                .on_mount(nested_focus_slot.capture()),
                        ),
                ),
        )
        .unwrap();
    assert_eq!(tree.focused_node(), Some(nested_focus_slot.get()));

    // Ctrl+S bubbles from child Popover up to Modal and fires "modal.save"!
    assert!(press_char_shortcut(&mut tree, "s", ctrl, VP));
    assert_eq!(*fired.borrow(), vec!["modal.save"]);
    fired.borrow_mut().clear();

    // Ctrl+L (on `panel`) and Ctrl+G (on `root`) are blocked at the Modal boundary!
    assert!(!press_char_shortcut(&mut tree, "l", ctrl, VP));
    assert!(!press_char_shortcut(&mut tree, "g", ctrl, VP));
    assert!(fired.borrow().is_empty());
    tree.remove(modal).unwrap();
}

// 7. IME Preedit Priority & Unclipped Candidate Rect
#[test]
fn ime_preedit_consumes_escape_before_dismiss_and_keeps_candidate_rect_unclipped() {
    let mut system = TextSystem::without_system_fonts();
    system
        .register_font(include_bytes!("../../../oxiview-text/tests/fonts/NotoSans.ttf").to_vec())
        .unwrap();
    let fonts = Rc::new(RefCell::new(system));
    let text_style = TextStyle {
        family: Some("Noto Sans".into()),
        color: Color::from_rgba8(30, 30, 35, 255),
        ..TextStyle::default()
    };

    let mut tree = UiTree::new().unwrap();
    // Tiny 4x4 clipped container in the base tree!
    let mut tiny_clip = abs_box(10.0, 10.0, 4.0, 4.0);
    tiny_clip.overflow = Overflow::Clip;
    let clip_parent = tree.append(tree.root(), tiny_clip).unwrap();

    let dismissed = Rc::new(Cell::new(0_usize));
    let dismissed_clone = Rc::clone(&dismissed);
    let editable = Editable::new("", EditMode::SingleLine);
    let field_slot = IdSlot::new();

    let popover = tree
        .mount(
            clip_parent,
            node()
                .text_system(fonts)
                .style(fixed_box(220.0, 48.0))
                .overlay(
                    OverlayOptions::popover(clip_parent, AnchorPlacement::BottomStart)
                        .auto_focus(true),
                )
                .on_dismiss(move |reason, _, _| {
                    assert_eq!(reason, DismissReason::Escape);
                    dismissed_clone.set(dismissed_clone.get() + 1);
                })
                .child(
                    editable_text(editable, text_style)
                        .style(fixed_box(200.0, 32.0))
                        .on_mount(field_slot.capture()),
                ),
        )
        .unwrap();
    assert_eq!(tree.focused_node(), Some(field_slot.get()));

    // Editor visible viewport escapes the 4x4 clipped ancestor!
    let state = tree.focused_editor_state(VP).unwrap().unwrap();
    assert_eq!(state.viewport.size(), Size::new(200.0, 32.0));
    let snap = tree.focused_text_input_snapshot(VP).unwrap().unwrap();
    assert!(snap.caret.size().height() > 0.0);

    // Begin IME preedit composition.
    tree.apply_text_input_event(
        TextInputEvent {
            session: TextInputSession(state.session),
            revision: state.input_revision,
            sequence: 1,
            edit: TextInputEdit::SetMarked {
                range: 0..0,
                text: "nihao".into(),
                selection: 5..5,
            },
            timestamp: Duration::from_millis(5),
        },
        VP,
    )
    .unwrap();
    assert!(
        tree.focused_editor_state(VP)
            .unwrap()
            .unwrap()
            .marked
            .is_some()
    );

    // First Escape cancels IME preedit and does NOT dismiss the popover!
    assert!(press_key(
        &mut tree,
        KeyCode::Escape,
        KeyModifiers::default(),
        VP
    ));
    assert_eq!(dismissed.get(), 0);
    assert!(tree.contains(popover));
    assert!(
        tree.focused_editor_state(VP)
            .unwrap()
            .unwrap()
            .marked
            .is_none()
    );

    // Second Escape dismisses the popover!
    assert!(press_key(
        &mut tree,
        KeyCode::Escape,
        KeyModifiers::default(),
        VP
    ));
    assert_eq!(dismissed.get(), 1);
}

// 8. Lifecycle Cleanup, Validation & Invoker Removal Recovery
#[test]
fn lifecycle_cleanup_validation_and_invoker_removal_recovery() {
    let mut tree = UiTree::new().unwrap();
    let other_tree = UiTree::new().unwrap();

    // Validation rules:
    assert_eq!(
        tree.set_overlay(tree.root(), Some(OverlayOptions::modal())),
        Err(UiError::RootOperation)
    );
    let box_a = tree.append(tree.root(), fixed_box(40.0, 20.0)).unwrap();
    let child_of_a = tree.append(box_a, fixed_box(10.0, 10.0)).unwrap();

    assert!(matches!(
        tree.set_overlay(
            box_a,
            Some(OverlayOptions::new(
                OverlayLayer::Overlay,
                OverlayPlacement::Viewport(ViewportPlacement::center().padding(-1.0)),
            )),
        ),
        Err(UiError::Style(_))
    ));
    assert!(matches!(
        tree.set_overlay(
            box_a,
            Some(OverlayOptions::context_menu(Point::new(f64::NAN, 0.0))),
        ),
        Err(UiError::Style(_))
    ));
    assert_eq!(
        tree.set_overlay(
            box_a,
            Some(OverlayOptions::popover(
                other_tree.root(),
                AnchorPlacement::Bottom
            )),
        ),
        Err(UiError::ForeignNode)
    );
    assert_eq!(
        tree.set_overlay(
            box_a,
            Some(OverlayOptions::popover(box_a, AnchorPlacement::Bottom)),
        ),
        Err(UiError::Cycle)
    );
    assert_eq!(
        tree.set_overlay(
            box_a,
            Some(OverlayOptions::popover(child_of_a, AnchorPlacement::Bottom)),
        ),
        Err(UiError::Cycle)
    );

    let stale = tree.append(tree.root(), fixed_box(10.0, 10.0)).unwrap();
    tree.remove(stale).unwrap();
    assert_eq!(
        tree.set_overlay(
            box_a,
            Some(OverlayOptions::popover(stale, AnchorPlacement::Bottom)),
        ),
        Err(UiError::StaleNode)
    );

    // Reparenting an overlay's anchor into the overlay's own subtree is rejected as Cycle!
    let anchor = tree.append(tree.root(), fixed_box(50.0, 24.0)).unwrap();
    tree.set_overlay(
        box_a,
        Some(OverlayOptions::tooltip(anchor, AnchorPlacement::Top)),
    )
    .unwrap();
    assert_eq!(tree.reparent(anchor, box_a, 0), Err(UiError::Cycle));
    assert!(tree.overlay(box_a).unwrap().is_some());

    // Demoting set_overlay(box_a, None) restores box_a and child_of_a to base tree layout!
    tree.set_overlay(box_a, None).unwrap();
    assert!(tree.overlay(box_a).unwrap().is_none());
    tree.layout(VP).unwrap();
    assert_eq!(tree.bounds(box_a).unwrap().size(), Size::new(40.0, 20.0));
    tree.remove(box_a).unwrap();
    tree.remove(anchor).unwrap();
}

#[test]
fn modal_focus_recovery_honors_return_target_and_falls_back_after_invoker_loss() {
    let mut tree = UiTree::new().unwrap();
    // Focus recovery cases:
    let tab_before = tree
        .mount(tree.root(), node().focusable(FocusPolicy::Tab))
        .unwrap();
    let invoker = tree
        .mount(tree.root(), node().focusable(FocusPolicy::Tab))
        .unwrap();
    let explicit_return = tree
        .mount(tree.root(), node().focusable(FocusPolicy::Programmatic))
        .unwrap();
    let tab_after = tree
        .mount(tree.root(), node().focusable(FocusPolicy::Tab))
        .unwrap();

    // Case A: Hiding parent subtree retires child Modal and honors explicit focus_return_target!
    tree.focus(invoker).unwrap();
    let wrapper = tree.append(tree.root(), Style::default()).unwrap();
    let modal_a = tree
        .mount(
            wrapper,
            component(move || {
                Ok(node()
                    .focus_return_target(explicit_return)
                    .child(node().focusable(FocusPolicy::Tab)))
            })
            .overlay(OverlayOptions::modal()),
        )
        .unwrap();
    assert_eq!(tree.active_overlays(), vec![modal_a]);
    tree.set_visible(wrapper, false).unwrap();
    assert!(tree.active_overlays().is_empty());
    assert_eq!(tree.focused_node(), Some(explicit_return));
    tree.remove(wrapper).unwrap();

    // Case B: Invoker disabled while Modal is open -> recovers to next eligible Tab stop!
    tree.focus(invoker).unwrap();
    let modal_b = tree
        .mount(
            tree.root(),
            node()
                .overlay(OverlayOptions::modal())
                .child(node().focusable(FocusPolicy::Tab)),
        )
        .unwrap();
    tree.set_disabled(invoker, true).unwrap();
    tree.remove(modal_b).unwrap();
    assert_eq!(tree.focused_node(), Some(tab_after));

    // Case C: Invoker deleted while Modal is open -> recovers to remaining eligible Tab stop!
    tree.set_disabled(invoker, false).unwrap();
    tree.remove(tab_after).unwrap();
    tree.focus(invoker).unwrap();
    let modal_c = tree
        .mount(
            tree.root(),
            node()
                .overlay(OverlayOptions::modal())
                .child(node().focusable(FocusPolicy::Tab)),
        )
        .unwrap();
    tree.remove(invoker).unwrap();
    tree.remove(modal_c).unwrap();
    assert_eq!(tree.focused_node(), Some(tab_before));
}
