//! Linear Precision window chrome, typography, and layout shared by the lab pages.

use crate::{
    Result,
    app::{Action, Mode},
};
use oxiview::{
    Button, NodeId, SegmentOption, Segmented, Signal, Toggle, ToggleKind, UiTree, View, node,
    style::{Alignment, Edges, LayoutPatch, Length, Position, Style, StylePatch, linear::TypeRole},
    text,
    text::{TextStyle, linear_text_style},
};
use std::{cell::Cell, rc::Rc};

pub(crate) type Actions = Rc<Cell<Option<Action>>>;
pub(crate) use Length::Points as px;

pub(crate) fn typeface(role: TypeRole) -> TextStyle {
    let mut style = linear_text_style(role, TextStyle::default().color);
    style.family = Some("Noto Sans".into());
    style
}

pub(crate) fn label(value: &str, role: TypeRole, theme: &str) -> View {
    text(value, typeface(role)).theme_type(theme)
}

pub(crate) fn fill(top: f64, side: f64, bottom: f64) -> Style {
    let mut style = Style::default();
    style.layout.position = Position::Absolute;
    style.layout.inset = Edges {
        top: px(top),
        left: px(side),
        right: px(side),
        bottom: px(bottom),
    };
    style
}
pub(crate) fn placed(left: f64, top: f64) -> Style {
    let mut style = Style::default();
    style.layout.position = Position::Absolute;
    style.layout.inset.left = px(left);
    style.layout.inset.top = px(top);
    style
}
pub(crate) fn row(gap: f64) -> Style {
    let mut style = Style::default();
    style.layout.align_items = Alignment::Center;
    style.layout.column_gap = px(gap);
    style
}
pub(crate) fn surface(role: &str, style: Style) -> View {
    node().theme_type(role).style_patch(StylePatch {
        layout: style.layout.into(),
        border_radii: Some(style.border_radii),
        backdrop_blur: Some(style.backdrop_blur),
        z_index: Some(style.z_index),
        ..Default::default()
    })
}
pub(crate) fn spacer() -> View {
    let mut style = Style::default();
    style.layout.flex_grow = 1.;
    node().style(style)
}
pub(crate) fn button(name: &str, action: Action, actions: &Actions) -> View {
    let actions = actions.clone();
    Button::default().view(name, typeface(TypeRole::LabelLg), move || {
        actions.set(Some(action));
    })
}

pub(crate) struct Chrome {
    pub telemetry: NodeId,
    pub appearance: Toggle,
    pub reduced: Toggle,
}
impl Chrome {
    pub(crate) fn mount(
        tree: &mut UiTree,
        selection: Signal<Mode>,
        actions: &Actions,
    ) -> Result<Self> {
        let mut style = fill(0., 0., 0.);
        style.layout.height = px(100.);
        style.layout.inset.bottom = Length::Auto;
        style.layout.border_width.bottom = 1.;
        style.z_index = Some(2);
        let header = tree.mount(tree.root(), surface("lab-shell", style))?;
        let line = |y| {
            let mut style = row(16.);
            style.layout.position = Position::Absolute;
            style.layout.inset = Edges {
                left: px(24.),
                right: px(24.),
                top: px(y),
                bottom: Length::Auto,
            };
            node().style(style)
        };
        let appearance = Toggle::default();
        let reduced = Toggle::default();
        let switch = |handle: &Toggle, name, action| {
            let pending = actions.clone();
            handle.view(
                name,
                typeface(TypeRole::LabelLg),
                ToggleKind::Switch,
                false,
                move |_| pending.set(Some(action)),
            )
        };
        tree.mount(
            header,
            line(8.).repaint_boundary().children([
                label("Compositing Lab", TypeRole::HeadlineLg, "lab-title"),
                spacer(),
                switch(&appearance, "Dark appearance", Action::Appearance),
                switch(&reduced, "Reduce motion", Action::Reduce),
            ]),
        )?;
        let segments = Segmented::from_options(
            selection,
            vec![
                SegmentOption::new(Mode::Viewport, "3D viewport"),
                SegmentOption::new(Mode::Game, "Game mode"),
                SegmentOption::new(Mode::Video, "Video panel"),
            ],
        )
        .selection_view("Compositing mode", typeface(TypeRole::LabelLg))?
        .style_patch(StylePatch {
            layout: LayoutPatch {
                width: Some(px(350.)),
                ..Default::default()
            },
            ..Default::default()
        });
        let bar = tree.mount(
            header,
            line(55.).child(segments.repaint_boundary()).child(spacer()),
        )?;
        let telemetry = tree.mount(bar, label("", TypeRole::TabularSm, "lab-detail"))?;
        Ok(Self {
            telemetry,
            appearance,
            reduced,
        })
    }
}
