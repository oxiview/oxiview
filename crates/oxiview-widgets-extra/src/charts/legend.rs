//! Retained series visibility controls.

use crate::{SeriesPalette, canvas::ui, theme};
use oxiview_base::{Point, Size};
use oxiview_core::{Action, FocusPolicy, NodeSemantics, SemanticRole, View, keyed_for, node};
use oxiview_reactive::Signal;
use oxiview_style::{
    Alignment, AppearanceMode, Edges, FlexWrap, Length, StateVariant, Style, StylePatch,
    linear::TypeRole,
};
use std::collections::BTreeSet;

pub(super) type Hidden = Signal<BTreeSet<String>>;
pub(super) type Appearance = Option<Signal<AppearanceMode>>;
/// Label, stable visibility key and categorical color of a legend entry.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct LegendItem {
    /// Stable visibility key.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Categorical palette index.
    pub color_slot: usize,
}
impl LegendItem {
    /// Creates a labeled entry for a series.
    pub fn new(id: impl Into<String>, name: impl Into<String>, color_slot: usize) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            color_slot,
        }
    }
}
/// Wrapping row of keyboard-accessible series visibility pills.
#[derive(Clone, Debug)]
#[must_use]
pub struct ChartLegend {
    items: Vec<LegendItem>,
    hidden: Hidden,
    appearance: Appearance,
}
impl ChartLegend {
    /// Links the pills to the shared set of hidden series identifiers.
    pub fn new(items: Vec<LegendItem>, hidden: Signal<BTreeSet<String>>) -> Self {
        Self {
            items,
            hidden,
            appearance: None,
        }
    }
    /// Tracks window appearance for categorical ink.
    #[must_use = "use the configured builder"]
    pub fn appearance(mut self, value: Signal<AppearanceMode>) -> Self {
        self.appearance = Some(value);
        self
    }

    /// Builds the retained legend.
    #[must_use = "mount the returned view"]
    pub fn view(self) -> View {
        row().children(
            self.items
                .into_iter()
                .map(|item| pill(item, self.hidden, self.appearance)),
        )
    }
}
fn row_style() -> Style {
    let mut s = Style::default();
    s.layout.flex_wrap = FlexWrap::Wrap;
    s.layout.column_gap = Length::Points(4.);
    s.layout.row_gap = Length::Points(4.);
    s
}
fn row() -> View {
    node()
        .style(row_style())
        .on_setup(|t, _| theme::install_theme(t).map(|_| ()))
}
pub(super) fn live(items: Signal<Vec<LegendItem>>, hidden: Hidden, appearance: Appearance) -> View {
    keyed_for(items, Clone::clone, move |item| {
        Ok(pill(
            item.get()
                .map_err(|e| crate::Error::from(e).into_ui_error())?,
            hidden,
            appearance,
        ))
    })
    .style(row_style())
}
pub(super) fn swatch(slot: usize, appearance: Appearance) -> View {
    let mut style = Style::default();
    style.layout.width = Length::Points(12.);
    style.layout.height = Length::Points(12.);
    style.hit_test = false;
    ui::scene(node().style(style), appearance, move |size: Size, p| {
        Ok(vec![super::plot::dot(
            Point::new(size.width() * 0.5, size.height() * 0.5),
            4.,
            SeriesPalette::for_palette(p).color(slot),
        )])
    })
}
fn pill(item: LegendItem, hidden: Hidden, appearance: Appearance) -> View {
    let id = item.id.clone();
    let key = id.clone();
    let name = item.name.clone();
    pill_face()
        .style_patch(StylePatch {
            opacity: Some(0.5),
            ..Default::default()
        })
        .style_variant(
            StateVariant::Selected,
            StylePatch {
                opacity: Some(1.),
                ..Default::default()
            },
        )
        .on_action(Action::new("toggle", "Toggle series"), move |_, _, _| {
            let _ = hidden.update(|set| {
                if !set.remove(&key) {
                    set.insert(key.clone());
                }
            });
        })
        .activate_with("toggle")
        .bind_semantics(move || {
            Ok(Some(
                NodeSemantics::new(SemanticRole::Button, &name)
                    .with_selected(!hidden.with(|s| s.contains(&id))?),
            ))
        })
        .child(swatch(item.color_slot, appearance))
        .child(ui::label(item.name, TypeRole::LabelSm, "extra-text"))
}

pub(super) fn pill_face() -> View {
    let mut style = Style::default();
    style.layout.align_items = Alignment::Center;
    style.layout.column_gap = Length::Points(4.);
    style.layout.padding = Edges::all(Length::Points(4.));
    style.layout.border_width = Edges::all(1.);
    node()
        .style_patch(StylePatch {
            cursor: Some(Some(oxiview_style::PointerCursor::Hand)),
            ..ui::layout_patch(style)
        })
        .theme_type("extra-pill")
        .focusable(FocusPolicy::Tab)
}
