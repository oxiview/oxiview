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
    dark: Signal<bool>,
    appearance: Signal<Option<SystemAppearance>>,
    accent_color: Signal<Option<Color>>,
    increased_contrast: Signal<Option<bool>>,
    reduced_motion: Signal<Option<bool>>,
    text_scale: Signal<Option<f64>>,
}

impl PreferenceSignals {
    /// Reads and tracks whether the window's effective palette is dark.
    pub fn is_dark(self) -> Result<bool, ReactiveError> {
        self.dark.get()
    }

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

    fn publish(
        self,
        preferences: SystemPreferences,
        next_environment: ThemeEnvironment,
    ) -> Result<(), UiError> {
        batch(|| {
            self.dark.set_if_changed(next_environment.dark)?;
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
    pub(super) variants: [Option<Box<StylePatch>>; StateVariant::PRIORITY.len()],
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

    fn active(
        &self,
        state: InteractionState,
    ) -> impl Iterator<Item = (Option<StateVariant>, &StylePatch)> {
        self.base
            .as_deref()
            .map(|patch| (None, patch))
            .into_iter()
            .chain(
                StateVariant::PRIORITY
                    .into_iter()
                    .filter_map(move |variant| {
                        if variant.applies(state) {
                            self.variants[variant as usize]
                                .as_deref()
                                .map(|patch| (Some(variant), patch))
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

impl NodeStyles {
    pub(super) fn role_name(&self) -> Option<&str> {
        self.local.role.as_ref().map(|role| role.widget.as_ref())
    }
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
    cursor: bool,
    background: bool,
    background_gradient: bool,
    blur: bool,
    backdrop_blur: bool,
    blend_mode: bool,
    box_shadow: bool,
    border_color: bool,
    border_gradient: bool,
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
        macro_rules! property {
            ($field:ident) => {
                source
                    .$field
                    .or(base.$field)
                    .or(defaults.$field)
                    .filter(|_| self.usage.$field)
            };
        }
        let ring_source = [
            (&source, offset),
            (&base, base_offset),
            (&defaults, default_offset),
        ]
        .into_iter()
        .find(|(style, _)| self.usage.focus_ring && style.focus_ring.is_some());
        let ring_offset = ring_source.map_or(0.0, |(_, offset)| offset);
        let focus_ring_on_focus_within =
            ring_source.is_some_and(|(style, _)| style.focus_ring_on_focus_within);
        let style = ThemeStyle {
            transition: source
                .transition
                .or(base.transition)
                .or(defaults.transition),
            cursor: property!(cursor),
            background: property!(background),
            background_gradient: property!(background_gradient),
            blur: property!(blur),
            backdrop_blur: property!(backdrop_blur),
            blend_mode: property!(blend_mode),
            box_shadow: property!(box_shadow),
            border_color: property!(border_color),
            border_gradient: property!(border_gradient),
            border_width: property!(border_width),
            border_radii: property!(border_radii),
            padding: property!(padding),
            scale: property!(scale),
            opacity: property!(opacity),
            focus_ring: property!(focus_ring),
            focus_ring_on_focus_within,
            text_size: property!(text_size),
            text_weight: property!(text_weight),
            text_color: property!(text_color),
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
            cursor: sparse,
            background: sparse,
            background_gradient: sparse,
            blur: sparse,
            backdrop_blur: sparse,
            blend_mode: sparse,
            box_shadow: sparse,
            border_color: sparse,
            border_gradient: sparse,
            border_width: sparse,
            border_radii: sparse,
            padding: sparse,
            opacity: sparse,
            scale: sparse,
            focus_ring: state.focused || state.focus_within,
            text_size: text,
            text_weight: text || editor,
            text_color: text || editor,
            editor,
        };
        for (_, local) in self.local.active(state) {
            usage.cursor &= local.cursor.is_none();
            usage.background &= local.background.is_none();
            usage.background_gradient &= local.background_gradient.is_none();
            usage.blur &= local.blur.is_none();
            usage.backdrop_blur &= local.backdrop_blur.is_none();
            usage.blend_mode &= local.blend_mode.is_none();
            usage.box_shadow &= local.box_shadow.is_none();
            usage.border_color &= local.border_color.is_none();
            usage.border_gradient &= local.border_gradient.is_none();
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
        for (variant, local) in self.local.active(state) {
            local.apply_to(&mut style);
            if let Some(ring) = local.focus_ring {
                theme.style.focus_ring = Some(ring);
                theme.style.focus_ring_on_focus_within = variant == Some(StateVariant::FocusWithin);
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
    reduced_transparency: bool,
    signals: PreferenceSignals,
    consumers: HashMap<Consumer, Consumers>,
    text_nodes: HashSet<NodeId>,
    pending: VecDeque<NodeId>,
    pub(super) focus_path_dirty: bool,
    pub(super) group_topology_pending: bool,
}

impl ThemeState {
    pub(super) fn new() -> Result<Self, ReactiveError> {
        Ok(Self {
            theme: Theme::default(),
            fallback: Theme::default(),
            mode: AppearanceMode::default(),
            preferences: SystemPreferences::default(),
            reduced_transparency: false,
            signals: PreferenceSignals {
                dark: signal(false)?,
                appearance: signal(None)?,
                accent_color: signal(None)?,
                increased_contrast: signal(None)?,
                reduced_motion: signal(None)?,
                text_scale: signal(None)?,
            },
            consumers: HashMap::new(),
            text_nodes: HashSet::new(),
            pending: VecDeque::new(),
            focus_path_dirty: false,
            group_topology_pending: false,
        })
    }

    pub(super) fn has_pending_styles(&self) -> bool {
        self.focus_path_dirty || self.group_topology_pending || !self.pending.is_empty()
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
    /// Selects an opaque surface beneath frosted panel tints on this window.
    /// Hosts with a dedicated system Reduce Transparency signal can forward it here.
    /// Increased system contrast also selects this treatment. The tint and group opacity still
    /// apply over the opaque surface. Returns whether painting changed.
    ///
    /// # Errors
    /// Returns [`UiError::Closed`] after this tree has closed.
    pub fn set_reduced_transparency(&mut self, reduced: bool) -> Result<bool, UiError> {
        if self.arena.closed {
            return Err(UiError::Closed);
        }
        let previous = self.backdrop_surface();
        self.visual.theme.reduced_transparency = reduced;
        Ok(previous != self.backdrop_surface() && self.repaint_backdrops())
    }

    pub(super) fn overlay_surface(&self) -> Color {
        if environment(self.visual.theme.mode, self.visual.theme.preferences).dark {
            Color::from_rgba8(0x22, 0x25, 0x2e, 0xf2)
        } else {
            Color::from_rgba8(255, 255, 255, 0xed)
        }
    }

    pub(super) fn backdrop_surface(&self) -> Option<Color> {
        (self.visual.theme.reduced_transparency
            || self.visual.theme.preferences.increased_contrast == Some(true))
        .then(|| self.linear_palette().elevated)
    }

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

    /// Returns the window's installed fallback rules.
    pub fn theme_fallback(&self) -> &Theme {
        &self.visual.theme.fallback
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
        let previous_backdrop = self.backdrop_surface();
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
        let mut cursor_changed = false;
        for (id, target) in updates {
            cursor_changed |= self.node(id)?.style.cursor != target.style.cursor;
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
        if palette_changed || preferences != self.visual.theme.preferences {
            self.visual.theme.preferences = preferences;
            self.visual
                .theme
                .signals
                .publish(preferences, next_environment)?;
        }
        if previous_backdrop != self.backdrop_surface()
            || (palette_changed && self.visual.underlay.is_some())
        {
            changed |= self.repaint_backdrops();
        }
        if cursor_changed {
            self.publish_pointer_cursor();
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
