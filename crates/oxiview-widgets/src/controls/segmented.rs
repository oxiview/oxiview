use super::{Handle, activating, face, label, px, semantic, toggle_value, value};
use oxiview_core::{
    Action, FocusPolicy, KeyBinding, KeyChord, Keymap, NodeId, TextStyle, TextSystem, UiError,
    UiTree, View, node,
};
use oxiview_platform::{KeyCode, KeyModifiers, LogicalKey};
use oxiview_style::{
    Edges, LayoutPatch, Length, Position, StylePatch,
    linear::{LinearMetrics, TypeRole},
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

const SEGMENT: &str = "segment";
const SELECTED_SEGMENT: &str = "segment-selected";

/// A two-option choice with one tab stop and arrow-key traversal.
#[derive(Clone, Default)]
pub struct Segmented {
    group: Handle,
    segments: [Handle; 2],
    indicators: [Handle; 2],
    selected: Rc<Cell<usize>>,
}

impl Segmented {
    /// Returns the mounted identity for option zero or one.
    pub fn node(&self, index: usize) -> Option<NodeId> {
        self.segments.get(index)?.node()
    }

    /// Builds a choice whose application updates the selected option.
    pub fn view(
        &self,
        system: Rc<RefCell<TextSystem>>,
        name: &str,
        options: [&str; 2],
        typography: TextStyle,
        callback: impl Fn(usize) + 'static,
    ) -> Result<View, UiError> {
        const INACTIVE: &str = "oxiview.segment.other";
        let choose = Rc::new(callback);
        let keymap = Keymap::new([KeyCode::ArrowLeft, KeyCode::ArrowRight].map(|key| {
            KeyBinding::new(
                INACTIVE,
                [KeyChord::logical(
                    LogicalKey::Named(key),
                    KeyModifiers::default(),
                )],
            )
        }))
        .map_err(|error| UiError::View(error.to_string()))?;
        let selected = self.selected.get();
        let mut group = node()
            .theme_type("segments")
            .style_patch(StylePatch {
                layout: LayoutPatch {
                    border_width: Some(LinearMetrics::BORDER_WIDTH),
                    padding: Some(Edges::all(px(2.))),
                    column_gap: Some(px(2.)),
                    flex_shrink: Some(0.),
                    ..Default::default()
                },
                ..Default::default()
            })
            .semantics(semantic("radiogroup", name, ""));
        for (index, option) in options.into_iter().enumerate() {
            let press = choose.clone();
            let arrow = choose.clone();

            let selected = index == selected;
            let face = face(
                SEGMENT,
                if selected {
                    FocusPolicy::Tab
                } else {
                    FocusPolicy::Programmatic
                },
                LinearMetrics::COMPACT_ROW_MIN,
                LinearMetrics::SPACE_3,
                0.,
            );
            let face = if selected {
                face.theme_variant(SEGMENT, SELECTED_SEGMENT)
            } else {
                face
            };
            let segment = activating(face, option, move || press(index))
                .semantics(semantic("radio", option, toggle_value(selected)))
                .on_action(
                    Action::new(INACTIVE, "Select the other option"),
                    move |_, _, _| arrow(1 - index),
                )
                .keymap(keymap.clone())
                .child(label(
                    system.clone(),
                    option,
                    typography.clone(),
                    TypeRole::LabelLg,
                    "segment-label",
                ))
                .child(self.indicators[index].mount(indicator(selected)));
            group = group.child(self.segments[index].mount(segment));
        }
        Ok(self.group.mount(group))
    }

    /// Updates availability of both options.
    pub fn set_enabled(&self, tree: &mut UiTree, enabled: bool) -> Result<(), UiError> {
        if let Some(id) = self.group.node() {
            tree.set_disabled(id, !enabled)?;
        }
        Ok(())
    }

    /// Applies an option change and moves focus within the group if it owns focus.
    pub fn set_selected(&self, tree: &mut UiTree, index: usize) -> Result<(), UiError> {
        let old = self.selected.get();
        if old == index || index >= self.segments.len() {
            return Ok(());
        }
        let transfer = self
            .node(old)
            .is_some_and(|old| tree.focused_node() == Some(old));
        for option in 0..self.segments.len() {
            if let Some(id) = self.node(option) {
                let selected = option == index;
                if selected {
                    tree.set_theme_variant(id, SEGMENT, SELECTED_SEGMENT)?;
                } else {
                    tree.set_theme_type(id, SEGMENT)?;
                }
                if let Some(indicator) = self.indicators[option].node() {
                    tree.set_theme_type(indicator, indicator_type(selected))?;
                }
                tree.set_focus_policy(
                    id,
                    if selected {
                        FocusPolicy::Tab
                    } else {
                        FocusPolicy::Programmatic
                    },
                )?;
                value(tree, id, toggle_value(selected))?;
            }
        }
        if transfer && let Some(id) = self.node(index) {
            tree.focus(id)?;
        }
        self.selected.set(index);
        Ok(())
    }
}

fn indicator_type(selected: bool) -> &'static str {
    if selected {
        "segment-indicator"
    } else {
        "segment-indicator-hidden"
    }
}

fn indicator(selected: bool) -> View {
    node()
        .theme_type(indicator_type(selected))
        .style_patch(StylePatch {
            hit_test: Some(false),
            layout: LayoutPatch {
                position: Some(Position::Absolute),
                width: Some(px(LinearMetrics::SELECTION_INDICATOR_WIDTH)),
                inset: Some(Edges {
                    left: px(LinearMetrics::SPACE_1),
                    top: px(LinearMetrics::SPACE_2),
                    bottom: px(LinearMetrics::SPACE_2),
                    right: Length::Auto,
                }),
                ..Default::default()
            },
            ..Default::default()
        })
}
