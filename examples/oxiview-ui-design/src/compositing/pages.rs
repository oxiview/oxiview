//! Bilingual retained controls and geometry for the four external-content documents.
use super::{Action, Orbit, Session, Surface, snippets};
use crate::{app::Studio, catalog::Showcase, highlight, ui::*, viewport};
use oxiview::{
    Affine, FramePolicy, NativeViewHandle, PixelSize, RgbaImage, ScrollArea, View, image, node,
    style::{
        Alignment, ContentAlignment, Edges, LayoutPatch, Length, Overflow, Position, Style,
        StylePatch,
    },
};

pub(super) fn document(s: &Studio, route: Showcase, session: &Session, native: bool) -> Ui {
    let l = session.locale;
    let (subtitle, body) = match &session.surface {
        Surface::Orbit(o) => (
            match route {
                Showcase::Viewport => l.tr(
                    "Orbit the mineral field and slide the inspector across the live texture.",
                    "环绕矿晶场景，滑动磨砂检查面板查看实时纹理。",
                ),
                _ => l.tr(
                    "Compare display scheduling for one layer and the whole window.",
                    "切换调度策略，比较单个图层与整个窗口的刷新行为。",
                ),
            },
            orbit(session, o, native, route)?,
        ),
        Surface::Survey(survey_state) => (
            l.tr(
                "The survey surface presents independently beneath the flight instruments.",
                "勘测画面在飞行仪表下独立呈现。",
            ),
            survey(session, survey_state),
        ),
        Surface::Player(v) => (
            l.tr(
                "Scroll the player or use Tab to move between the video and its transport.",
                "滚动播放器，或使用 Tab 在视频与播放控件间移动。",
            ),
            player(session, v.handle.clone(), s.palette)?,
        ),
    };
    let heading = title(route.title(l), subtitle);
    let code = highlight::example(s, l, "Rust", snippets::source(route, l));
    if route == Showcase::Game {
        return Ok(col(0.)
            .child(heading.pad(24., 32.).theme_type("base"))
            .child(body)
            .child(
                col(14.)
                    .pad(24., 32.)
                    .theme_type("base")
                    .child(code)
                    .style_patch(patch(LayoutPatch {
                        flex_grow: Some(1.),
                        ..Default::default()
                    })),
            )
            .style_patch(patch(LayoutPatch {
                min_height: Some(Length::Percent(1.)),
                ..Default::default()
            })));
    }
    Ok(col(16.).child(heading).child(body).child(code))
}

impl Session {
    fn button(&self, title: &str, action: Action) -> View {
        let pending = self.action.clone();
        button(title, move || pending.set(Some(action)))
    }
    fn readout(&self) -> View {
        let slot = self.readout.clone();
        label("", TypeRole::TabularSm).on_mount(move |id| slot.set(Some(id)))
    }
}
fn stage(height: f64) -> View {
    col(0.).h(height).style_patch(StylePatch {
        overflow: Some(Overflow::Clip),
        layout: LayoutPatch {
            position: Some(Position::Relative),
            ..Default::default()
        },
        ..Default::default()
    })
}

fn orbit(session: &Session, o: &Orbit, native: bool, page: Showcase) -> Ui {
    let l = session.locale;
    let texture = viewport::texture(native, o.camera.clone(), node().grow()).map_err(err)?;
    let mut field = stage(268.).layer(o.layer).child(texture);
    let controls = if page == Showcase::Viewport {
        let drawer = o.drawer.clone();
        field = field.child(
            node()
                .style(drawer_style(true))
                .on_mount(move |id| drawer.set(Some(id)))
                .child(
                    glass()
                        .child(heading(l.tr("Scene inspector", "场景检查器")))
                        .child(note(l.tr("Orthographic projection", "正交投影")))
                        .child(note(
                            l.tr("6 crystals · 37 columns", "6 个晶体 · 37 根石柱"),
                        )),
                ),
        );
        wall(8.)
            .child(session.button(l.tr("Rotate / Pause", "旋转 / 暂停"), Action::Rotate))
            .child(session.button(l.tr("Orbit", "环绕"), Action::Orbit))
            .child(session.button(l.tr("Tilt", "俯仰"), Action::Tilt))
            .child(session.button(l.tr("Inspector", "检查面板"), Action::Inspector))
    } else {
        wall(8.)
            .child(session.button("OnDemand", Action::Policy(FramePolicy::OnDemand)))
            .child(session.button(
                "ContinuousLayer",
                Action::Policy(FramePolicy::ContinuousLayer(o.layer)),
            ))
            .child(session.button(
                "ContinuousWindow",
                Action::Policy(FramePolicy::ContinuousWindow),
            ))
    };
    let mut body = col(12.)
        .child(field)
        .child(controls.repaint_boundary())
        .child(session.readout());
    if page == Showcase::Policies {
        let card = |name, detail| {
            panel()
                .grow()
                .child(heading(name))
                .child(note(detail))
                .repaint_boundary()
        };
        let layer = card(
            l.tr("Texture layer", "纹理图层"),
            l.tr(
                "ContinuousLayer refreshes the mineral field at each display turn.",
                "每个显示回合只刷新矿晶场景所在图层。",
            ),
        );
        let chrome = card(l.tr("Static cards", "静态卡片"), l.tr(
            "The cards retain their pixels. OnDemand stops the display clock after input settles.",
            "卡片复用已绘制的像素。按需模式在交互结束后停止刷新。"));
        body = body.child(
            row(12.)
                .style_patch(patch(LayoutPatch {
                    align_items: Some(Alignment::Stretch),
                    ..Default::default()
                }))
                .child(layer)
                .child(chrome),
        );
    }
    Ok(body)
}
fn glass() -> View {
    col(5.)
        .pad(12., 14.)
        .border()
        .theme_type("survey-glass")
        .style_patch(StylePatch {
            backdrop_blur: Some(6.),
            ..Default::default()
        })
}
pub(super) fn drawer_style(open: bool) -> Style {
    let mut style = Style::default();
    style.layout.position = Position::Absolute;
    style.layout.inset.left = px(14.);
    style.layout.inset.bottom = px(14.);
    style.layout.width = px(196.);
    style.transform = Affine::new([1., 0., 0., 1., if open { 0. } else { -224. }, 0.]);
    style
}
fn survey(session: &Session, survey: &super::Survey) -> View {
    let l = session.locale;
    let hud = node().style(drawer_style(true)).w(253.).child(
        glass()
            .child(heading(l.tr("Survey flight", "勘测飞行")))
            .child(session.readout())
            .child(
                row(8.)
                    .child(session.button(l.tr("Speed", "速度"), Action::Speed))
                    .child(session.button(l.tr("Camera", "相机"), Action::Camera)),
            ),
    );
    let reticle = node()
        .style_patch(patch(LayoutPatch {
            position: Some(Position::Absolute),
            inset: Some(Edges::all(px(0.))),
            align_items: Some(Alignment::Center),
            justify_content: Some(ContentAlignment::Center),
            ..Default::default()
        }))
        .child(label("+", TypeRole::HeadlineLg).theme_type("reticle"));
    let arena = survey.arena.clone();
    stage(350.)
        .on_mount(move |id| arena.set(Some(id)))
        .underlay(survey.game.content.clone())
        .child(reticle)
        .child(hud)
}
fn player(session: &Session, handle: NativeViewHandle, palette: oxiview::Signal<bool>) -> Ui {
    let l = session.locale;
    let placeholder = matches!(handle.kind(), oxiview::NativeViewKind::Placeholder);
    // A native child occupies airspace above the canvas. Keep the mount and its
    // lease while letting Quick Jump take the entire foreground.
    let mut player = node()
        .grow()
        .native_view(handle)
        .on_binding(move |id, sender| {
            oxiview::effect(move || {
                sender
                    .set_visible(id, !palette.get()?)
                    .map_err(|e| oxiview::ReactiveError::User(e.to_string()))
            })
            .map(|_| ())
            .map_err(err)
        });
    if placeholder {
        player = player.child(image(poster()?).contain().build().grow());
    }
    let screen = stage(260.).theme_type("player-matte").child(player);
    let mut caption = wall(8.).child(heading("m10-hevc-fixture.mp4"));
    if placeholder {
        caption = caption.child(badge(l.tr("Preview frame", "预览帧")));
    }
    let film = col(10.)
        .child(screen)
        .child(note("HEVC   /   320 × 180   /   30 fps   /   2 s"));
    let scroll = ScrollArea::default()
        .vertical(l.tr("Video monitor", "视频监视器"), film)?
        .h(260.);
    Ok(panel()
        .child(
            row(8.)
                .child(caption)
                .child(node().grow())
                .child(session.button(l.tr("Play / Pause", "播放 / 暂停"), Action::Play)),
        )
        .child(scroll)
        .child(
            wall(8.)
                .child(session.button(
                    l.tr("Restart", "重新开始"),
                    Action::Seek(std::time::Duration::ZERO),
                ))
                .child(session.button(
                    l.tr("Seek to 1 s", "跳至 1 秒"),
                    Action::Seek(std::time::Duration::from_secs(1)),
                ))
                .child(session.button(l.tr("Mute", "静音"), Action::Mute))
                .child(session.readout()),
        ))
}
fn poster() -> Ui<RgbaImage> {
    let data = include_bytes!("hevc-poster.png");
    let mut reader = png::Decoder::new(std::io::Cursor::new(data))
        .read_info()
        .map_err(err)?;
    let mut bytes = vec![
        0;
        reader
            .output_buffer_size()
            .ok_or_else(|| err("Invalid poster extent"))?
    ];
    let info = reader.next_frame(&mut bytes).map_err(err)?;
    bytes.truncate(info.buffer_size());
    RgbaImage::new(
        PixelSize {
            width: info.width,
            height: info.height,
        },
        bytes,
    )
    .map_err(err)
}
