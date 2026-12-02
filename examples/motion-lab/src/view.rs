mod controls;

use crate::app_error;
use controls::LabControls;
use oxiview_base::{Affine, CornerRadii, Point, Size};
use oxiview_core::{NodeId, TextStyle, TextSystem, UiTree, View, linear_text_style, node, text};
use oxiview_platform::WindowAttributes;
use oxiview_style::{
    Edges, LayoutStyle, Length, Position, Style, StylePatch, Theme,
    linear::{LinearMetrics, TypeRole},
};
use oxiview_window::Error;
use std::{cell::RefCell, rc::Rc, time::Duration};

pub(crate) const SIZE: Size = Size::new(900., 640.);
pub(crate) const SPRING_START: f64 = 150.;
pub(crate) const SPRING_Y: f64 = 222.;
pub(crate) const SPRING_LIMITS: [f64; 2] = [80., 820.];
pub(crate) const ANCHORS: [f64; 2] = [112., 788.];
pub(crate) const RUN_CENTER: Point = Point::new(619., 60.);
pub(crate) const REDUCE_CENTER: Point = Point::new(786., 60.);
pub(crate) const EASING_TRAVEL: f64 = 228.;
pub(crate) const CLIP_TRAVEL: f64 = 60.;

const INK: &str = "lab-text";
const MUTED: &str = "lab-text-secondary";
const LINE: &str = "lab-divider";
const ACCENT: &str = "lab-accent";
const STRONG: &str = "lab-outline";
const TRACK: &str = "lab-track";

#[derive(Clone, Copy)]
pub(crate) enum Control {
    Run,
    Reduce,
}

pub(crate) fn attributes() -> WindowAttributes {
    WindowAttributes {
        title: "Motion Lab".into(),
        logical_size: SIZE,
        resize_timeout: Duration::from_secs(2),
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Stage {
    scale: f64,
    x: f64,
    y: f64,
}

impl Stage {
    pub(crate) fn new(viewport: Size) -> Self {
        let scale = (viewport.width() / SIZE.width())
            .min(viewport.height() / SIZE.height())
            .min(1.);
        Self {
            scale,
            x: (viewport.width() - scale * SIZE.width()) / 2.,
            y: (viewport.height() - scale * SIZE.height()) / 2.,
        }
    }

    pub(crate) fn to_window(self, point: Point) -> Point {
        Point::new(
            point.x() * self.scale + self.x,
            point.y() * self.scale + self.y,
        )
    }

    pub(crate) fn design_x(self, x: f64) -> f64 {
        (x - self.x) / self.scale
    }

    fn transform(self) -> Affine {
        Affine::new([self.scale, 0., 0., self.scale, self.x, self.y])
    }
}

pub(crate) struct LabView {
    pub tree: UiTree,
    pub track: NodeId,
    pub puck: NodeId,
    pub(crate) controls: LabControls,
    stage: NodeId,
    target: NodeId,
    easing: [NodeId; 4],
    clips: [NodeId; 7],
}

impl LabView {
    pub(crate) fn new() -> Result<Self, Error> {
        let mut fonts = if cfg!(test) {
            TextSystem::without_system_fonts()
        } else {
            TextSystem::new()
        };
        fonts
            .register_font(
                include_bytes!("../../../crates/oxiview-text/tests/fonts/NotoSans.ttf").to_vec(),
            )
            .map_err(app_error)?;
        let mut tree = UiTree::new().map_err(app_error)?;
        tree.set_text_system(Rc::new(RefCell::new(fonts)));
        tree.set_theme(Theme::from_toml(include_str!("theme.toml")).map_err(app_error)?)
            .map_err(app_error)?;
        let root = tree.root();
        tree.mount(
            root,
            node().theme_type("lab-canvas").style_patch(StylePatch {
                layout: LayoutStyle {
                    width: Length::Percent(1.),
                    height: Length::Percent(1.),
                    ..Default::default()
                }
                .into(),
                hit_test: Some(false),
                ..Default::default()
            }),
        )
        .map_err(app_error)?;
        let stage = tree
            .mount(root, node().style(placed(0., 0., 900., 640.)))
            .map_err(app_error)?;

        Self::mount_scaffold(&mut tree, stage)?;
        let controls = LabControls::mount(&mut tree, stage)?;
        let (track, target, puck) = Self::mount_spring(&mut tree, stage)?;
        let easing = tree
            .mount_many((0..4).map(|index| {
                (
                    stage,
                    shape(166., easing_y(index) - 7., 14., 14., 7., ACCENT),
                )
            }))
            .map_err(app_error)?
            .try_into()
            .map_err(|_| app_error("Expected four easing markers"))?;
        let slots = [(0, 0), (0, 1), (1, 0), (1, 1), (2, 0), (2, 1), (2, 2)];
        let clips = tree
            .mount_many(slots.into_iter().map(|(row, column)| {
                (
                    stage,
                    shape(
                        570. + f64::from(column) * 93.,
                        clip_y(row) - 8.,
                        16.,
                        16.,
                        4.,
                        ACCENT,
                    ),
                )
            }))
            .map_err(app_error)?
            .try_into()
            .map_err(|_| app_error("Expected seven timeline markers"))?;

        Ok(Self {
            tree,
            track,
            puck,
            controls,
            stage,
            target,
            easing,
            clips,
        })
    }

    fn mount_scaffold(tree: &mut UiTree, stage: NodeId) -> Result<(), Error> {
        let mut views = vec![
            label("Motion Lab", 28., 22., TypeRole::DisplayLg, INK),
            label(
                "Spring physics, easing curves, and coordinated motion.",
                30.,
                77.,
                TypeRole::BodyMd,
                MUTED,
            ),
            panel(28., 116., 844., 188.),
            label("Spring puck", 50., 134., TypeRole::HeadlineLg, INK),
            label(
                "Drag and release, or click the track to change the destination.",
                50.,
                168.,
                TypeRole::BodyMd,
                MUTED,
            ),
            panel(28., 324., 404., 274.),
            label("Easing", 50., 342., TypeRole::HeadlineLg, INK),
            label(
                "Four curves over the same 1.2 seconds.",
                50.,
                377.,
                TypeRole::BodyMd,
                MUTED,
            ),
            panel(448., 324., 424., 274.),
            label("Timeline", 470., 342., TypeRole::HeadlineLg, INK),
            label(
                "Watch when each clip starts.",
                470.,
                377.,
                TypeRole::BodyMd,
                MUTED,
            ),
            controls::shortcuts(),
        ];
        for (index, name) in ["Linear", "Ease in", "Ease out", "Ease in-out"]
            .into_iter()
            .enumerate()
        {
            let y = easing_y(index);
            views.push(label(name, 50., y - 9., TypeRole::LabelLg, INK));
            views.push(shape(164., y - 2., 244., 4., 2., LINE));
        }
        for (index, name) in ["Sequence", "Parallel", "Stagger"].into_iter().enumerate() {
            let y = clip_y(index);
            views.push(label(name, 470., y - 10., TypeRole::LabelLg, INK));
            for column in 0..(if index == 2 { 3 } else { 2 }) {
                views.push(shape(
                    568. + f64::from(column) * 93.,
                    y - 2.,
                    80.,
                    4.,
                    2.,
                    LINE,
                ));
            }
        }
        tree.mount_many(views.into_iter().map(|view| (stage, view)))
            .map_err(app_error)?;

        Ok(())
    }

    fn mount_spring(tree: &mut UiTree, stage: NodeId) -> Result<(NodeId, NodeId, NodeId), Error> {
        let track = tree
            .mount(
                stage,
                shape(50., 198., 800., 49., 24., TRACK).style_patch(StylePatch {
                    hit_test: Some(true),
                    ..Default::default()
                }),
            )
            .map_err(app_error)?;
        let mut spring_details = vec![
            shape(80., SPRING_Y - 1., 740., 2., 1., LINE),
            label("Left anchor", 79., 259., TypeRole::LabelSm, MUTED),
            label("Right anchor", 748., 259., TypeRole::LabelSm, MUTED),
        ];
        for x in ANCHORS {
            spring_details.push(shape(x - 3., SPRING_Y - 3., 6., 6., 3., STRONG));
        }
        tree.mount_many(spring_details.into_iter().map(|view| (stage, view)))
            .map_err(app_error)?;

        let target = tree
            .mount(
                stage,
                themed_shape(
                    "lab-target",
                    placed(SPRING_START - 9., SPRING_Y - 9., 18., 18.),
                )
                .style_patch(StylePatch {
                    layout: oxiview_style::LayoutPatch {
                        border_width: Some(Edges::all(LinearMetrics::ICON_STROKE)),
                        ..Default::default()
                    },
                    border_radii: Some(CornerRadii::uniform(9.)),
                    ..Default::default()
                }),
            )
            .map_err(app_error)?;
        let puck = tree
            .mount(
                stage,
                shape(SPRING_START - 17., SPRING_Y - 17., 34., 34., 17., ACCENT)
                    .style_patch(StylePatch {
                        hit_test: Some(true),
                        ..Default::default()
                    })
                    .child(shape(12., 12., 10., 10., 5., "lab-accent-center")),
            )
            .map_err(app_error)?;
        Ok((track, target, puck))
    }

    pub(crate) fn place(&mut self, stage: Stage) -> Result<(), Error> {
        self.tree
            .set_composite(self.stage, stage.transform(), 1.)
            .map_err(app_error)
    }

    pub(crate) fn spring(&mut self, value: f64, target: f64) -> Result<(), Error> {
        let [left, right] = SPRING_LIMITS;
        self.translate(self.puck, value.clamp(left, right) - SPRING_START, 1.)?;
        self.translate(self.target, target - SPRING_START, 0.8)
    }

    pub(crate) fn samples(&mut self, easing: [f64; 4], clips: [f64; 7]) -> Result<(), Error> {
        for (id, progress) in self.easing.into_iter().zip(easing) {
            self.translate(id, progress * EASING_TRAVEL, 1.)?;
        }
        for (id, progress) in self.clips.into_iter().zip(clips) {
            self.translate(id, progress * CLIP_TRAVEL, 0.45 + 0.55 * progress)?;
        }
        Ok(())
    }

    fn translate(&mut self, id: NodeId, x: f64, opacity: f64) -> Result<(), Error> {
        self.tree
            .set_composite(id, Affine::new([1., 0., 0., 1., x, 0.]), opacity)
            .map_err(app_error)
    }
}

fn easing_y(index: usize) -> f64 {
    426. + index as f64 * 43.
}

fn clip_y(row: usize) -> f64 {
    434. + row as f64 * 54.
}

fn typeface(role: TypeRole) -> TextStyle {
    let mut style = linear_text_style(role, TextStyle::default().color);
    if cfg!(test)
        && let Some(family) = &mut style.family
    {
        family.push_str(", \"Noto Sans\"");
    }
    style
}

fn label(value: &str, x: f64, y: f64, typography: TypeRole, role: &str) -> View {
    text(value, typeface(typography))
        .theme_type(role)
        .style(placed(x, y, 0., 0.))
}

fn panel(x: f64, y: f64, width: f64, height: f64) -> View {
    let mut style = placed(x, y, width, height);
    style.layout.border_width = Edges::all(LinearMetrics::BORDER_WIDTH);
    themed_shape("lab-panel", style).style_patch(StylePatch {
        border_radii: Some(CornerRadii::uniform(LinearMetrics::RADIUS_MD)),
        ..Default::default()
    })
}

fn shape(x: f64, y: f64, width: f64, height: f64, radius: f64, role: &str) -> View {
    themed_shape(role, placed(x, y, width, height)).style_patch(StylePatch {
        border_radii: Some(CornerRadii::uniform(radius)),
        ..Default::default()
    })
}

fn themed_shape(role: &str, style: Style) -> View {
    node().theme_type(role).style_patch(StylePatch {
        layout: style.layout.into(),
        hit_test: Some(false),
        ..Default::default()
    })
}

fn placed(x: f64, y: f64, width: f64, height: f64) -> Style {
    let length = |value| {
        if value == 0. {
            Length::Auto
        } else {
            Length::Points(value)
        }
    };
    Style {
        layout: LayoutStyle {
            position: Position::Absolute,
            inset: Edges {
                left: Length::Points(x),
                top: Length::Points(y),
                ..Edges::default()
            },
            width: length(width),
            height: length(height),
            ..LayoutStyle::default()
        },
        hit_test: false,
        ..Style::default()
    }
}
