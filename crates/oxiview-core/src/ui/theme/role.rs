//! Theme role selection and style bindings for retained views.

use super::{
    NodeId, NodeStyles, Rc, StyleChange, Theme, ThemeRole, UiError, UiTree, ViewStyles, Work,
};
use crate::ui::{UiCommandSender, UiCommands, commands::Command};

impl ThemeRole {
    pub(super) fn validate(widget: &str, base: Option<&str>) -> Result<(), UiError> {
        for name in [Some(widget), base].into_iter().flatten() {
            if !Theme::is_valid_widget_type(name) {
                return Err(UiError::Style(format!("invalid widget type {name:?}")));
            }
        }
        Ok(())
    }
}

impl UiTree {
    /// Selects another theme widget type for a live node and resolves its current state.
    ///
    /// Local declarations retain precedence. A node without theme declarations keeps
    /// its existing style as a complete local declaration. Returns whether visual
    /// work changed.
    pub fn set_theme_type(&mut self, id: NodeId, widget: &str) -> Result<bool, UiError> {
        self.assign_theme_role(id, widget, None)
    }

    /// Selects a variant role for a live node and resolves its current interaction state.
    ///
    /// The application's variant rules take precedence over its base rules, followed by
    /// the fallback theme's variant rules. Local declarations retain precedence. Use
    /// [Self::set_theme_type] to return to a single role. Returns whether visual work changed.
    pub fn set_theme_variant(
        &mut self,
        id: NodeId,
        base: &str,
        variant: &str,
    ) -> Result<bool, UiError> {
        self.assign_theme_role(id, variant, Some(base))
    }

    fn assign_theme_role(
        &mut self,
        id: NodeId,
        widget: &str,
        base: Option<&str>,
    ) -> Result<bool, UiError> {
        let previous_cursor = self.node(id)?.style.cursor;
        ThemeRole::validate(widget, base)?;
        if self
            .visual
            .node_styles
            .get(id.slot)
            .and_then(|styles| styles.local.role.as_ref())
            .is_some_and(|role| role.widget.as_ref() == widget && role.base.as_deref() == base)
        {
            return Ok(false);
        }

        let role = ThemeRole {
            widget: Rc::from(widget),
            base: base.map(Rc::from),
        };
        let previous = if self.visual.node_styles.contains(id.slot) {
            self.visual.node_styles.get_mut(id.slot).map(|styles| {
                let previous = styles.local.role.replace(role);
                (previous, std::mem::replace(&mut styles.tracks_state, true))
            })
        } else {
            let fallback = self.node(id)?.style.clone();
            let complete = self
                .style_transition_target(id)
                .cloned()
                .unwrap_or(fallback);
            let painted = self.node(id)?.painting.is_some();
            self.visual.node_styles.insert(
                id.slot,
                NodeStyles {
                    local: ViewStyles {
                        role: Some(role),
                        ..ViewStyles::default()
                    },
                    complete: Some(Box::new(complete)),
                    tracks_state: true,
                    painted,
                    ..NodeStyles::default()
                },
            );
            None
        };

        let result = self.refresh_resolved_style(
            id,
            StyleChange::Immediate,
            &mut |_, _, _| {},
            &mut Work::default(),
        );
        if result.is_err() {
            match previous {
                Some((role, tracks_state)) => {
                    if let Some(styles) = self.visual.node_styles.get_mut(id.slot) {
                        styles.local.role = role;
                        styles.tracks_state = tracks_state;
                    }
                }
                None => {
                    self.visual.node_styles.remove(id.slot);
                }
            }
        } else if self.node(id)?.style.cursor != previous_cursor {
            self.publish_pointer_cursor();
        }
        result
    }
}

impl UiCommands {
    /// Queues selection of another theme widget type for a live node.
    pub fn set_theme_type(&mut self, id: NodeId, widget: impl Into<String>) {
        let widget = widget.into();
        self.push(Command::Mutation(
            id,
            Box::new(move |tree, _, _| tree.set_theme_type(id, &widget).map(|_| ())),
        ));
    }

    /// Queues selection of a variant theme role with base role fallback for a live node.
    pub fn set_theme_variant(
        &mut self,
        id: NodeId,
        base: impl Into<String>,
        variant: impl Into<String>,
    ) {
        let base = base.into();
        let variant = variant.into();
        self.push(Command::Mutation(
            id,
            Box::new(move |tree, _, _| tree.set_theme_variant(id, &base, &variant).map(|_| ())),
        ));
    }
}

impl UiCommandSender {
    /// Queues selection of another theme widget type for a live node.
    pub fn set_theme_type(&self, node: NodeId, widget: impl Into<String>) -> Result<(), UiError> {
        let widget = widget.into();
        self.mutate(
            node,
            Box::new(move |tree, _, _| tree.set_theme_type(node, &widget).map(|_| ())),
        )
    }

    /// Queues selection of a variant theme role with base role fallback for a live node.
    pub fn set_theme_variant(
        &self,
        node: NodeId,
        base: impl Into<String>,
        variant: impl Into<String>,
    ) -> Result<(), UiError> {
        let base = base.into();
        let variant = variant.into();
        self.mutate(
            node,
            Box::new(move |tree, _, _| tree.set_theme_variant(node, &base, &variant).map(|_| ())),
        )
    }
}
