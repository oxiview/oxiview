use super::{
    NodeId, NodeStyles, Rc, StyleChange, Theme, ThemeRole, UiError, UiTree, ViewStyles, Work,
};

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
        let node = self.node(id)?;
        ThemeRole::validate(widget, base)?;
        if node
            .theme
            .as_ref()
            .and_then(|styles| styles.local.role.as_ref())
            .is_some_and(|role| role.widget.as_ref() == widget && role.base.as_deref() == base)
        {
            return Ok(false);
        }

        let role = ThemeRole {
            widget: Rc::from(widget),
            base: base.map(Rc::from),
        };
        let previous = if node.theme.is_some() {
            self.node_mut(id)?.theme.as_mut().map(|styles| {
                let previous = styles.local.role.replace(role);
                (previous, std::mem::replace(&mut styles.tracks_state, true))
            })
        } else {
            let complete = self
                .style_transition_target(id)
                .unwrap_or(&node.style)
                .clone();
            let painted = node.painting.is_some();
            self.node_mut(id)?.theme = Some(Box::new(NodeStyles {
                local: ViewStyles {
                    role: Some(role),
                    ..ViewStyles::default()
                },
                complete: Some(Box::new(complete)),
                tracks_state: true,
                painted,
                ..NodeStyles::default()
            }));
            None
        };

        let result = self.refresh_resolved_style(
            id,
            StyleChange::Immediate,
            &mut |_, _, _| {},
            &mut Work::default(),
        );
        if result.is_err() {
            let styles = &mut self.node_mut(id)?.theme;
            match previous {
                Some((role, tracks_state)) => {
                    if let Some(styles) = styles {
                        styles.local.role = role;
                        styles.tracks_state = tracks_state;
                    }
                }
                None => *styles = None,
            }
        }
        result
    }
}
