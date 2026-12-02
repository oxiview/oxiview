//! Theme revisions, system preferences, and style resolution for the UI tree.

mod node_styles;
mod role;

use super::{
    NodeId, UiError, UiTree, commands::Work, editable::EditorDecorations, motion::StyleChange,
    reactive_error,
};
use oxiview_base::Color;
use oxiview_platform::{SystemAppearance, SystemPreferences};
use oxiview_reactive::{ReactiveError, Signal, batch, signal};
use oxiview_style::{
    AppearanceMode, FocusRing, InteractionState, StateVariant, Style, StylePatch, Theme,
    ThemeEnvironment, ThemeStyle, linear::LinearPalette,
};
use std::{
    collections::{HashMap, HashSet, VecDeque, hash_map::Entry},
    rc::Rc,
};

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
#[expect(
    clippy::struct_excessive_bools,
    reason = "local style patches can independently override each theme input"
)]
struct ThemeUsage {
    background: bool,
    background_gradient: bool,
    blend_mode: bool,
    box_shadow: bool,
    border_color: bool,
    border_width: bool,
    border_radii: bool,
    padding: bool,
    opacity: bool,
    scale: bool,
    focus_ring: bool,
    text_size: bool,
    text_weight: bool,
    text_color: bool,
    editor: bool,
}

#[derive(Clone, Default, PartialEq)]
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
            background_gradient: source
                .background_gradient
                .or(base.background_gradient)
                .or(defaults.background_gradient)
                .filter(|_| self.usage.background_gradient),
            blend_mode: source
                .blend_mode
                .or(base.blend_mode)
                .or(defaults.blend_mode)
                .filter(|_| self.usage.blend_mode),
            box_shadow: source
                .box_shadow
                .or(base.box_shadow)
                .or(defaults.box_shadow)
                .filter(|_| self.usage.box_shadow),
            border_color: source
                .border_color
                .or(base.border_color)
                .or(defaults.border_color)
                .filter(|_| self.usage.border_color),
            border_width: source
                .border_width
                .or(base.border_width)
                .or(defaults.border_width)
                .filter(|_| self.usage.border_width),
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
            scale: source
                .scale
                .or(base.scale)
                .or(defaults.scale)
                .filter(|_| self.usage.scale),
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
            text_weight: source
                .text_weight
                .or(base.text_weight)
                .or(defaults.text_weight)
                .filter(|_| self.usage.text_weight),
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
            background_gradient: sparse,
            blend_mode: sparse,
            box_shadow: sparse,
            border_color: sparse,
            border_width: sparse,
            border_radii: sparse,
            padding: sparse,
            opacity: sparse,
            scale: sparse,
            focus_ring: state.focused,
            text_size: text,
            text_weight: text || editor,
            text_color: text || editor,
            editor,
        };
        for local in self.local.active(state) {
            usage.background &= local.background.is_none();
            usage.background_gradient &= local.background_gradient.is_none();
            usage.blend_mode &= local.blend_mode.is_none();
            usage.box_shadow &= local.box_shadow.is_none();
            usage.border_color &= local.border_color.is_none();
            usage.border_width &= local.layout.border_width.is_none();
            usage.border_radii &= local.border_radii.is_none();
            usage.padding &= local.layout.padding.is_none();
            usage.opacity &= local.opacity.is_none();
            usage.scale &= local.scale.is_none();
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
            |group| group.values.clone(),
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
        let palette_changed =
            next_environment.dark != environment(current.mode, current.preferences).dark;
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
                    affected.extend(group.nodes.iter().map(|id| (*id, values.clone())));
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
                        .map_or_else(ResolvedTheme::default, |group| group.values.clone());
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
        if palette_changed {
            changed |= self.repaint_visible_placeholders();
        }
        self.visual.theme.mode = mode;
        if preferences != self.visual.theme.preferences {
            self.visual.theme.preferences = preferences;
            self.visual.theme.signals.publish(preferences)?;
        }
        Ok(changed)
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
