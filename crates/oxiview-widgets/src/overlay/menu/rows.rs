//! Menu items, keyboard hints, and the committed selection mark.

use crate::{Icon, IconName, IconTone, keycap};
use oxiview_core::{NodeId, NodeSemantics, SemanticRole, UiError, UiTree, View, node, text};
use oxiview_style::{Alignment, Edges, LayoutPatch, Length::Points, StylePatch, linear::TypeRole};

pub(in crate::overlay) enum Row {
    Separator,
    Item {
        label: String,
        icon: Option<IconName>,
        shortcut: Option<String>,
        disabled: bool,
        destructive: bool,
    },
}

impl Row {
    pub(in crate::overlay) fn item(
        label: String,
        icon: Option<IconName>,
        shortcut: Option<String>,
        disabled: bool,
    ) -> Self {
        Self::Item {
            label,
            icon,
            shortcut,
            disabled,
            destructive: false,
        }
    }

    pub(in crate::overlay) fn destructive(mut self, danger: bool) -> Self {
        if let Self::Item { destructive, .. } = &mut self {
            *destructive = danger;
        }
        self
    }

    pub(super) fn enabled(&self) -> bool {
        matches!(
            self,
            Self::Item {
                disabled: false,
                ..
            }
        )
    }

    pub(super) fn label(&self) -> Option<&str> {
        match self {
            Self::Separator => None,
            Self::Item { label, .. } => Some(label),
        }
    }

    pub(super) fn view(&self, selected: Option<bool>) -> View {
        let Self::Item {
            label,
            icon,
            shortcut,
            disabled,
            destructive,
        } = self
        else {
            return divider();
        };
        let role = if selected.is_some() {
            SemanticRole::OptionItem
        } else {
            SemanticRole::MenuItem
        };
        let mut semantics = NodeSemantics::new(role, label);
        semantics.selected = selected;
        let mut face = node()
            .theme_type(theme(selected == Some(true)))
            .semantics(semantics)
            .disabled(*disabled)
            .style_patch(StylePatch {
                layout: LayoutPatch {
                    align_items: Some(Alignment::Center),
                    height: Some(Points(30.)),
                    flex_shrink: Some(0.),
                    column_gap: Some(Points(8.)),
                    padding: Some(Edges {
                        left: Points(8.),
                        right: Points(8.),
                        ..Edges::all(Points(0.))
                    }),
                    ..Default::default()
                },
                ..Default::default()
            });
        if let Some(name) = icon {
            face = face.child(Icon::new(*name).size(14.).view());
        }
        let typography = crate::overlay::typography(TypeRole::LabelLg);
        let label = text(label, typography)
            .ellipsis()
            .center_single_line_ink()
            .theme_type(if *destructive {
                "overlay-danger"
            } else {
                "overlay-label"
            })
            .style_patch(StylePatch {
                hit_test: Some(false),
                layout: LayoutPatch {
                    min_width: Some(Points(0.)),
                    flex_grow: Some(1.),
                    ..Default::default()
                },
                ..Default::default()
            });
        face = face.child(label);
        if let Some(shortcut) = shortcut {
            face = face.child(keycap(shortcut));
        }
        if let Some(checked) = selected {
            // Each option owns its final check node so external Signal changes can move it in place.
            face = face.child(
                Icon::new(IconName::Check)
                    .size(14.)
                    .tone(IconTone::Accent)
                    .view()
                    .on_setup(move |tree, mark| tree.set_visible(mark, checked)),
            );
        }
        face
    }
}

fn theme(selected: bool) -> &'static str {
    if selected {
        "overlay-option-selected"
    } else {
        "overlay-row"
    }
}

pub(super) fn set_selected(tree: &mut UiTree, row: NodeId, selected: bool) -> Result<(), UiError> {
    if let Some(mut semantics) = tree
        .semantics(row)?
        .filter(|s| s.selected.is_some_and(|old| old != selected))
        .cloned()
    {
        semantics.selected = Some(selected);
        tree.set_semantics(row, Some(semantics))?;
        tree.set_theme_type(row, theme(selected))?;
        if let Some(&mark) = tree.children(row)?.last() {
            tree.set_visible(mark, selected)?;
        }
    }
    Ok(())
}

fn divider() -> View {
    node()
        .theme_type("overlay-divider")
        .semantics(NodeSemantics::new(
            SemanticRole::Custom("separator".into()),
            "",
        ))
        .style_patch(StylePatch {
            hit_test: Some(false),
            layout: LayoutPatch {
                height: Some(Points(1.)),
                flex_shrink: Some(0.),
                margin: Some(Edges {
                    top: Points(3.),
                    bottom: Points(3.),
                    ..Edges::all(Points(4.))
                }),
                ..Default::default()
            },
            ..Default::default()
        })
}
