//! Maintains per-node style consumers and applies resolved style targets.

use super::{
    Consumer, Consumers, NodeStyles, PositionedFocusRing, ResolvedTheme, ThemeRole, ViewStyles,
};
use crate::ui::{
    NodeId, UiError, UiTree,
    commands::Work,
    motion::{StyleChange, StyleTarget, validate_transition_spec},
    pointer::Handler,
    text::TextAppearance,
};
use oxiview_style::{InteractionState, StateVariant, Style, motion::MotionSpec};
use std::collections::HashSet;

impl UiTree {
    pub(in crate::ui) fn install_node_styles(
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

    pub(in crate::ui) fn install_text_style(&mut self, id: NodeId) -> Result<(), UiError> {
        self.visual.theme.text_nodes.insert(id);
        self.refresh_resolved_style(
            id,
            StyleChange::Immediate,
            &mut |_, _, _| {},
            &mut Work::default(),
        )?;
        Ok(())
    }

    pub(in crate::ui) fn install_editor_style(&mut self, id: NodeId) -> Result<(), UiError> {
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

    pub(in crate::ui) fn set_local_style(
        &mut self,
        id: NodeId,
        style: Style,
        handler: &mut Handler<'_>,
        work: &mut Work,
    ) -> Result<bool, UiError> {
        self.assign_local_style(id, style, StyleChange::Immediate, handler, work)
    }

    pub(in crate::ui) fn transition_local_style(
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

    pub(super) fn refresh_resolved_style(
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
        if matches!(change, StyleChange::StateVariant(_))
            && let Some(styles) = self.visual.node_styles.get(id.slot)
        {
            if styles.state == state {
                return Ok(false);
            }
            if styles.state
                == (InteractionState {
                    group_hovered: styles.state.group_hovered,
                    ..state
                })
                && !self.uses_group_hover_style(styles)
            {
                // A future theme revision can introduce this selector. Move the
                // cache key without resolving or interrupting the current style.
                let consumer = styles.consumer.clone().map(|key| Consumer { state, ..key });
                let values = styles
                    .consumer
                    .as_ref()
                    .map_or_else(ResolvedTheme::default, |key| {
                        self.visual.theme.values_for(key)
                    });
                self.track_resolved_state(id, state, consumer, values);
                return Ok(false);
            }
            if !styles.painted {
                change = StyleChange::Immediate;
            }
        }
        let has_text = self.arena.texts.contains(id.slot);
        let has_editor = self.interaction.editors.contains(id.slot);
        let consumer = self
            .visual
            .node_styles
            .get(id.slot)
            .and_then(|styles| styles.consumer(state, has_text, has_editor));
        let values = consumer
            .as_ref()
            .map_or_else(ResolvedTheme::default, |key| {
                self.visual.theme.values_for(key)
            });
        if matches!(change, StyleChange::StateVariant(_)) {
            let linear = consumer.as_ref().is_some_and(|consumer| {
                consumer
                    .role
                    .uses_linear_palette(&self.visual.theme.theme, &self.visual.theme.fallback)
            });
            change = StyleChange::for_state(values.style.transition, linear);
        }
        let target = self.resolve_style_target(
            id,
            state,
            values.clone(),
            self.visual.theme.preferences.text_scale.unwrap_or(1.0),
        )?;
        self.prepare_display_suppression(id, target.style.layout.display, handler, work)?;
        let changed = self.change_style_target(id, target, change)?;
        self.sync_overlay_activations(handler, work)?;
        self.track_resolved_state(id, state, consumer, values);
        Ok(changed)
    }

    fn uses_group_hover_style(&self, styles: &NodeStyles) -> bool {
        let variant = StateVariant::GroupHovered;
        styles.local.variants[variant as usize].is_some()
            || styles.local.role.as_ref().is_some_and(|role| {
                let theme = &self.visual.theme;
                theme.theme.uses_state(&role.widget, variant)
                    || role
                        .base
                        .as_ref()
                        .is_some_and(|base| theme.theme.uses_state(base, variant))
                    || theme.fallback.uses_state(&role.widget, variant)
            })
    }

    fn track_resolved_state(
        &mut self,
        id: NodeId,
        state: InteractionState,
        consumer: Option<Consumer>,
        values: ResolvedTheme,
    ) {
        let Some(styles) = self.visual.node_styles.get_mut(id.slot) else {
            return;
        };
        styles.state = state;
        if styles.consumer == consumer {
            return;
        }
        if let Some(old) = std::mem::replace(&mut styles.consumer, consumer.clone()) {
            self.visual.theme.remove_consumer(id, &old);
        }
        if let Some(key) = consumer {
            self.visual
                .theme
                .consumers
                .entry(key)
                .or_insert_with(|| Consumers {
                    values,
                    nodes: HashSet::new(),
                })
                .nodes
                .insert(id);
        }
    }

    pub(in crate::ui) fn mark_interaction_style(&mut self, id: NodeId) -> Result<(), UiError> {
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
    pub(in crate::ui) fn sync_interaction_styles(
        &mut self,
        handler: &mut Handler<'_>,
        work: &mut Work,
    ) -> Result<bool, UiError> {
        self.sync_focus_path()?;
        self.refresh_group_topology()?;
        for _ in 0..self.visual.theme.pending.len() {
            let Some(id) = self.visual.theme.pending.pop_front() else {
                break;
            };
            if self.node(id).is_ok() && self.visual.node_styles.contains(id.slot) {
                if let Some(styles) = self.visual.node_styles.get_mut(id.slot) {
                    styles.pending = false;
                }
                self.refresh_resolved_style(id, StyleChange::StateVariant(None), handler, work)?;
            }
        }
        Ok(self.visual.theme.has_pending_styles())
    }

    pub(in crate::ui) fn untrack_node_styles(&mut self, id: NodeId) -> Result<(), UiError> {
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

    pub(in crate::ui) fn clear_theme_consumers(&mut self) {
        self.visual.theme.consumers.clear();
        self.visual.theme.text_nodes.clear();
        self.visual.theme.pending.clear();
    }

    pub(super) fn resolve_style_target(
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
            text.resolve_appearance(
                values.style.text_color,
                values.style.text_size,
                values.style.text_weight,
                scale,
            )
        });
        let editor = self.interaction.editors.get(id.slot).map(|editor| {
            editor.resolve_appearance(
                values.style.text_color,
                values.style.text_weight,
                values.editor,
            )
        });
        if text.is_some() {
            self.style_target_remeasures(id, text)?;
        }
        let ring = values
            .style
            .focus_ring
            .filter(|ring| {
                ring.width > 0.0
                    && (state.focused
                        || (state.focus_within && values.style.focus_ring_on_focus_within))
            })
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

    pub(in crate::ui) fn current_style_target(&self, id: NodeId) -> Result<StyleTarget, UiError> {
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

    pub(in crate::ui) fn apply_style_target(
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
            .zip(self.interaction.editors.get_mut(id.slot))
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
