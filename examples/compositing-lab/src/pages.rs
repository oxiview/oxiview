//! Retained mode pages and the controls that own their external content.

use crate::{
    Result,
    app::Action,
    chrome::{Actions, button, fill, label, placed, px, row, spacer, surface},
    minerals::Camera,
    viewport,
};
use oxiview::{
    Affine, AppContext, CornerRadii, LayerId, NativeViewHandle, NodeId, ScrollArea, UiTree, node,
    style::{Edges, FlexDirection, Length, Overflow, Position, Style, linear::TypeRole},
};
use std::{cell::Cell, rc::Rc};

pub(crate) struct Viewport {
    pub root: NodeId,
    pub inspector: NodeId,
    pub readout: NodeId,
}
pub(crate) struct Hud {
    pub root: NodeId,
    pub readout: NodeId,
}
pub(crate) struct PlayerPanel {
    pub root: NodeId,
    pub readout: NodeId,
}

fn glass(mut style: Style) -> Style {
    style.layout.flex_direction = FlexDirection::Column;
    style.layout.padding = Edges::all(px(12.));
    style.layout.row_gap = px(4.);
    style.layout.border_width = Edges::all(1.);
    style.border_radii = CornerRadii::uniform(8.);
    style.backdrop_blur = 6.;
    style
}
pub(crate) fn inspector_style(open: bool) -> Style {
    let mut style = placed(16., 0.);
    style.layout.inset.top = Length::Auto;
    style.layout.inset.bottom = px(16.);
    style.layout.width = px(164.);
    style.transform = Affine::new([1., 0., 0., 1., if open { 0. } else { -194. }, 0.]);
    style
}

pub(crate) fn viewport_page(
    tree: &mut UiTree,
    layer: LayerId,
    camera: Rc<Cell<Camera>>,
    native: bool,
    actions: &Actions,
) -> Result<Viewport> {
    let root = tree.mount(tree.root(), surface("lab-page", fill(100., 0., 0.)))?;
    tree.mount(
        root,
        node()
            .style(placed(24., 12.))
            .child(label("Mineral field", TypeRole::HeadlineLg, "lab-title"))
            .repaint_boundary(),
    )?;
    let mut card = fill(52., 24., 68.);
    card.overflow = Overflow::Clip;
    card.border_radii = CornerRadii::uniform(10.);
    let field = tree.mount(root, node().style(card).layer(layer))?;
    tree.mount(
        field,
        viewport::texture(native, camera, node().style(fill(0., 0., 0.)))?,
    )?;
    let inspector = tree.mount(
        field,
        node().style(inspector_style(true)).child(
            surface("lab-glass", glass(Style::default())).children([
                label("Scene inspector", TypeRole::TitleSm, "lab-title"),
                label("Orthographic camera", TypeRole::BodySm, "lab-detail"),
                label("6 crystals · 37 columns", TypeRole::CaptionXs, "lab-detail"),
            ]),
        ),
    )?;
    let mut tools = row(8.);
    tools.layout.position = Position::Absolute;
    tools.layout.inset = Edges {
        left: px(24.),
        right: px(24.),
        bottom: px(18.),
        top: Length::Auto,
    };
    let bar = tree.mount(
        root,
        node().style(tools).repaint_boundary().children([
            button("Rotation", Action::Rotate, actions),
            button("Orbit", Action::Orbit, actions),
            button("Tilt", Action::Tilt, actions),
            button("Inspector", Action::Inspector, actions),
            spacer(),
        ]),
    )?;
    let readout = tree.mount(bar, label("", TypeRole::TabularSm, "lab-detail"))?;
    Ok(Viewport {
        root,
        inspector,
        readout,
    })
}

pub(crate) fn game_page(tree: &mut UiTree, ctx: &AppContext, actions: &Actions) -> Result<Hud> {
    let root = tree.mount(
        tree.root(),
        node()
            .style(fill(0., 0., 0.))
            .underlay(ctx.underlay_content()),
    )?;
    let mut card = glass(placed(24., 124.));
    card.layout.width = px(250.);
    let panel = tree.mount(root, surface("lab-glass", card))?;
    tree.mount(
        panel,
        label("Survey flight", TypeRole::HeadlineMd, "lab-title"),
    )?;
    let readout = tree.mount(panel, label("", TypeRole::TabularSm, "lab-detail"))?;
    tree.mount(
        panel,
        node().style(row(8.)).children([
            button("Speed", Action::Speed, actions),
            button("Camera", Action::Preset, actions),
        ]),
    )?;
    let mut pill = Style::default();
    pill.layout.padding = Edges::all(px(4.));
    pill.border_radii = CornerRadii::uniform(5.);
    tree.mount(
        panel,
        surface("lab-status", pill).child(label(
            "Independent surface",
            TypeRole::LabelSm,
            "lab-title",
        )),
    )?;
    let mut reticle = placed(0., 0.);
    reticle.layout.inset.left = Length::Percent(0.5);
    reticle.layout.inset.top = Length::Percent(0.5);
    reticle.hit_test = false;
    let arm = |w: f64, h: f64| {
        let mut s = placed(-w / 2., -h / 2.);
        s.layout.width = px(w);
        s.layout.height = px(h);
        s.background = oxiview::Color::from_rgba8(246, 250, 255, 230);
        node().style(s)
    };
    tree.mount(
        root,
        node().style(reticle).children([arm(19., 2.), arm(2., 19.)]),
    )?;
    Ok(Hud { root, readout })
}

pub(crate) fn video_page(
    tree: &mut UiTree,
    handle: NativeViewHandle,
    native: bool,
    actions: &Actions,
) -> Result<PlayerPanel> {
    let root = tree.mount(tree.root(), surface("lab-page", fill(100., 0., 0.)))?;
    tree.mount(
        root,
        node().style(placed(24., 12.)).child(label(
            "Video monitor",
            TypeRole::HeadlineLg,
            "lab-title",
        )),
    )?;
    let scroll = ScrollArea::default();
    let mut stack = Style::default();
    stack.layout.flex_direction = FlexDirection::Column;
    stack.layout.align_items = oxiview::style::Alignment::Start;
    stack.layout.row_gap = px(12.);
    stack.layout.width = Length::Percent(1.);
    let mut screen = Style::default();
    screen.layout.width = Length::Percent(1.);
    screen.layout.height = px(320.);
    screen.layout.flex_shrink = 0.;
    let mut player = surface("lab-media", screen).native_view(handle);
    if !native {
        player = player.child(node().style(placed(16., 16.)).child(label(
            "Headless player surface",
            TypeRole::BodySm,
            "lab-detail",
        )));
    }
    let content = node()
        .style(stack)
        .child(button("Play / Pause", Action::Play, actions))
        .child(player)
        .child(node().style(row(8.)).children([
            button("Restart", Action::Restart, actions),
            button("Seek to 1 s", Action::Seek, actions),
            button("Mute", Action::Mute, actions),
        ]))
        .child(label(
            "m10-hevc-fixture.mp4",
            TypeRole::TitleSm,
            "lab-title",
        ))
        .child(label(
            "HEVC   /   320 × 180   /   30 fps   /   2 seconds",
            TypeRole::BodySm,
            "lab-detail",
        ));
    tree.mount(
        root,
        scroll
            .vertical("Video and transport", content)?
            .style(fill(54., 24., 22.)),
    )?;
    let readout = tree.mount(
        root,
        label("", TypeRole::TabularSm, "lab-detail").style(placed(180., 17.)),
    )?;
    Ok(PlayerPanel { root, readout })
}
