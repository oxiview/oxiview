use crate::app_error;
use oxiview_base::{Affine, Color, CornerRadii, Point, Size};
use oxiview_core::{Error, NodeId, TextAlign, TextStyle, TextSystem, UiTree, View, node, text};
use oxiview_platform::WindowAttributes;
use oxiview_style::{Edges, LayoutStyle, Length, Position, Style};
use std::{cell::RefCell, rc::Rc, time::Duration};

pub const SIZE: Size = Size::new(900., 640.);
pub const SPRING_START: f64 = 150.;
pub const SPRING_Y: f64 = 222.;
pub const SPRING_LIMITS: [f64; 2] = [80., 820.];
pub const ANCHORS: [f64; 2] = [112., 788.];
pub const RUN_CENTER: Point = Point::new(619., 60.);
pub const REDUCE_CENTER: Point = Point::new(786., 60.);
pub const EASING_TRAVEL: f64 = 228.;
pub const CLIP_TRAVEL: f64 = 60.;

const PAPER: u32 = 0xf2f0e8;
const CARD: u32 = 0xfffdf7;
const LINE: u32 = 0xdedfd5;
const INK: u32 = 0x1e302a;
const MUTED: u32 = 0x4e6258;
const GREEN: u32 = 0x14634f;
const TRACK: u32 = 0xe8efe6;
const CURVES: [u32; 4] = [0x48627b, 0x80509d, 0xbd5a3d, 0x197a68];
const CLIPS: [u32; 7] = [
    0x27765e, 0x46947b, 0x5265ad, 0x795da4, 0xb4563e, 0xc47739, 0x967127,
];

type Text = Rc<RefCell<TextSystem>>;

pub fn attributes() -> WindowAttributes {
    WindowAttributes {
        title: "Motion Lab".into(),
        logical_size: SIZE,
        resize_timeout: Duration::from_secs(2),
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Stage {
    scale: f64,
    x: f64,
    y: f64,
}

impl Stage {
    pub fn new(viewport: Size) -> Self {
        let scale = (viewport.width() / SIZE.width())
            .min(viewport.height() / SIZE.height())
            .min(1.);
        Self {
            scale,
            x: (viewport.width() - scale * SIZE.width()) / 2.,
            y: (viewport.height() - scale * SIZE.height()) / 2.,
        }
    }

    pub fn to_window(self, point: Point) -> Point {
        Point::new(
            point.x() * self.scale + self.x,
            point.y() * self.scale + self.y,
        )
    }

    pub fn design_x(self, x: f64) -> f64 {
        (x - self.x) / self.scale
    }

    fn transform(self) -> Affine {
        Affine::new([self.scale, 0., 0., self.scale, self.x, self.y])
    }
}

pub struct LabView {
    pub tree: UiTree,
    pub track: NodeId,
    pub puck: NodeId,
    pub run: NodeId,
    pub reduce: NodeId,
    stage: NodeId,
    target: NodeId,
    easing: [NodeId; 4],
    clips: [NodeId; 7],
    policy_label: NodeId,
}

impl LabView {
    pub fn new() -> Result<Self, Error> {
        let mut fonts = TextSystem::without_system_fonts();
        fonts
            .register_font(
                include_bytes!("../../../crates/oxiview-text/tests/fonts/NotoSans.ttf").to_vec(),
            )
            .map_err(app_error)?;
        let fonts = Rc::new(RefCell::new(fonts));
        let mut tree = UiTree::new().map_err(app_error)?;
        let root = tree.root();
        tree.set_style(
            root,
            Style {
                background: color(PAPER),
                ..Style::default()
            },
        )
        .map_err(app_error)?;
        let stage = tree
            .mount(root, node().style(placed(0., 0., 900., 640.)))
            .map_err(app_error)?;

        let mut views = vec![
            label(&fonts, "Motion Lab", 28., 22., 38., 750, INK),
            label(
                &fonts,
                "Spring physics, easing curves, and coordinated motion.",
                30.,
                77.,
                14.,
                450,
                MUTED,
            ),
            panel(28., 116., 844., 188.),
            label(&fonts, "Spring puck", 50., 134., 22., 720, INK),
            label(
                &fonts,
                "Drag and release, or click the track to change the destination.",
                50.,
                168.,
                14.,
                450,
                MUTED,
            ),
            panel(28., 324., 404., 274.),
            label(&fonts, "Easing", 50., 342., 22., 720, INK),
            label(
                &fonts,
                "Four curves over the same 1.2 seconds.",
                50.,
                377.,
                14.,
                450,
                MUTED,
            ),
            panel(448., 324., 424., 274.),
            label(&fonts, "Timeline", 470., 342., 22., 720, INK),
            label(
                &fonts,
                "Watch when each clip starts.",
                470.,
                377.,
                14.,
                450,
                MUTED,
            ),
            label(
                &fonts,
                "Space  Run demos     •     Left / Right  Retarget spring     •     R  Change motion setting     •     Esc  Close",
                30.,
                610.,
                13.,
                520,
                MUTED,
            ),
        ];
        for (index, name) in ["Linear", "Ease in", "Ease out", "Ease in-out"]
            .into_iter()
            .enumerate()
        {
            let y = easing_y(index);
            views.push(label(&fonts, name, 50., y - 9., 13., 600, INK));
            views.push(shape(164., y - 2., 244., 4., 2., LINE));
        }
        for (index, name) in ["Sequence", "Parallel", "Stagger"].into_iter().enumerate() {
            let y = clip_y(index);
            views.push(label(&fonts, name, 470., y - 10., 13., 600, INK));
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

        let run = tree
            .mount(
                stage,
                node().style(run_style(false)).child(control_label(
                    &fonts,
                    "Run demos",
                    124.,
                    14.,
                    CARD,
                )),
            )
            .map_err(app_error)?;
        let reduce = tree
            .mount(stage, node().style(reduce_style(false)))
            .map_err(app_error)?;
        let policy_label = tree
            .mount(
                reduce,
                control_label(&fonts, "Motion follows system", 172., 13., INK),
            )
            .map_err(app_error)?;
        let track = tree
            .mount(
                stage,
                node().style(Style {
                    hit_test: true,
                    ..box_style(50., 198., 800., 49., 24., TRACK)
                }),
            )
            .map_err(app_error)?;
        let mut spring_details = vec![
            shape(80., SPRING_Y - 1., 740., 2., 1., 0xc0d1c2),
            label(&fonts, "LEFT ANCHOR", 79., 259., 11., 680, MUTED),
            label(&fonts, "RIGHT ANCHOR", 748., 259., 11., 680, MUTED),
        ];
        for x in ANCHORS {
            spring_details.push(shape(x - 3., SPRING_Y - 3., 6., 6., 3., 0x7a998b));
        }
        tree.mount_many(spring_details.into_iter().map(|view| (stage, view)))
            .map_err(app_error)?;

        let target = tree
            .mount(
                stage,
                node().style(Style {
                    border_color: color(GREEN),
                    layout: LayoutStyle {
                        border_width: 1.5,
                        ..placed(SPRING_START - 9., SPRING_Y - 9., 18., 18.).layout
                    },
                    border_radii: CornerRadii::uniform(9.),
                    hit_test: false,
                    ..Style::default()
                }),
            )
            .map_err(app_error)?;
        let puck = tree
            .mount(
                stage,
                node()
                    .style(Style {
                        hit_test: true,
                        ..box_style(SPRING_START - 17., SPRING_Y - 17., 34., 34., 17., GREEN)
                    })
                    .child(shape(12., 12., 10., 10., 5., 0xcbebd2)),
            )
            .map_err(app_error)?;
        let easing = tree
            .mount_many(
                CURVES.into_iter().enumerate().map(|(index, rgb)| {
                    (stage, shape(166., easing_y(index) - 7., 14., 14., 7., rgb))
                }),
            )
            .map_err(app_error)?
            .try_into()
            .map_err(|_| app_error("Expected four easing markers"))?;
        let slots = [(0, 0), (0, 1), (1, 0), (1, 1), (2, 0), (2, 1), (2, 2)];
        let clips = tree
            .mount_many(CLIPS.into_iter().zip(slots).map(|(rgb, (row, column))| {
                (
                    stage,
                    shape(
                        570. + f64::from(column) * 93.,
                        clip_y(row) - 8.,
                        16.,
                        16.,
                        4.,
                        rgb,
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
            run,
            reduce,
            stage,
            target,
            easing,
            clips,
            policy_label,
        })
    }

    pub fn place(&mut self, stage: Stage) -> Result<(), Error> {
        self.tree
            .set_composite(self.stage, stage.transform(), 1.)
            .map_err(app_error)
    }

    pub fn spring(&mut self, value: f64, target: f64) -> Result<(), Error> {
        let [left, right] = SPRING_LIMITS;
        self.translate(self.puck, value.clamp(left, right) - SPRING_START, 1.)?;
        self.translate(self.target, target - SPRING_START, 0.8)
    }

    pub fn samples(&mut self, easing: [f64; 4], clips: [f64; 7]) -> Result<(), Error> {
        for (id, progress) in self.easing.into_iter().zip(easing) {
            self.translate(id, progress * EASING_TRAVEL, 1.)?;
        }
        for (id, progress) in self.clips.into_iter().zip(clips) {
            self.translate(id, progress * CLIP_TRAVEL, 0.45 + 0.55 * progress)?;
        }
        Ok(())
    }

    pub fn label_policy(&mut self, explicit: bool, reduced: bool) -> Result<(), Error> {
        let label = match (explicit, reduced) {
            (true, _) => "Reduce motion is on",
            (_, true) => "System reduces motion",
            _ => "Motion follows system",
        };
        self.tree
            .set_text(self.policy_label, label)
            .map_err(app_error)
    }

    fn translate(&mut self, id: NodeId, x: f64, opacity: f64) -> Result<(), Error> {
        self.tree
            .set_composite(id, Affine::new([1., 0., 0., 1., x, 0.]), opacity)
            .map_err(app_error)
    }
}

pub fn run_style(alternate: bool) -> Style {
    Style {
        hit_test: true,
        ..box_style(
            557.,
            40.,
            124.,
            40.,
            20.,
            if alternate { 0x355e7b } else { GREEN },
        )
    }
}

pub fn reduce_style(explicit: bool) -> Style {
    Style {
        hit_test: true,
        ..box_style(
            700.,
            40.,
            172.,
            40.,
            20.,
            if explicit { 0xc5e0d0 } else { 0xe1e7dc },
        )
    }
}

fn easing_y(index: usize) -> f64 {
    426. + index as f64 * 43.
}

fn clip_y(row: usize) -> f64 {
    434. + row as f64 * 54.
}

fn label(font: &Text, value: &str, x: f64, y: f64, size: f64, weight: u16, rgb: u32) -> View {
    text(font.clone(), value, typeface(size, weight, rgb)).style(placed(x, y, 0., 0.))
}

fn control_label(font: &Text, value: &str, width: f64, size: f64, rgb: u32) -> View {
    text(
        font.clone(),
        value,
        TextStyle {
            align: TextAlign::Center,
            ..typeface(size, 700, rgb)
        },
    )
    .style(placed(0., 11., width, 19.))
}

fn typeface(size: f64, weight: u16, rgb: u32) -> TextStyle {
    TextStyle {
        family: Some("Noto Sans".into()),
        font_size: size,
        weight,
        color: color(rgb),
        ..TextStyle::default()
    }
}

fn panel(x: f64, y: f64, width: f64, height: f64) -> View {
    let mut style = box_style(x, y, width, height, 20., CARD);
    style.layout.border_width = 1.;
    style.border_color = color(LINE);
    node().style(style)
}

fn shape(x: f64, y: f64, width: f64, height: f64, radius: f64, rgb: u32) -> View {
    node().style(box_style(x, y, width, height, radius, rgb))
}

fn box_style(x: f64, y: f64, width: f64, height: f64, radius: f64, rgb: u32) -> Style {
    Style {
        background: color(rgb),
        border_radii: CornerRadii::uniform(radius),
        ..placed(x, y, width, height)
    }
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

fn color(rgb: u32) -> Color {
    let [_, red, green, blue] = rgb.to_be_bytes();
    Color::from_rgba8(red, green, blue, 255)
}
