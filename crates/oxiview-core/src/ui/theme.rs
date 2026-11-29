use super::{
    NodeId, UiError, UiTree,
    commands::Work,
    editable::EditorDecorations,
    motion::{StyleChange, StyleTarget, validate_transition_spec},
    pointer::Handler,
    reactive_error,
    text::TextAppearance,
};
use oxiview_base::Color;
use oxiview_platform::{SystemAppearance, SystemPreferences};
use oxiview_reactive::{ReactiveError, Signal, batch, signal};
use oxiview_style::{
    AppearanceMode, FocusRing, InteractionState, StateVariant, Style, StylePatch, Theme,
    ThemeEnvironment, ThemeStyle, linear::LinearPalette, motion::MotionSpec,
};
use std::{
    collections::{HashMap, HashSet, VecDeque, hash_map::Entry},
    rc::Rc,
};

mod role;

/// Tracks the native preferences of one retained window. Each read observes its own field.
#[derive(Clone, Copy, Debug)]
pub struct PreferenceSignals {
    appearance: Signal<Option<SystemAppearance>>,
    accent_color: Signal<Option<Color>>,
    increased_contrast: Signal<Option<bool>>,
    reduced_motion: Signal<Option<bool>>,
    text_scale: Signal<Option<f64>>,
}

impl PreferenceSignals {
    /// Reads and tracks the system appearance, when available.
    pub fn appearance(self) -> Result<Option<SystemAppearance>, ReactiveError> {
        self.appearance.get()
    }

    /// Reads and tracks the system accent color, when available.
    pub fn accent_color(self) -> Result<Option<Color>, ReactiveError> {
        self.accent_color.get()
    }

    /// Reads and tracks the system contrast preference, when available.
    pub fn increased_contrast(self) -> Result<Option<bool>, ReactiveError> {
        self.increased_contrast.get()
    }

    /// Reads and tracks the system motion preference, when available.
    pub fn reduced_motion(self) -> Result<Option<bool>, ReactiveError> {
        self.reduced_motion.get()
    }

    /// Reads and tracks the system multiplier for logical font sizes, when available.
    pub fn text_scale(self) -> Result<Option<f64>, ReactiveError> {
        self.text_scale.get()
    }

    fn publish(self, preferences: SystemPreferences) -> Result<(), UiError> {
        batch(|| {
            self.appearance.set_if_changed(preferences.appearance)?;
            self.accent_color.set_if_changed(preferences.accent_color)?;
            self.increased_contrast
                .set_if_changed(preferences.increased_contrast)?;
            self.reduced_motion
                .set_if_changed(preferences.reduced_motion)?;
            self.text_scale.set_if_changed(preferences.text_scale)?;
            Ok(())
        })
        .map_err(reactive_error)
    }
}

/// Sparse declarations moved from a Builder into the mounted node.
#[derive(Default)]
pub(super) struct ViewStyles {
    pub(super) role: Option<ThemeRole>,
    pub(super) base: Option<Box<StylePatch>>,
    pub(super) variants: [Option<Box<StylePatch>>; 4],
}

impl ViewStyles {
    pub(super) fn overlay(&mut self, other: Self) {
        if other.role.is_some() {
            self.role = other.role;
        }
        merge_patch(&mut self.base, other.base);
        for (current, later) in self.variants.iter_mut().zip(other.variants) {
            merge_patch(current, later);
        }
    }

    fn active(&self, state: InteractionState) -> impl Iterator<Item = &StylePatch> {
        self.base
            .as_deref()
            .into_iter()
            .chain(
                StateVariant::PRIORITY
                    .into_iter()
                    .filter_map(move |variant| {
                        if variant.applies(state) {
                            self.variants[variant as usize].as_deref()
                        } else {
                            None
                        }
                    }),
            )
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct ThemeRole {
    pub(super) widget: Rc<str>,
    pub(super) base: Option<Rc<str>>,
}

impl ThemeRole {
    fn uses_linear_palette(&self, theme: &Theme, fallback: &Theme) -> bool {
        theme.uses_linear_palette_for(&self.widget)
            || self
                .base
                .as_deref()
                .is_some_and(|base| theme.uses_linear_palette_for(base))
            || fallback.uses_linear_palette_for(&self.widget)
    }
}

pub(super) fn merge_patch(current: &mut Option<Box<StylePatch>>, later: Option<Box<StylePatch>>) {
    if let Some(later) = later {
        if let Some(current) = current {
            current.overlay(*later);
        } else {
            *current = Some(later);
        }
    }
}

#[derive(Default)]
pub(super) struct NodeStyles {
    local: ViewStyles,
    complete: Option<Box<Style>>,
    state: InteractionState,
    tracks_state: bool,
    pub(super) painted: bool,
    pending: bool,
    consumer: Option<Consumer>,
    pub(super) focus_ring: Option<PositionedFocusRing>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct PositionedFocusRing {
    pub(super) ring: FocusRing,
    pub(super) offset: f64,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Consumer {
    role: ThemeRole,
    state: InteractionState,
    usage: ThemeUsage,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct ThemeUsage {
    background: bool,
    border_color: bool,
    border_radii: bool,
    padding: bool,
    opacity: bool,
    focus_ring: bool,
    text_size: bool,
    text_color: bool,
    editor: bool,
}

#[derive(Clone, Copy, Default, PartialEq)]
struct ResolvedTheme {
    style: ThemeStyle,
    ring_offset: f64,
    editor: Option<EditorDecorations>,
}

impl Consumer {
    fn resolve(
        &self,
        theme: &Theme,
        fallback: &Theme,
        environment: ThemeEnvironment,
    ) -> ResolvedTheme {
        let (source, offset) =
            theme.resolve_with_focus_offset(&self.role.widget, self.state, environment);
        let (base, base_offset) = self
            .role
            .base
            .as_deref()
            .map(|base| theme.resolve_with_focus_offset(base, self.state, environment))
            .unwrap_or_default();
        let (defaults, default_offset) =
            fallback.resolve_with_focus_offset(&self.role.widget, self.state, environment);
        let style = ThemeStyle {
            background: source
                .background
                .or(base.background)
                .or(defaults.background)
                .filter(|_| self.usage.background),
            border_color: source
                .border_color
                .or(base.border_color)
                .or(defaults.border_color)
                .filter(|_| self.usage.border_color),
            border_radii: source
                .border_radii
                .or(base.border_radii)
                .or(defaults.border_radii)
                .filter(|_| self.usage.border_radii),
            padding: source
                .padding
                .or(base.padding)
                .or(defaults.padding)
                .filter(|_| self.usage.padding),
            opacity: source
                .opacity
                .or(base.opacity)
                .or(defaults.opacity)
                .filter(|_| self.usage.opacity),
            focus_ring: source
                .focus_ring
                .or(base.focus_ring)
                .or(defaults.focus_ring)
                .filter(|_| self.usage.focus_ring),
            text_size: source
                .text_size
                .or(base.text_size)
                .or(defaults.text_size)
                .filter(|_| self.usage.text_size),
            text_color: source
                .text_color
                .or(base.text_color)
                .or(defaults.text_color)
                .filter(|_| self.usage.text_color),
        };
        let ring_offset = if style.focus_ring.is_none() {
            0.0
        } else if source.focus_ring.is_some() {
            offset
        } else if base.focus_ring.is_some() {
            base_offset
        } else {
            default_offset
        };
        let editor = (self.usage.editor && self.role.uses_linear_palette(theme, fallback))
            .then(|| EditorDecorations::linear(LinearPalette::for_dark(environment.dark)));
        ResolvedTheme {
            style,
            ring_offset,
            editor,
        }
    }
}

impl NodeStyles {
    fn consumer(&self, state: InteractionState, text: bool, editor: bool) -> Option<Consumer> {
        let role = self.local.role.clone()?;
        let sparse = self.complete.is_none();
        let mut usage = ThemeUsage {
            background: sparse,
            border_color: sparse,
            border_radii: sparse,
            padding: sparse,
            opacity: sparse,
            focus_ring: state.focused,
            text_size: text,
            text_color: text || editor,
            editor,
        };
        for local in self.local.active(state) {
            usage.background &= local.background.is_none();
            usage.border_color &= local.border_color.is_none();
            usage.border_radii &= local.border_radii.is_none();
            usage.padding &= local.layout.padding.is_none();
            usage.opacity &= local.opacity.is_none();
            usage.focus_ring &= local.focus_ring.is_none();
            usage.text_size &= local.text_size.is_none();
            usage.text_color &= local.text_color.is_none();
        }
        Some(Consumer { role, state, usage })
    }

    fn resolve(&self, state: InteractionState, mut theme: ResolvedTheme) -> (Style, ResolvedTheme) {
        let mut style = self.complete.as_deref().cloned().unwrap_or_default();
        if self.complete.is_none() {
            theme.style.apply_to(&mut style);
        }
        for local in self.local.active(state) {
            local.apply_to(&mut style);
            if let Some(ring) = local.focus_ring {
                theme.style.focus_ring = Some(ring);
                theme.ring_offset = 0.0;
            }
            theme.style.text_size = local.text_size.or(theme.style.text_size);
            theme.style.text_color = local.text_color.or(theme.style.text_color);
        }
        (style, theme)
    }
}

struct Consumers {
    values: ResolvedTheme,
    nodes: HashSet<NodeId>,
}

pub(super) struct ThemeState {
    theme: Theme,
    fallback: Theme,
    mode: AppearanceMode,
    preferences: SystemPreferences,
    signals: PreferenceSignals,
    consumers: HashMap<Consumer, Consumers>,
    text_nodes: HashSet<NodeId>,
    pending: VecDeque<NodeId>,
}

impl ThemeState {
    pub(super) fn new() -> Result<Self, ReactiveError> {
        Ok(Self {
            theme: Theme::default(),
            fallback: Theme::default(),
            mode: AppearanceMode::default(),
            preferences: SystemPreferences::default(),
            signals: PreferenceSignals {
                appearance: signal(None)?,
                accent_color: signal(None)?,
                increased_contrast: signal(None)?,
                reduced_motion: signal(None)?,
                text_scale: signal(None)?,
            },
            consumers: HashMap::new(),
            text_nodes: HashSet::new(),
            pending: VecDeque::new(),
        })
    }

    pub(super) fn has_pending_styles(&self) -> bool {
        !self.pending.is_empty()
    }

    pub(super) fn system_reduced_motion(&self) -> bool {
        self.preferences.reduced_motion == Some(true)
    }

    fn values_for(&self, consumer: &Consumer) -> ResolvedTheme {
        self.consumers.get(consumer).map_or_else(
            || {
                consumer.resolve(
                    &self.theme,
                    &self.fallback,
                    environment(self.mode, self.preferences),
                )
            },
            |group| group.values,
        )
    }

    fn remove_consumer(&mut self, id: NodeId, consumer: &Consumer) {
        if let Some(group) = self.consumers.get_mut(consumer) {
            group.nodes.remove(&id);
            if group.nodes.is_empty() {
                self.consumers.remove(consumer);
            }
        }
    }
}

enum ThemeRevision {
    Override(Theme),
    Fallback(Theme),
}

impl UiTree {
    /// Returns the independent, window-owned system preference signals.
    pub fn preference_signals(&self) -> PreferenceSignals {
        self.visual.theme.signals
    }

    /// Returns the window's chosen appearance mode.
    pub fn appearance_mode(&self) -> AppearanceMode {
        self.visual.theme.mode
    }

    /// Returns the official Linear Precision colors for the effective appearance.
    pub fn linear_palette(&self) -> LinearPalette {
        LinearPalette::for_dark(
            environment(self.visual.theme.mode, self.visual.theme.preferences).dark,
        )
    }

    /// Selects the palette for the window and returns whether visual work changed.
    pub fn set_appearance_mode(&mut self, mode: AppearanceMode) -> Result<bool, UiError> {
        self.update_theme(None, mode, self.visual.theme.preferences)
    }

    /// Installs a validated theme revision and returns whether visual work changed.
    pub fn set_theme(&mut self, theme: Theme) -> Result<bool, UiError> {
        self.update_theme(
            Some(ThemeRevision::Override(theme)),
            self.visual.theme.mode,
            self.visual.theme.preferences,
        )
    }

    /// Updates default widget rules while keeping the installed theme's declarations.
    pub fn set_theme_fallback(&mut self, theme: Theme) -> Result<bool, UiError> {
        self.update_theme(
            Some(ThemeRevision::Fallback(theme)),
            self.visual.theme.mode,
            self.visual.theme.preferences,
        )
    }

    /// Returns whether a non-default theme fallback is installed.
    pub fn has_theme_fallback(&self) -> bool {
        self.visual.theme.fallback != Theme::default()
    }

    /// Publishes an owned preference snapshot and resolves affected visual properties.
    pub fn set_system_preferences(
        &mut self,
        mut preferences: SystemPreferences,
    ) -> Result<bool, UiError> {
        preferences.text_scale = preferences
            .text_scale
            .filter(|scale| scale.is_finite() && *scale > 0.0);
        preferences.accent_color = preferences.accent_color.filter(|color| {
            let [r, g, b, a] = color.to_srgb();
            [r, g, b, a].into_iter().all(f32::is_finite) && (0.0..=1.0).contains(&a)
        });
        let changed = self.update_theme(None, self.visual.theme.mode, preferences)?;
        Ok(self.apply_reduced_motion()? || changed)
    }

    fn update_theme(
        &mut self,
        candidate: Option<ThemeRevision>,
        mode: AppearanceMode,
        preferences: SystemPreferences,
    ) -> Result<bool, UiError> {
        if self.arena.closed {
            return Err(UiError::Closed);
        }
        let current = &self.visual.theme;
        let next_environment = environment(mode, preferences);
        let scale = preferences.text_scale.unwrap_or(1.0);
        let (theme, fallback) = match &candidate {
            Some(ThemeRevision::Override(theme)) => (theme, &current.fallback),
            Some(ThemeRevision::Fallback(fallback)) => (&current.theme, fallback),
            None => (&current.theme, &current.fallback),
        };
        let mut affected = HashMap::new();
        let mut group_updates = Vec::new();

        if theme != &current.theme
            || fallback != &current.fallback
            || next_environment != environment(current.mode, current.preferences)
        {
            for (consumer, group) in &current.consumers {
                let values = consumer.resolve(theme, fallback, next_environment);
                if values != group.values {
                    affected.extend(group.nodes.iter().map(|id| (*id, values)));
                    group_updates.push((consumer.clone(), values));
                }
            }
        }
        if scale != current.preferences.text_scale.unwrap_or(1.0) {
            for &id in &current.text_nodes {
                if let Entry::Vacant(entry) = affected.entry(id) {
                    self.node(id)?;
                    let values = self
                        .visual
                        .node_styles
                        .get(id.slot)
                        .and_then(|styles| styles.consumer.as_ref())
                        .and_then(|consumer| current.consumers.get(consumer))
                        .map_or_else(ResolvedTheme::default, |group| group.values);
                    entry.insert(values);
                }
            }
        }

        let updates = affected
            .into_iter()
            .map(|(id, values)| {
                let state = self
                    .visual
                    .node_styles
                    .get(id.slot)
                    .map_or(InteractionState::default(), |styles| styles.state);
                self.resolve_style_target(id, state, values, scale)
                    .map(|target| (id, target))
            })
            .collect::<Result<Vec<_>, _>>()?;
        // A theme revision cannot change `display`. All fallible style and
        // text preparation takes place before any of these commits.
        let mut changed = false;
        for (id, target) in updates {
            changed |= self.change_style_target(id, target, StyleChange::ThemeRevision)?;
        }
        for (consumer, values) in group_updates {
            if let Some(group) = self.visual.theme.consumers.get_mut(&consumer) {
                group.values = values;
            }
        }
        match candidate {
            Some(ThemeRevision::Override(theme)) => self.visual.theme.theme = theme,
            Some(ThemeRevision::Fallback(fallback)) => self.visual.theme.fallback = fallback,
            None => {}
        }
        self.visual.theme.mode = mode;
        if preferences != self.visual.theme.preferences {
            self.visual.theme.preferences = preferences;
            self.visual.theme.signals.publish(preferences)?;
        }
        Ok(changed)
    }

    pub(super) fn install_node_styles(
        &mut self,
        id: NodeId,
        local: ViewStyles,
        complete: Option<Style>,
    ) -> Result<(), UiError> {
        if let Some(role) = &local.role
            && let Some(base) = &role.base
        {
            ThemeRole::validate(&role.widget, Some(base))?;
        }
        for patch in local.base.iter().chain(local.variants.iter().flatten()) {
            patch
                .validate()
                .map_err(|error| UiError::Style(error.to_string()))?;
        }
        let tracks_state = local.role.is_some()
            || local.variants.iter().any(Option::is_some)
            || local
                .base
                .as_ref()
                .is_some_and(|base| base.focus_ring.is_some());
        self.node(id)?;
        self.visual.node_styles.insert(
            id.slot,
            NodeStyles {
                local,
                complete: complete.map(Box::new),
                state: InteractionState::default(),
                tracks_state,
                painted: false,
                pending: false,
                consumer: None,
                focus_ring: None,
            },
        );
        self.refresh_resolved_style(
            id,
            StyleChange::Immediate,
            &mut |_, _, _| {},
            &mut Work::default(),
        )?;
        Ok(())
    }

    pub(super) fn install_text_style(&mut self, id: NodeId) -> Result<(), UiError> {
        self.visual.theme.text_nodes.insert(id);
        self.refresh_resolved_style(
            id,
            StyleChange::Immediate,
            &mut |_, _, _| {},
            &mut Work::default(),
        )?;
        Ok(())
    }

    pub(super) fn install_editor_style(&mut self, id: NodeId) -> Result<(), UiError> {
        self.node(id)?;
        if self.visual.node_styles.contains(id.slot) {
            self.refresh_resolved_style(
                id,
                StyleChange::Immediate,
                &mut |_, _, _| {},
                &mut Work::default(),
            )?;
        }
        Ok(())
    }

    pub(super) fn set_local_style(
        &mut self,
        id: NodeId,
        style: Style,
        handler: &mut Handler<'_>,
        work: &mut Work,
    ) -> Result<bool, UiError> {
        self.assign_local_style(id, style, StyleChange::Immediate, handler, work)
    }

    pub(super) fn transition_local_style(
        &mut self,
        id: NodeId,
        style: Style,
        spec: MotionSpec,
        handler: &mut Handler<'_>,
        work: &mut Work,
    ) -> Result<bool, UiError> {
        validate_transition_spec(spec)?;
        self.assign_local_style(id, style, StyleChange::Explicit(spec), handler, work)
    }

    fn assign_local_style(
        &mut self,
        id: NodeId,
        style: Style,
        change: StyleChange,
        handler: &mut Handler<'_>,
        work: &mut Work,
    ) -> Result<bool, UiError> {
        self.validate_style(&style)?;
        self.node(id)?;
        if !self.visual.node_styles.contains(id.slot) {
            self.prepare_display_suppression(id, style.layout.display, handler, work)?;
            if matches!(change, StyleChange::Immediate) {
                let changed = self.apply_style(id, style)?;
                self.sync_overlay_activations(handler, work)?;
                return Ok(self.cancel_style_transition(id)? || changed);
            }
            let mut target = self.current_style_target(id)?;
            target.style = style;
            let changed = self.change_style_target(id, target, change)?;
            self.sync_overlay_activations(handler, work)?;
            return Ok(changed);
        }
        let previous = self
            .visual
            .node_styles
            .get_mut(id.slot)
            .and_then(|styles| styles.complete.replace(Box::new(style)));
        let result = self.refresh_resolved_style(id, change, handler, work);
        if result.is_err()
            && let Some(styles) = self.visual.node_styles.get_mut(id.slot)
        {
            styles.complete = previous;
        }
        result
    }

    fn refresh_resolved_style(
        &mut self,
        id: NodeId,
        mut change: StyleChange,
        handler: &mut Handler<'_>,
        work: &mut Work,
    ) -> Result<bool, UiError> {
        self.node(id)?;
        let state = if self.visual.node_styles.contains(id.slot) {
            self.interaction_state(id)?
        } else {
            InteractionState::default()
        };
        if matches!(change, StyleChange::StateVariant)
            && let Some(styles) = self.visual.node_styles.get(id.slot)
        {
            if styles.state == state {
                return Ok(false);
            }
            if !styles.painted {
                change = StyleChange::Immediate;
            }
        }
        let old_consumer = self
            .visual
            .node_styles
            .get(id.slot)
            .and_then(|styles| styles.consumer.clone());
        let has_text = self.arena.texts.contains(id.slot);
        let has_editor = self.interaction.editors.contains(id.slot);
        let consumer = self
            .visual
            .node_styles
            .get(id.slot)
            .and_then(|styles| styles.consumer(state, has_text, has_editor));
        if matches!(change, StyleChange::StateVariant)
            && consumer.as_ref().is_some_and(|consumer| {
                consumer
                    .role
                    .uses_linear_palette(&self.visual.theme.theme, &self.visual.theme.fallback)
            })
        {
            change = StyleChange::LinearStateVariant;
        }
        let values = consumer
            .as_ref()
            .map_or_else(ResolvedTheme::default, |key| {
                self.visual.theme.values_for(key)
            });
        let target = self.resolve_style_target(
            id,
            state,
            values,
            self.visual.theme.preferences.text_scale.unwrap_or(1.0),
        )?;
        self.prepare_display_suppression(id, target.style.layout.display, handler, work)?;
        let changed = self.change_style_target(id, target, change)?;
        self.sync_overlay_activations(handler, work)?;
        if consumer != old_consumer {
            if let Some(old) = old_consumer {
                self.visual.theme.remove_consumer(id, &old);
            }
            if let Some(key) = &consumer {
                self.visual
                    .theme
                    .consumers
                    .entry(key.clone())
                    .or_insert_with(|| Consumers {
                        values,
                        nodes: HashSet::new(),
                    })
                    .nodes
                    .insert(id);
            }
        }
        if let Some(styles) = self.visual.node_styles.get_mut(id.slot) {
            styles.state = state;
            styles.consumer = consumer;
        }
        Ok(changed)
    }

    pub(super) fn mark_interaction_style(&mut self, id: NodeId) -> Result<(), UiError> {
        self.node(id)?;
        let tracks = self
            .visual
            .node_styles
            .get(id.slot)
            .is_some_and(|styles| styles.tracks_state && !styles.pending);
        if tracks {
            if let Some(styles) = self.visual.node_styles.get_mut(id.slot) {
                styles.pending = true;
            }
            self.visual.theme.pending.push_back(id);
        }
        Ok(())
    }

    // Each round visits only nodes affected by state changes. Cleanup can mark
    // additional nodes for the following round.
    pub(super) fn sync_interaction_styles(
        &mut self,
        handler: &mut Handler<'_>,
        work: &mut Work,
    ) -> Result<bool, UiError> {
        for _ in 0..self.visual.theme.pending.len() {
            let Some(id) = self.visual.theme.pending.pop_front() else {
                break;
            };
            if self.node(id).is_ok() && self.visual.node_styles.contains(id.slot) {
                if let Some(styles) = self.visual.node_styles.get_mut(id.slot) {
                    styles.pending = false;
                }
                self.refresh_resolved_style(id, StyleChange::StateVariant, handler, work)?;
            }
        }
        Ok(!self.visual.theme.pending.is_empty())
    }

    pub(super) fn untrack_node_styles(&mut self, id: NodeId) -> Result<(), UiError> {
        self.cancel_style_transition(id)?;
        self.node(id)?;
        let has_text = self.arena.texts.contains(id.slot);
        let consumer = self
            .visual
            .node_styles
            .get_mut(id.slot)
            .and_then(|styles| styles.consumer.take());
        if let Some(consumer) = consumer {
            self.visual.theme.remove_consumer(id, &consumer);
        }
        if has_text {
            self.visual.theme.text_nodes.remove(&id);
        }
        Ok(())
    }

    pub(super) fn clear_theme_consumers(&mut self) {
        self.visual.theme.consumers.clear();
        self.visual.theme.text_nodes.clear();
        self.visual.theme.pending.clear();
    }

    fn resolve_style_target(
        &self,
        id: NodeId,
        state: InteractionState,
        values: ResolvedTheme,
        scale: f64,
    ) -> Result<StyleTarget, UiError> {
        self.node(id)?;
        let (style, values) = if let Some(styles) = self.visual.node_styles.get(id.slot) {
            let (style, values) = styles.resolve(state, values);
            self.validate_style(&style)?;
            (style, values)
        } else {
            (self.node(id)?.style.clone(), values)
        };
        let text = self.arena.texts.get(id.slot).map(|text| {
            text.resolve_appearance(values.style.text_color, values.style.text_size, scale)
        });
        let editor = self
            .interaction
            .editors
            .get(id.slot)
            .map(|editor| editor.resolve_appearance(values.style.text_color, values.editor));
        if text.is_some() {
            self.style_target_remeasures(id, text)?;
        }
        let ring = values
            .style
            .focus_ring
            .filter(|ring| state.focused && ring.width > 0.0)
            .map(|ring| PositionedFocusRing {
                ring,
                offset: values.ring_offset,
            });
        Ok(StyleTarget {
            style,
            text,
            editor,
            ring,
        })
    }

    pub(super) fn current_style_target(&self, id: NodeId) -> Result<StyleTarget, UiError> {
        let style = self.node(id)?.style.clone();
        Ok(StyleTarget {
            style,
            text: self.arena.texts.get(id.slot).map(|text| text.appearance()),
            editor: self
                .interaction
                .editors
                .get(id.slot)
                .map(|editor| editor.appearance()),
            ring: self
                .visual
                .node_styles
                .get(id.slot)
                .and_then(|styles| styles.focus_ring),
        })
    }

    fn style_target_remeasures(
        &self,
        id: NodeId,
        appearance: Option<TextAppearance>,
    ) -> Result<bool, UiError> {
        let Some(appearance) = appearance else {
            return Ok(false);
        };
        let remeasure = match self.arena.texts.get(id.slot) {
            Some(text) => text.appearance_changes_metrics(appearance)?,
            None => return Ok(false),
        };
        if remeasure && self.node(id)?.content_revision == u64::MAX {
            return Err(UiError::RevisionExhausted);
        }
        Ok(remeasure)
    }

    pub(super) fn apply_style_target(
        &mut self,
        id: NodeId,
        target: StyleTarget,
    ) -> Result<bool, UiError> {
        let remeasure = self.style_target_remeasures(id, target.text)?;
        let changed = self.apply_style(id, target.style)?;
        let previous_ring = self
            .visual
            .node_styles
            .get_mut(id.slot)
            .and_then(|styles| std::mem::replace(&mut styles.focus_ring, target.ring));
        let mut repaint_text = false;
        if let Some(appearance) = target.text
            && let Some(text) = self.arena.texts.get(id.slot).cloned()
        {
            let old = text.appearance();
            repaint_text = remeasure || appearance.color != old.color;
            if old != appearance {
                text.set_appearance(appearance);
            }
            if repaint_text {
                self.node_mut(id)?.painting = None;
            }
        }
        if remeasure {
            self.bump_measure_revision(id)?;
        } else if repaint_text {
            self.dirty_paint();
        }
        let repaint_editor = target
            .editor
            .zip(self.interaction.editors.get(id.slot))
            .is_some_and(|(appearance, editor)| editor.set_appearance(appearance));
        if repaint_editor {
            self.dirty_editor(id);
        }
        let ring_geometry = |ring: PositionedFocusRing| (ring.ring.width, ring.offset);
        if previous_ring.map(ring_geometry) != target.ring.map(ring_geometry) {
            self.dirty_paint();
        } else if previous_ring != target.ring
            && let Some(draws) = self.dirty_draws(id)
        {
            draws.focus_ring = true;
        }
        Ok(changed || repaint_text || repaint_editor || previous_ring != target.ring)
    }
}

fn environment(mode: AppearanceMode, preferences: SystemPreferences) -> ThemeEnvironment {
    let dark = match mode {
        AppearanceMode::System => matches!(preferences.appearance, Some(SystemAppearance::Dark)),
        AppearanceMode::Light => false,
        AppearanceMode::Dark => true,
    };
    ThemeEnvironment {
        dark,
        increased_contrast: preferences.increased_contrast.unwrap_or(false),
        accent_color: preferences.accent_color,
    }
}

#[cfg(test)]
mod tests;
