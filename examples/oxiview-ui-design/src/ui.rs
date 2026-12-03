//! Shared layout, typography and activation recipes for the native portal.
use oxiview::input::{Action, FocusPolicy, NodeSemantics, SemanticRole};
pub(crate) use oxiview::style::linear::{LinearPalette, TypeRole};
use oxiview::style::{Alignment, Edges, FlexDirection, FlexWrap, LayoutPatch, Length, StylePatch};
use oxiview::text::{TextStyle, linear_text_style};
use oxiview::{
    Button, PointerCursor, ReactiveError, Signal, UiError, View, component, effect, node, signal,
    text,
};
use std::rc::Rc;

pub(crate) type Ui<T = View> = Result<T, UiError>;
pub(crate) const fn px(n: f64) -> Length {
    Length::Points(n)
}
pub(crate) fn err(e: impl std::fmt::Display) -> UiError {
    UiError::View(e.to_string())
}
pub(crate) fn state<T: Clone + 'static>(value: T) -> Ui<Signal<T>> {
    signal(value).map_err(err)
}
pub(crate) fn patch(l: LayoutPatch) -> StylePatch {
    StylePatch {
        layout: l,
        ..Default::default()
    }
}
pub(crate) trait LayoutExt {
    fn pad(self, y: f64, x: f64) -> Self;
    fn w(self, n: f64) -> Self;
    fn h(self, n: f64) -> Self;
    fn grow(self) -> Self;
    fn border(self) -> Self;
}
impl LayoutExt for View {
    fn pad(self, y: f64, x: f64) -> Self {
        self.style_patch(patch(LayoutPatch {
            padding: Some(Edges {
                left: px(x),
                right: px(x),
                top: px(y),
                bottom: px(y),
            }),
            ..Default::default()
        }))
    }
    fn w(self, n: f64) -> Self {
        self.style_patch(patch(LayoutPatch {
            width: Some(px(n)),
            ..Default::default()
        }))
    }
    fn h(self, n: f64) -> Self {
        self.style_patch(patch(LayoutPatch {
            height: Some(px(n)),
            flex_shrink: Some(0.),
            ..Default::default()
        }))
    }
    fn grow(self) -> Self {
        self.style_patch(patch(LayoutPatch {
            flex_grow: Some(1.),
            flex_basis: Some(px(0.)),
            min_width: Some(px(0.)),
            min_height: Some(px(0.)),
            ..Default::default()
        }))
    }
    fn border(self) -> Self {
        self.style_patch(patch(LayoutPatch {
            border_width: Some(Edges::all(1.)),
            ..Default::default()
        }))
    }
}
pub(crate) fn col(gap: f64) -> View {
    node().style_patch(patch(LayoutPatch {
        flex_direction: Some(FlexDirection::Column),
        row_gap: Some(px(gap)),
        min_width: Some(px(0.)),
        flex_shrink: Some(0.),
        ..Default::default()
    }))
}
pub(crate) fn row(gap: f64) -> View {
    node().style_patch(patch(LayoutPatch {
        align_items: Some(Alignment::Center),
        column_gap: Some(px(gap)),
        min_width: Some(px(0.)),
        ..Default::default()
    }))
}
pub(crate) fn wall(gap: f64) -> View {
    row(gap).style_patch(patch(LayoutPatch {
        flex_wrap: Some(FlexWrap::Wrap),
        row_gap: Some(px(gap)),
        ..Default::default()
    }))
}
pub(crate) fn font(role: TypeRole) -> TextStyle {
    let mut style = linear_text_style(role, LinearPalette::light().text_primary);
    if let Some(family) = &mut style.family {
        family.push_str(
            r#", "PingFang SC", "Hiragino Sans GB", "Noto Sans CJK SC", "Microsoft YaHei", "Noto Sans""#,
        );
    }
    style
}
pub(crate) fn label(s: &str, role: TypeRole) -> View {
    text(s, font(role))
        .theme_type("ink")
        .style_patch(StylePatch {
            hit_test: Some(false),
            ..Default::default()
        })
}
pub(crate) fn centered_label(s: &str, role: TypeRole) -> View {
    label(s, role).center_single_line_cap()
}
pub(crate) fn note(s: &str) -> View {
    label(s, TypeRole::BodyMd).theme_type("secondary")
}
pub(crate) fn heading(s: &str) -> View {
    label(s, TypeRole::HeadlineMd).semantics(NodeSemantics::new(SemanticRole::Heading, s))
}
pub(crate) fn title(s: &str, description: &str) -> View {
    col(5.)
        .child(
            label(s, TypeRole::DisplayLg).semantics(NodeSemantics::new(SemanticRole::Heading, s)),
        )
        .child(note(description))
}
pub(crate) fn badge(s: &str) -> View {
    row(0.)
        .h(20.)
        .theme_type("badge")
        .pad(0., 7.)
        .child(centered_label(s, TypeRole::CaptionXs).theme_type("badge-ink"))
}
pub(crate) fn panel() -> View {
    col(14.).pad(18., 20.).border().theme_type("panel")
}
pub(crate) fn action(v: View, name: &str, mut run: impl FnMut() + 'static) -> View {
    v.focusable(FocusPolicy::Tab)
        .semantics(NodeSemantics::new(SemanticRole::Button, name))
        .style_patch(StylePatch {
            cursor: Some(Some(PointerCursor::Hand)),
            ..Default::default()
        })
        .on_action(Action::new("studio.activate", name), move |_, _, _| run())
        .activate_with("studio.activate")
}
pub(crate) fn button(name: &str, run: impl FnMut() + 'static) -> View {
    Button::default().view(name, font(TypeRole::LabelLg), run)
}
pub(crate) fn primary(name: &str, run: impl FnMut() + 'static) -> View {
    Button::default().primary_view(name, font(TypeRole::LabelLg), run)
}
pub(crate) fn live(compute: impl FnMut() -> Result<String, ReactiveError> + 'static) -> View {
    label("", TypeRole::TabularSm)
        .theme_type("secondary")
        .bind_text(compute)
}
/// Replace only the dependent subtree. Its component owner also owns its local controls.
pub(crate) fn changing<K: 'static>(
    read: impl Fn() -> Result<K, ReactiveError> + 'static,
    build: impl Fn(K) -> Ui + 'static,
) -> View {
    let build = Rc::new(build);
    col(0.).on_binding(move |id, sender| {
        effect(move || {
            let key = read()?;
            let build = build.clone();
            sender
                .update(id, move |tree| {
                    if let Some(child) = tree.children(id)?.first().copied() {
                        tree.remove(child)?;
                    }
                    tree.mount(id, component(move || build(key)))?;
                    Ok(())
                })
                .map_err(|e| ReactiveError::User(e.to_string()))
        })
        .map(|_| ())
        .map_err(err)
    })
}
