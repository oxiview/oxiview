//! `⌘K` `580pt` `OpticalGlass` command palette with live filtering, `AlphaMask` edge-faded
//! list, 240 Hz spring-gliding `obsidian_core` `CometBorderTrail` active row pill, and
//! `0 ms` `ArrowUp` / `ArrowDown` keyboard snap.

mod styles;

use crate::comet::{
    CometMode, CometTrailOptions, HALATION_DIAMETER, comet_primitives, halation_style,
    point_on_rounded_rect,
};
use crate::controls::primitives::LuminousKeycap;
use crate::error::Error;
use crate::palette::{LuminousPalette, LuminousSprings, LuminousTypeRole, luminous_text_style};
use oxiview_base::{Point, Rect};
use oxiview_core::{
    Action, AnimationStatus, FocusPolicy, KeyBinding, KeyChord, Keymap, NodeId, NodeSemantics,
    OverlayOptions, OverlayPlacement, PointerEventKind, ScrollAxes, SemanticRole, UiError, UiTree,
    View, ViewportPlacement, component, node, text,
};
use oxiview_platform::{KeyCode, KeyModifiers, LogicalKey, PointerButton};
use oxiview_reactive::{ReactiveError, Signal, effect, signal};
use oxiview_style::{
    LayoutPatch, Length, StylePatch,
    motion::{Motion, MotionSpec},
};
use oxiview_widgets::{Icon, IconName, TextField};
use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
    rc::Rc,
    time::Duration,
};
use styles::{
    FIELD_HEIGHT, ROW_HEIGHT, ROW_RADIUS, active_pill_style, backdrop_style, comet_layer_style,
    edge_fade_alpha_mask, list_style, panel_glass_style, row_style, rows_stack_style,
};

/// One searchable command entry inside [`OpticalCommandPalette`].
#[derive(Clone)]
#[must_use]
pub struct LuminousCommandItem {
    /// Unique non-empty command identifier.
    pub id: String,
    /// Visible searchable title.
    pub title: String,
    /// Optional category label.
    pub group: Option<String>,
    /// Optional trailing shortcut keycap label.
    pub shortcut: Option<String>,
    /// Optional decorative vector icon drawn beside the title.
    pub icon: Option<IconName>,
    /// Activation callback invoked on `Enter` or pointer click.
    pub on_execute: Rc<dyn Fn()>,
}

impl LuminousCommandItem {
    /// Creates a command item.
    pub fn new(
        id: impl Into<String>,
        title: impl Into<String>,
        on_execute: impl Fn() + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            group: None,
            shortcut: None,
            icon: None,
            on_execute: Rc::new(on_execute),
        }
    }

    /// Sets a font-independent command glyph.
    pub const fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Sets an optional category label.
    pub fn group(mut self, group: impl Into<String>) -> Self {
        self.group = Some(group.into());
        self
    }

    /// Sets an optional trailing shortcut keycap.
    pub fn shortcut(mut self, shortcut: impl Into<String>) -> Self {
        self.shortcut = Some(shortcut.into());
        self
    }
}

/// `⌘K` `OpticalGlass` command palette with live filtering, `AlphaMask` list edge fading,
/// 240 Hz spring-gliding `obsidian_core` comet active row pill, and strict `0 ms`
/// `ArrowUp` / `ArrowDown` snap.
#[must_use]
pub struct OpticalCommandPalette {
    palette: LuminousPalette,
    open: Signal<bool>,
    items: Vec<LuminousCommandItem>,
    query: Rc<RefCell<String>>,
    selected_index: Rc<Cell<usize>>,
    filtered_ids: Rc<RefCell<Vec<usize>>>,
    last_nav_instant: Rc<Cell<bool>>,
    search_node: Rc<Cell<Option<NodeId>>>,
    hint: String,
    footer: Option<View>,
}

impl OpticalCommandPalette {
    /// Creates an optical command palette bound to `open`.
    ///
    /// # Errors
    /// Returns [`Error::InvalidItemId`] if any command id is empty or duplicated.
    pub fn new(
        palette: LuminousPalette,
        open: Signal<bool>,
        items: Vec<LuminousCommandItem>,
    ) -> Result<Self, Error> {
        let mut seen = HashSet::with_capacity(items.len());
        for item in &items {
            if item.id.trim().is_empty() || !seen.insert(item.id.as_str()) {
                return Err(Error::InvalidItemId);
            }
        }
        let initial_indices: Vec<usize> = (0..items.len()).collect();
        Ok(Self {
            palette,
            open,
            items,
            query: Rc::new(RefCell::new(String::new())),
            selected_index: Rc::new(Cell::new(0)),
            filtered_ids: Rc::new(RefCell::new(initial_indices)),
            last_nav_instant: Rc::new(Cell::new(false)),
            search_node: Rc::new(Cell::new(None)),
            hint: "Search commands…".into(),
            footer: None,
        })
    }

    /// Supplies a localized search hint and a keyboard-help row below the scroll viewport.
    pub fn search_help(mut self, hint: impl Into<String>, footer: View) -> Self {
        self.hint = hint.into();
        self.footer = Some(footer);
        self
    }

    /// Returns the currently selected filtered row index.
    #[must_use]
    pub fn selected_index(&self) -> usize {
        self.selected_index.get()
    }

    /// Returns the number of commands currently matching the search query.
    #[must_use]
    pub fn filtered_count(&self) -> usize {
        self.filtered_ids.borrow().len()
    }

    /// Returns whether the most recent selection navigation used the `0 ms` keyboard snap path.
    #[must_use]
    pub fn last_navigation_was_instant(&self) -> bool {
        self.last_nav_instant.get()
    }

    /// Returns the mounted search `TextField` node identity, if mounted.
    #[must_use]
    pub fn search_node(&self) -> Option<NodeId> {
        self.search_node.get()
    }

    /// Builds the retained [`View`].
    pub fn view(self) -> View {
        let palette = self.palette;
        let open = self.open;
        let items: Rc<[LuminousCommandItem]> = self.items.into();
        let query_cell = Rc::clone(&self.query);
        let selected_cell = Rc::clone(&self.selected_index);
        let filtered_cell = Rc::clone(&self.filtered_ids);
        let instant_cell = Rc::clone(&self.last_nav_instant);
        let search_cell = Rc::clone(&self.search_node);

        component(move || {
            let revision = signal(0u64).map_err(|e| UiError::Reactive(e.to_string()))?;
            let state = Rc::new(PaletteState {
                palette,
                open,
                items,
                query: query_cell,
                selected: selected_cell,
                filtered: filtered_cell,
                last_instant: instant_cell,
                revision,
                pill_node: Cell::new(None),
                comet_node: Cell::new(None),
                glow_node: Cell::new(None),
                list_node: Cell::new(None),
                pill_motion: RefCell::new(PillMotion::new()),
            });
            build_palette_modal(state, search_cell, self.hint, self.footer)
        })
    }
}

struct PillMotion {
    y_motion: Option<Motion>,
    current_y: f64,
    comet_start: Option<Duration>,
}

impl PillMotion {
    fn new() -> Self {
        Self {
            y_motion: Motion::new(0.0).ok(),
            current_y: 0.0,
            comet_start: None,
        }
    }
}

struct PaletteState {
    palette: LuminousPalette,
    open: Signal<bool>,
    items: Rc<[LuminousCommandItem]>,
    query: Rc<RefCell<String>>,
    selected: Rc<Cell<usize>>,
    filtered: Rc<RefCell<Vec<usize>>>,
    last_instant: Rc<Cell<bool>>,
    revision: Signal<u64>,
    pill_node: Cell<Option<NodeId>>,
    comet_node: Cell<Option<NodeId>>,
    glow_node: Cell<Option<NodeId>>,
    list_node: Cell<Option<NodeId>>,
    pill_motion: RefCell<PillMotion>,
}

impl PaletteState {
    fn apply_query(&self, text: &str) {
        if let Ok(mut q) = self.query.try_borrow_mut() {
            q.clear();
            q.push_str(text);
        }
        let needle = text.trim().to_ascii_lowercase();
        if let Ok(mut list) = self.filtered.try_borrow_mut() {
            list.clear();
            for (idx, item) in self.items.iter().enumerate() {
                if needle.is_empty()
                    || item.title.to_ascii_lowercase().contains(&needle)
                    || item
                        .group
                        .as_deref()
                        .is_some_and(|g| g.to_ascii_lowercase().contains(&needle))
                {
                    list.push(idx);
                }
            }
        }
        self.selected.set(0);
        self.last_instant.set(true);
        if let Ok(mut motion) = self.pill_motion.try_borrow_mut() {
            motion.y_motion = Motion::new(0.0).ok();
            motion.current_y = 0.0;
        }
        self.bump_revision();
    }

    fn navigate_keyboard(&self, delta: isize) {
        let len = self.filtered.borrow().len();
        if len == 0 {
            return;
        }
        let current = self.selected.get().min(len - 1);
        let next = if delta < 0 {
            (current + len - 1) % len
        } else {
            (current + 1) % len
        };
        self.selected.set(next);
        // Mandatory 0 ms keyboard iron law.
        self.last_instant.set(true);
        if let Ok(mut motion) = self.pill_motion.try_borrow_mut() {
            let target_y = (next as f64) * ROW_HEIGHT;
            motion.y_motion = Motion::new(target_y).ok();
            motion.current_y = target_y;
        }
    }

    fn hover_row(&self, index: usize, timestamp: Duration) {
        let len = self.filtered.borrow().len();
        if index >= len || self.selected.get() == index {
            return;
        }
        self.selected.set(index);
        self.last_instant.set(false);
        if let Ok(mut motion) = self.pill_motion.try_borrow_mut() {
            let target_y = (index as f64) * ROW_HEIGHT;
            let spec = MotionSpec::Spring(LuminousSprings::SEGMENTED_PILL);
            if let Some(ym) = &mut motion.y_motion {
                let _ = ym.retarget(target_y, spec, timestamp);
            }
        }
    }

    fn execute_selected(&self) {
        let idx = self.selected.get();
        let item_index = self.filtered.borrow().get(idx).copied();
        if let Some(i) = item_index
            && let Some(item) = self.items.get(i)
        {
            let _ = self.open.set_if_changed(false);
            (item.on_execute)();
        }
    }

    fn bump_revision(&self) {
        let next = self.revision.get().unwrap_or(0).wrapping_add(1);
        let _ = self.revision.set(next);
    }
}

fn build_palette_modal(
    state: Rc<PaletteState>,
    search_cell: Rc<Cell<Option<NodeId>>>,
    hint: String,
    footer: Option<View>,
) -> Result<View, UiError> {
    let palette = state.palette;
    let open = state.open;
    let (field, search_view) = build_search_field(&state, hint);
    let list_view = build_palette_list(&state);
    let panel_state = Rc::clone(&state);
    let has_footer = footer.is_some();
    let mut panel = node()
        .bind_style(move || {
            panel_state.revision.get()?;
            Ok(panel_glass_style(
                palette,
                panel_state.filtered.borrow().len(),
                has_footer,
            ))
        })
        .child(search_view)
        .child(list_view);
    if let Some(footer) = footer {
        panel = panel.child(footer);
    }

    let options = OverlayOptions::modal()
        .placement(OverlayPlacement::Viewport(
            ViewportPlacement::center().padding(0.0),
        ))
        .scrim(Some(palette.scrim))
        .dismiss_on_escape(true);

    let setup_state = Rc::clone(&state);
    let setup_field = field.clone();
    let bind_state = Rc::clone(&state);

    Ok(node()
        .style(backdrop_style())
        .on_layout_change(|tree, id, rect| {
            let mut style = tree.style(id)?.clone();
            style.layout.padding.top = Length::Points((0.13 * rect.size().height()).round());
            tree.set_style(id, style)?;
            Ok(())
        })
        .semantics(NodeSemantics::new(SemanticRole::Dialog, "Command palette"))
        .overlay(options)
        .focusable(FocusPolicy::None)
        .on_setup(move |tree, backdrop_id| {
            setup_palette_overlay(tree, backdrop_id, &setup_field, &search_cell, setup_state)
        })
        .on_binding(move |backdrop_id, sender| {
            bind_palette_visibility(backdrop_id, sender, field, bind_state)
        })
        .on_dismiss(move |_, _, _| {
            let _ = open.set_if_changed(false);
        })
        .on_pointer(move |event, _, commands| {
            if event.target == event.current_target
                && event.kind == PointerEventKind::Down
                && event.button == Some(PointerButton::Primary)
            {
                commands.stop_propagation();
                let _ = open.set_if_changed(false);
            }
        })
        .child(panel))
}

fn build_search_field(state: &Rc<PaletteState>, hint: String) -> (TextField, View) {
    let palette = state.palette;
    let field = TextField::default()
        .with_placeholder(hint)
        .with_leading(move || {
            Icon::new(IconName::Command)
                .size(15.)
                .color(palette.iris)
                .view()
        })
        .with_trailing(move || LuminousKeycap::new(palette, "ESC").view());
    let view = field
        .view(
            "Search commands",
            luminous_text_style(LuminousTypeRole::Body, palette.text_primary),
        )
        .style_patch(StylePatch {
            layout: LayoutPatch {
                height: Some(Length::Points(FIELD_HEIGHT)),
                flex_grow: Some(0.0),
                flex_shrink: Some(0.0),
                ..Default::default()
            },
            ..Default::default()
        });
    let filter_state = Rc::clone(state);
    let wired = field.on_change(view, move |query, _, commands| {
        filter_state.apply_query(query);
        if let Some(list_id) = filter_state.list_node.get() {
            let sync_state = Rc::clone(&filter_state);
            commands.update(list_id, move |tree| {
                sync_pill_and_rows(tree, &sync_state)?;
                tree.wake_animation_driver(list_id)
            });
        }
    });
    (field, wired)
}

fn build_palette_list(state: &Rc<PaletteState>) -> View {
    let pill_state = Rc::clone(state);
    let comet_state = Rc::clone(state);
    let glow_state = Rc::clone(state);
    let active_pill = node()
        .style(active_pill_style(state.palette, 0.0, true))
        .on_mount(move |id| pill_state.pill_node.set(Some(id)))
        .child(
            node()
                .style(halation_style(
                    state.palette,
                    Point::new(-HALATION_DIAMETER, -HALATION_DIAMETER),
                ))
                .on_mount(move |id| glow_state.glow_node.set(Some(id))),
        )
        .child(
            node()
                .style(comet_layer_style())
                .on_mount(move |id| comet_state.comet_node.set(Some(id))),
        );

    let list_mount_state = Rc::clone(state);
    let driver_state = Rc::clone(state);
    let rows_container = build_rows_view(Rc::clone(state));
    node()
        .style(list_style())
        .auto_scroll(ScrollAxes::VERTICAL)
        .on_setup(|tree, id| {
            tree.add_scroll_listener(id, move |scroll, tree| {
                let top = scroll.offset.y() > 0.0;
                let bottom = scroll.offset.y() < scroll.max_offset.y();
                let mask = (top || bottom).then(|| edge_fade_alpha_mask(top, bottom));
                tree.set_alpha_mask(id, mask).map(|_| ())
            })
        })
        .on_mount(move |id| list_mount_state.list_node.set(Some(id)))
        .on_animation_frame(move |tree, _id, at| step_palette_driver(tree, at, &driver_state))
        .child(active_pill)
        .child(rows_container)
}

fn setup_palette_overlay(
    tree: &mut UiTree,
    backdrop_id: NodeId,
    field: &TextField,
    search_cell: &Rc<Cell<Option<NodeId>>>,
    state: Rc<PaletteState>,
) -> Result<(), UiError> {
    let initially_open = state.open.get().unwrap_or(false);
    tree.set_visible(backdrop_id, initially_open)?;
    if let Some(editor_id) = field.node() {
        search_cell.set(Some(editor_id));
        tree.set_semantics(
            editor_id,
            Some(NodeSemantics::new(
                SemanticRole::SearchBox,
                "Search commands",
            )),
        )?;
        install_palette_navigation(tree, editor_id, state, field)?;
        if initially_open {
            tree.focus(editor_id)?;
        }
    }
    Ok(())
}

fn bind_palette_visibility(
    backdrop_id: NodeId,
    sender: oxiview_core::UiCommandSender,
    field: TextField,
    state: Rc<PaletteState>,
) -> Result<(), UiError> {
    let open = state.open;
    let mut previous: Option<bool> = None;
    effect(move || {
        let is_open = open.get()?;
        if previous.replace(is_open) == Some(is_open) {
            return Ok(());
        }
        let editor_handle = field.clone();
        let st = Rc::clone(&state);
        sender
            .update(backdrop_id, move |tree| {
                tree.set_visible(backdrop_id, is_open)?;
                if is_open {
                    if let Some(editor_id) = editor_handle.node()
                        && tree.contains(editor_id)
                    {
                        tree.focus(editor_id)?;
                    }
                    if let Some(list_id) = st.list_node.get()
                        && tree.contains(list_id)
                    {
                        sync_pill_and_rows(tree, &st)?;
                        tree.wake_animation_driver(list_id)?;
                    }
                } else {
                    if let Some(editor_id) = editor_handle.node()
                        && tree.contains(editor_id)
                    {
                        tree.set_editor_source(editor_id, "")?;
                    }
                    st.apply_query("");
                }
                Ok(())
            })
            .map_err(|error| ReactiveError::User(error.to_string()))
    })
    .map(|_| ())
    .map_err(|error| UiError::Reactive(error.to_string()))
}

fn build_rows_view(state: Rc<PaletteState>) -> View {
    let palette = state.palette;
    let empty_state = Rc::clone(&state);
    let empty = text(
        "No matching commands",
        luminous_text_style(LuminousTypeRole::Body, palette.text_secondary),
    )
    .on_binding(move |id, sender| {
        effect(move || {
            empty_state.revision.get()?;
            sender
                .set_visible(id, empty_state.filtered.borrow().is_empty())
                .map_err(|error| ReactiveError::User(error.to_string()))
        })
        .map(|_| ())
        .map_err(|error| UiError::Reactive(error.to_string()))
    });
    let mut container = node().style(rows_stack_style());
    for (item_idx, item) in state.items.iter().enumerate() {
        let row_state = Rc::clone(&state);
        let click_state = Rc::clone(&state);
        let mut row = node()
            .style(row_style())
            .semantics(NodeSemantics::new(SemanticRole::ListItem, &item.title))
            .on_pointer(move |event, _, commands| {
                let pos = click_state
                    .filtered
                    .borrow()
                    .iter()
                    .position(|&i| i == item_idx);
                let Some(filtered_pos) = pos else {
                    return;
                };
                match event.kind {
                    PointerEventKind::Enter | PointerEventKind::Move => {
                        click_state.hover_row(filtered_pos, event.timestamp);
                        if let Some(list_id) = click_state.list_node.get() {
                            commands
                                .update(list_id, move |tree| tree.wake_animation_driver(list_id));
                        }
                    }
                    PointerEventKind::Down if event.button == Some(PointerButton::Primary) => {
                        click_state.selected.set(filtered_pos);
                        click_state.execute_selected();
                        commands.stop_propagation();
                    }
                    _ => {}
                }
            })
            .on_binding(move |row_id, sender| {
                let rev = row_state.revision;
                let st = Rc::clone(&row_state);
                effect(move || {
                    let _ = rev.get()?;
                    let visible = st.filtered.borrow().contains(&item_idx);
                    sender
                        .update(row_id, move |tree| tree.set_visible(row_id, visible))
                        .map_err(|error| ReactiveError::User(error.to_string()))
                })
                .map(|_| ())
                .map_err(|error| UiError::Reactive(error.to_string()))
            })
            .child(styles::command_label(item, palette));

        if let Some(shortcut) = &item.shortcut {
            row = row.child(LuminousKeycap::new(palette, shortcut).view());
        }
        container = container.child(row);
    }
    container.child(empty)
}

fn install_palette_navigation(
    tree: &mut UiTree,
    editor: NodeId,
    state: Rc<PaletteState>,
    field: &TextField,
) -> Result<(), UiError> {
    let mut shortcuts = Vec::new();
    for (key, action_id, desc) in [
        (
            KeyCode::ArrowDown,
            "oxiview.luminous.palette.next",
            "Next command",
        ),
        (
            KeyCode::ArrowUp,
            "oxiview.luminous.palette.prev",
            "Previous command",
        ),
        (
            KeyCode::Enter,
            "oxiview.luminous.palette.execute",
            "Execute command",
        ),
        (
            KeyCode::Escape,
            "oxiview.luminous.palette.dismiss",
            "Dismiss palette",
        ),
    ] {
        let chord = KeyChord::logical(LogicalKey::Named(key), KeyModifiers::default());
        let binding = KeyBinding::new(action_id, [chord]);
        shortcuts.push(if matches!(key, KeyCode::ArrowDown | KeyCode::ArrowUp) {
            binding.repeatable()
        } else {
            binding
        });
        let st = Rc::clone(&state);
        let input = field.editor();
        tree.register_action(
            editor,
            Action::new(action_id, desc),
            move |_, _, commands| {
                if input
                    .try_borrow()
                    .is_ok_and(|e| e.presentation().marked.is_some())
                {
                    return;
                }
                match key {
                    KeyCode::ArrowDown => {
                        st.navigate_keyboard(1);
                        if let Some(list_id) = st.list_node.get() {
                            let sync = Rc::clone(&st);
                            commands.update(list_id, move |tree| sync_pill_and_rows(tree, &sync));
                        }
                    }
                    KeyCode::ArrowUp => {
                        st.navigate_keyboard(-1);
                        if let Some(list_id) = st.list_node.get() {
                            let sync = Rc::clone(&st);
                            commands.update(list_id, move |tree| sync_pill_and_rows(tree, &sync));
                        }
                    }
                    KeyCode::Enter => st.execute_selected(),
                    KeyCode::Escape => {
                        let _ = st.open.set_if_changed(false);
                    }
                    _ => {}
                }
            },
        )?;
    }
    shortcuts.push(KeyBinding::new(
        "oxiview.luminous.palette.dismiss",
        [KeyChord::logical(
            LogicalKey::Character("k".into()),
            KeyModifiers {
                meta: cfg!(target_os = "macos"),
                control: !cfg!(target_os = "macos"),
                ..Default::default()
            },
        )],
    ));
    if let Some(existing) = tree.keymap(editor)? {
        let preserved = existing
            .effective_bindings()
            .filter(|binding| {
                !shortcuts
                    .iter()
                    .any(|new| binding.sequence.starts_with(&new.sequence))
            })
            .cloned()
            .collect::<Vec<_>>();
        shortcuts.extend(preserved);
    }
    let keymap = Keymap::new(shortcuts).map_err(|error| UiError::View(error.to_string()))?;
    tree.set_keymap(editor, keymap)
}

fn sync_pill_and_rows(tree: &mut UiTree, state: &PaletteState) -> Result<(), UiError> {
    let has_rows = !state.filtered.borrow().is_empty();
    let y = (state.selected.get() as f64) * ROW_HEIGHT;
    if let Some(pill_id) = state.pill_node.get()
        && tree.contains(pill_id)
    {
        tree.set_style(pill_id, active_pill_style(state.palette, y, has_rows))?;
    }
    if let Some(list_id) = state.list_node.get() {
        let scroll = tree.scroll_state(list_id)?;
        let offset = scroll.offset.y();
        let bottom = y + ROW_HEIGHT - scroll.viewport.height();
        if y < offset || bottom > offset {
            tree.set_scroll_offset(
                list_id,
                Point::new(0.0, if y < offset { y } else { bottom }),
            )?;
        }
    }
    Ok(())
}

fn step_palette_driver(
    tree: &mut UiTree,
    at: Duration,
    state: &PaletteState,
) -> Result<AnimationStatus, UiError> {
    if !state.open.get().unwrap_or(false) {
        return Ok(AnimationStatus::Settled);
    }
    let has_rows = !state.filtered.borrow().is_empty();
    let reduced = tree.reduced_motion();
    let mut motion = state
        .pill_motion
        .try_borrow_mut()
        .map_err(|_| UiError::HandlerBusy)?;
    if reduced {
        let target = state.selected.get() as f64 * ROW_HEIGHT;
        motion.y_motion = Motion::new(target).ok();
        motion.current_y = target;
    }
    let sample = motion.y_motion.as_ref().map(|m| m.sample(at));
    let y = sample.map_or(motion.current_y, |s| s.value);
    motion.current_y = y;
    let mut active = !reduced && sample.is_some_and(|s| s.active);

    let phase = if reduced || !has_rows {
        crate::comet::REDUCED_MOTION_PHASE
    } else {
        let start = *motion.comet_start.get_or_insert(at);
        active = true;
        (at.saturating_sub(start).as_secs_f64() / 3.8).rem_euclid(1.0)
    };
    drop(motion);

    if let Some(pill_id) = state.pill_node.get()
        && tree.contains(pill_id)
    {
        tree.set_style(pill_id, active_pill_style(state.palette, y, has_rows))?;
        if let Some(comet_id) = state.comet_node.get()
            && tree.contains(comet_id)
            && has_rows
        {
            let bounds = tree.bounds(pill_id)?;
            if bounds.size().width() > 2.0 && bounds.size().height() > 2.0 {
                let rect = Rect::from_origin_size(Point::new(0.0, 0.0), bounds.size());
                let opts = CometTrailOptions::default()
                    .mode(CometMode::SingleComet)
                    .radius(ROW_RADIUS);
                if let Ok(prims) = comet_primitives(rect, phase, &opts, &state.palette) {
                    tree.set_content(comet_id, prims)?;
                    if let Some(glow) = state.glow_node.get() {
                        let head = point_on_rounded_rect(rect, ROW_RADIUS, phase);
                        let half = HALATION_DIAMETER * 0.5;
                        let origin = Point::new(head.x() - half, head.y() - half);
                        tree.set_style(glow, halation_style(state.palette, origin))?;
                    }
                }
            }
        }
    }

    Ok(if active {
        AnimationStatus::Active
    } else {
        AnimationStatus::Settled
    })
}
