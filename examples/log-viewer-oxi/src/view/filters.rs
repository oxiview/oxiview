//! The severity controls keep their category colors when the window changes appearance.

use super::{Intent, Ui, bar, fill, pad, px, surface, typeface};
use crate::model::Severity;
use oxiview_base::CornerRadii;
use oxiview_core::{UiTree, View, node};
use oxiview_style::{
    FlexDirection, FlexWrap, LayoutPatch, Length, Style, StylePatch, linear::TypeRole,
};
use oxiview_widgets::controls::ToggleKind;
use oxiview_window::Error;

impl Ui {
    pub(crate) fn set_levels(&self, tree: &mut UiTree, levels: [bool; 5]) -> Result<(), Error> {
        for (level, checked) in Severity::ALL.into_iter().zip(levels) {
            let index = level as usize;
            self.severity[index].set_checked(tree, checked)?;
            let variant = if checked {
                "filter-chip-dot-selected"
            } else {
                "filter-chip-dot"
            };
            tree.set_theme_variant(self.severity_marks[index].get()?, mark_role(level), variant)?;
        }
        Ok(())
    }
}

pub(super) fn filters(ui: &Ui, mode: View) -> View {
    let queue = ui.intents.clone();
    let follow = ui.follow.view(
        "Follow",
        typeface(TypeRole::LabelLg),
        ToggleKind::Switch,
        false,
        move |checked| queue.push(Intent::Follow(checked)),
    );
    let mut filter_bar = bar(44.);
    filter_bar.layout.height = Length::Auto;
    filter_bar.layout.min_height = px(44.);
    filter_bar.layout.padding = pad(12., 5.);
    filter_bar.layout.column_gap = px(4.);
    filter_bar.layout.border_width.bottom = 1.;
    filter_bar.layout.flex_wrap = FlexWrap::Wrap;
    filter_bar.layout.row_gap = px(5.);
    surface(filter_bar, "log-ruled-bar")
        .children(Severity::ALL.map(|level| severity_chip(ui, level)))
        .child(node().style(Style {
            layout: fill(),
            hit_test: false,
            ..Default::default()
        }))
        .child(mode)
        .child(follow)
}

fn severity_chip(ui: &Ui, level: Severity) -> View {
    let index = level as usize;
    let queue = ui.intents.clone();
    // A themed marker follows the window palette while the chip keeps its identity and focus.
    let mark = node()
        .theme_variant(mark_role(level), "filter-chip-dot-selected")
        .style_patch(StylePatch {
            hit_test: Some(false),
            border_radii: Some(CornerRadii::uniform(3.)),
            layout: LayoutPatch {
                width: Some(px(6.)),
                height: Some(px(6.)),
                flex_shrink: Some(0.),
                ..Default::default()
            },
            ..Default::default()
        });
    ui.severity[index]
        .view(
            level.label(),
            typeface(TypeRole::LabelSm),
            None,
            true,
            move |checked| queue.push(Intent::Severity(level, checked)),
        )
        .style_patch(StylePatch {
            layout: LayoutPatch {
                flex_direction: Some(FlexDirection::RowReverse),
                height: Some(px(24.)),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(ui.severity_marks[index].mount(mark))
}

fn mark_role(level: Severity) -> &'static str {
    match level {
        Severity::Trace => "log-trace-mark",
        Severity::Debug => "log-debug-mark",
        Severity::Info => "log-info-mark",
        Severity::Warn => "log-warn-mark",
        Severity::Error => "log-error-mark",
    }
}
