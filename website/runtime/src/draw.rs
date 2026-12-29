//! Responsive layout and direct oxiview Scene draws in logical points.
//! The host supplies content, input state and decoded resources. All positions
//! are computed here. The same hit rectangles drive browser interaction.
mod art;
mod typography;
use oxiview::{
    Affine, Color as Ink, CornerRadii, Point, Rect, RgbaImage,
    desktop::{PhysicalSize, WindowEvent, WindowWaker},
    text::TextSystem,
    window::{
        Application, Brush, Clip, ColorStop, Error, FrameTiming, NodeKind, PaintedScene, Primitive,
        Scene, SceneNodeId, Scheduler,
    },
};
use serde::Serialize;
use serde_json::Value;
use std::{cell::RefCell, collections::HashMap, rc::Rc};

fn rgb(n: u32) -> Ink {
    let [_, r, g, b] = n.to_be_bytes();
    Ink::from_rgba8(r, g, b, 255)
}

#[derive(Clone, Copy)]
struct Colors {
    ink: Ink,
    text: Ink,
    muted: Ink,
    accent: Ink,
    primary: Ink,
    on_primary: Ink,
    well: Ink,
    bg: Ink,
    surface: Ink,
    raised: Ink,
    hard: Ink,
    line: Ink,
    tint: Ink,
}
impl Colors {
    fn new(light: bool) -> Self {
        let x = |dark, day| rgb(if light { day } else { dark });
        Self {
            bg: x(0x090a0e, 0xf8f9fc),
            well: x(0x0c0d13, 0xf3f4f9),
            ink: x(0xf4f4fa, 0x141520),
            text: x(0xabadc0, 0x53586b),
            muted: x(0x858899, 0x666a7b),
            accent: x(0xb2a4ff, 0x594bc6),
            primary: x(0xb6a8ff, 0x6353d2),
            on_primary: x(0x16122b, 0xffffff),
            surface: x(0x111218, 0xffffff),
            raised: x(0x171821, 0xeceef7),
            line: x(0x262832, 0xdcdfe9),
            hard: x(0x363844, 0xc9cddd),
            tint: x(0x211f35, 0xece9ff),
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize)]
struct Box2 {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}
impl Box2 {
    fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        Self { x, y, w, h }
    }
    fn rect(self) -> Rect {
        Rect::new(self.x, self.y, self.x + self.w, self.y + self.h)
    }
    fn intersect(self, b: Self) -> Self {
        let x = self.x.max(b.x);
        let y = self.y.max(b.y);
        Self::new(
            x,
            y,
            (self.x + self.w).min(b.x + b.w) - x,
            (self.y + self.h).min(b.y + b.h) - y,
        )
    }
    fn valid(self) -> bool {
        self.w > 0. && self.h > 0.
    }
}

#[derive(Default, Serialize)]
pub(crate) struct Output {
    height: f64,
    images: Vec<Resource>,
    hits: Vec<(Box2, String)>,
    anchors: HashMap<String, f64>,
    scrollers: Vec<(Box2, String, f64, bool)>,
    animate: bool,
    bytes: usize,
}
#[derive(Serialize)]
struct Resource {
    key: String,
    width: f64,
    height: f64,
}
#[derive(Default)]
pub(crate) struct Model {
    pub data: Value,
    pub output: Output,
    pub images: HashMap<String, RgbaImage>,
}

pub(crate) struct Site {
    pub fonts: TextSystem,
    pub state: Rc<RefCell<Model>>,
}

struct Paint<'a> {
    w: f64,
    h: f64,
    left: f64,
    wrap: f64,
    header: f64,
    scroll: f64,
    scale: f64,
    time: f64,
    light: bool,
    zh: bool,
    hover: f64,
    animate: bool,
    colors: Colors,
    fonts: &'a mut TextSystem,
    data: &'a Value,
    images: &'a HashMap<String, RgbaImage>,
    scene: Scene,
    stack: Vec<(SceneNodeId, Box2)>,
    root: SceneNodeId,
    out: Output,
    failure: Option<String>,
}

impl Application for Site {
    fn event(
        &mut self,
        event: &WindowEvent,
        scheduler: &mut Scheduler,
        _: &WindowWaker,
    ) -> Result<(), Error> {
        if matches!(
            event,
            WindowEvent::RedrawRequested | WindowEvent::Resized { .. }
        ) {
            scheduler.invalidate();
        }
        Ok(())
    }

    fn paint(
        &mut self,
        timing: FrameTiming,
        size: PhysicalSize,
        scale: f64,
    ) -> Result<PaintedScene, Error> {
        let mut state = self
            .state
            .try_borrow_mut()
            .map_err(|_| Error::Application("Site busy".into()))?;
        let w = f64::from(size.width) / scale;
        let h = f64::from(size.height) / scale;
        let mut scene = Scene::new();
        let root = scene
            .insert(
                None,
                0,
                NodeKind::Transform(Affine::new([scale, 0., 0., scale, 0., 0.])),
            )
            .map_err(|e| Error::Application(e.to_string()))?;
        let wrap = if w <= 560. {
            w * 0.9
        } else if w <= 1100. {
            w * 0.92
        } else {
            (w * 0.88).min(1200.)
        };
        let data = &state.data;
        let light = data["light"] == true;
        let reduced = data["reduced"] == true || data["active"] != true;
        let mut p = Paint {
            w,
            h,
            scale,
            left: (w - wrap) * 0.5,
            wrap,
            header: if w <= 850. { 63. } else { 73. },
            scroll: data["scroll"].as_f64().unwrap_or(0.),
            light,
            zh: data["zh"] == true,
            colors: Colors::new(light),
            time: if reduced {
                0.
            } else {
                timing.predicted_presentation_timestamp.as_secs_f64()
            },
            hover: data["hover"].as_f64().unwrap_or(0.),
            animate: false,
            fonts: &mut self.fonts,
            data,
            images: &state.images,
            scene,
            stack: vec![(root, Box2::new(0., 0., w, h))],
            root,
            out: Output::default(),
            failure: None,
        };
        p.fill(Box2::new(0., 0., w, h), 0., p.colors.bg);
        p.paint();
        if let Some(reason) = p.failure {
            return Err(Error::Application(reason));
        }
        p.out.animate = p.animate && !reduced;
        p.out.bytes = p.images.values().map(|im| im.pixels().len()).sum();
        let scene = p.scene;
        state.output = p.out;
        Ok(PaintedScene {
            scene,
            root,
            native_views: Default::default(),
            underlay: None,
        })
    }
}

impl Paint<'_> {
    fn paint(&mut self) {
        let b = Box2::new((self.w - 720.) * 0.5, self.header - self.scroll, 720., 530.);
        self.gradient(
            Box2::new(0., 0., self.w, self.h),
            0.,
            self.colors.well,
            self.colors.bg,
        );
        art::stack(self, b);
        self.label(
            Box2::new(0., 610., self.w, 64.),
            "oxiview",
            36.,
            650,
            self.colors.ink,
        );
        let c = self.colors;
        for (i, ink) in [
            c.text,
            c.muted,
            c.accent,
            c.primary,
            c.on_primary,
            c.raised,
            c.hard,
            c.line,
            c.tint,
            c.surface,
        ]
        .into_iter()
        .enumerate()
        {
            self.fill(
                Box2::new(self.left + i as f64 * 22., 630., 18., 18.),
                4.,
                ink,
            );
        }
        let hint = "WebGPU";
        let (tw, _) = self.measure(hint, 14., 500, 180., 22., true);
        self.text(
            Box2::new(self.w - self.left - tw - 4., 625., tw + 4., 28.),
            hint,
            14.,
            500,
            c.text,
            22.,
            true,
        );
        for (i, kind) in ["chart", "scenic", "orbit"].iter().enumerate() {
            let w = self.wrap / 3. - 12.;
            let frame = Box2::new(self.left + i as f64 * (w + 18.), 688., w, 180.);
            if self.visible(frame) {
                self.clip(frame, 14.);
                art::preview(self, frame, kind);
                self.pop();
            }
        }
        self.out.height = self.h;
    }

    fn scope(&self) -> (SceneNodeId, Box2) {
        self.stack
            .last()
            .copied()
            .unwrap_or((self.root, Box2::new(0., 0., self.w, self.h)))
    }

    fn add(&mut self, kind: NodeKind) -> SceneNodeId {
        let parent = self.scope().0;
        match self
            .scene
            .children(Some(parent))
            .map(<[_]>::len)
            .and_then(|n| self.scene.insert(Some(parent), n, kind))
        {
            Ok(id) => id,
            Err(e) => {
                self.failure = Some(e.to_string());
                parent
            }
        }
    }

    fn primitive(&mut self, primitive: Primitive) {
        self.add(NodeKind::Draw(primitive));
    }
    fn visible(&self, b: Box2) -> bool {
        self.scope().1.intersect(b).valid()
    }
    fn clip(&mut self, b: Box2, r: f64) {
        let bounds = self.scope().1.intersect(b);
        let node = self.add(NodeKind::Clip(Clip::RoundedRect(
            b.rect(),
            CornerRadii::uniform(r),
        )));
        self.stack.push((node, bounds));
    }
    fn pop(&mut self) {
        self.stack.pop();
    }
    fn fill(&mut self, b: Box2, r: f64, c: Ink) {
        if self.visible(b) {
            self.primitive(Primitive::Fill(
                b.rect(),
                CornerRadii::uniform(r),
                Brush::Solid(c),
            ));
        }
    }
    fn stroke(&mut self, b: Box2, r: f64, width: f64, c: Ink) {
        if self.visible(b) {
            self.primitive(Primitive::Stroke(
                b.rect(),
                CornerRadii::uniform(r),
                width,
                Brush::Solid(c),
            ));
        }
    }
    fn gradient(&mut self, b: Box2, r: f64, from: Ink, to: Ink) {
        if self.visible(b) {
            self.primitive(Primitive::Fill(
                b.rect(),
                CornerRadii::uniform(r),
                Brush::LinearGradient(
                    Point::new(b.x, b.y),
                    Point::new(b.x, b.y + b.h),
                    vec![
                        ColorStop {
                            position: 0.,
                            color: from,
                        },
                        ColorStop {
                            position: 1.,
                            color: to,
                        },
                    ],
                ),
            ));
        }
    }
    fn blur(&mut self, b: Box2, r: f64, sigma: f64) {
        if self.visible(b) {
            self.primitive(Primitive::BackdropBlur {
                rect: b.rect(),
                radii: CornerRadii::uniform(r),
                sigma,
            });
        }
    }
    fn image(&mut self, b: Box2, key: &str) {
        if !self.visible(b) || key.is_empty() {
            return;
        }
        self.out.images.push(Resource {
            key: key.into(),
            width: b.w,
            height: b.h,
        });
        if let Some(img) = self.images.get(key) {
            self.primitive(Primitive::Image(b.rect(), img.clone()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxiview::window::FrameKind;
    #[test]
    fn draw_visible_scene_and_request_assets() {
        let mut fonts = TextSystem::without_system_fonts();
        for name in ["WebsiteSans", "WebsiteMono", "WebsiteCJK"] {
            let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join(format!("../assets/fonts/{name}.ttf"));
            fonts.register_font(std::fs::read(file).unwrap()).unwrap();
        }
        let state = Rc::new(RefCell::new(Model {
            data: serde_json::json!({"active":true}),
            ..Default::default()
        }));
        let mut site = Site {
            fonts,
            state: state.clone(),
        };
        site.paint(
            FrameTiming {
                kind: FrameKind::Vsync,
                predicted_presentation_timestamp: std::time::Duration::from_millis(30),
                refresh_interval: std::time::Duration::from_millis(16),
            },
            PhysicalSize {
                width: 1440,
                height: 950,
            },
            1.,
        )
        .unwrap();
        let data = state.borrow();
        assert!(data.output.images.len() >= 5);
        assert!(data.output.animate);
    }
}
