//! Responsive layout and direct oxiview Scene draws in logical points.
//! The host supplies content, input state and decoded resources. All positions
//! are computed here. The same hit rectangles drive browser interaction.
mod art;
mod chrome;
mod home;
mod library;
mod overlay;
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
    scroll: f64,
    height: f64,
    images: Vec<Resource>,
    hits: Vec<(Box2, String)>,
    anchors: HashMap<String, f64>,
    scrollers: Vec<(Box2, String, f64, bool)>,
    reveal: Option<(String, f64)>,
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
    pub font: Option<Vec<u8>>,
    pub output: Output,
    pub images: HashMap<String, RgbaImage>,
}

pub(crate) struct Site {
    pub fonts: TextSystem,
    pub cache: typography::Layouts,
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
    cache: &'a mut typography::Layouts,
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
        if let Some(bytes) = state.font.take() {
            self.fonts
                .register_font(bytes)
                .map_err(|e| Error::Application(e.to_string()))?;
            self.cache = typography::Layouts::default();
        }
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
        let light = state.data["light"] == true;
        let key = if light { "field-light" } else { "field-dark" };
        if state.data["home"].is_object() && !state.images.contains_key(key) {
            state.images.insert(key.to_owned(), home::field(light)?);
        }
        let data = &state.data;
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
                data["time"]
                    .as_f64()
                    .unwrap_or(timing.predicted_presentation_timestamp.as_secs_f64())
            },
            hover: data["hover"].as_f64().unwrap_or(0.),
            animate: false,
            fonts: &mut self.fonts,
            cache: &mut self.cache,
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
        p.out.scroll = p.scroll;
        if let Some(reason) = p.failure {
            return Err(Error::Application(reason));
        }
        p.out.animate = p.animate && !reduced && !data["time"].is_number() && data["pause"] != true;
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
        let data = self.data;
        let y = if data["page"].is_object() {
            library::page(self, &data["page"])
        } else {
            home::page(self, &data["home"])
        };
        self.out.height = chrome::footer(self, y.max(self.h - self.scroll - 117.)) + self.scroll;
        chrome::header(self);
        overlay::draw(self);
    }

    fn hit(&mut self, b: Box2, key: &str) {
        if key.is_empty() || !b.valid() {
            return;
        }
        let box_on_screen = b.intersect(self.scope().1);
        if box_on_screen.valid() {
            if self.data["focus"] == key {
                self.stroke(b, 7., 2., self.colors.accent);
            }
            self.out.hits.push((box_on_screen, key.to_owned()));
        }
        self.anchor(key, b.y);
    }

    fn anchor(&mut self, key: &str, y: f64) {
        if !key.is_empty() {
            self.out.anchors.insert(key.into(), y + self.scroll);
        }
    }

    fn hot(&self, key: &str) -> bool {
        !key.is_empty() && (self.data["hot"] == key || self.data["focus"] == key)
    }

    fn pan(&self, key: &str) -> f64 {
        self.data["pan"][key].as_f64().unwrap_or(0.)
    }
    fn horizontal(&mut self, b: Box2, key: &str, max: f64) {
        if max > 0. {
            self.out.scrollers.push((b, key.into(), max, false));
        }
    }
    fn vertical(&mut self, b: Box2, key: &str, max: f64) {
        if max > 0. {
            self.out.scrollers.push((b, key.into(), max, true));
        }
    }

    fn width(&mut self, text: &str, size: f64, weight: u16) -> f64 {
        self.measure(text, size, weight, 100_000., size * 1.35, false)
            .0
    }
    fn link(&mut self, b: Box2, text: &str, key: &str) {
        let size = if self.w <= 560. { 13. } else { 14. };
        let ink = if self.hot(key) {
            self.colors.ink
        } else {
            self.colors.accent
        };
        self.label(Box2::new(b.x, b.y, b.w - 22., b.h), text, size, 550, ink);
        self.icon(
            Box2::new(b.x + b.w - 16., b.y + (b.h - 16.) / 2., 16., 16.),
            "arrow",
            ink,
        );
        self.hit(b, key);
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

impl Output {
    #[cfg(target_arch = "wasm32")]
    pub(crate) fn hit(&self, x: f64, y: f64) -> &str {
        self.hits
            .iter()
            .rev()
            .find(|(b, _)| x >= b.x && x < b.x + b.w && y >= b.y && y < b.y + b.h)
            .map_or("", |(_, key)| key.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxiview::window::FrameKind;
    fn site(data: Value) -> Site {
        let mut fonts = TextSystem::without_system_fonts();
        for name in ["WebsiteSans", "WebsiteMono", "WebsiteCJK"] {
            let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join(format!("../assets/fonts/{name}.ttf"));
            fonts.register_font(std::fs::read(file).unwrap()).unwrap();
        }
        let state = Rc::new(RefCell::new(Model {
            data,
            ..Default::default()
        }));
        Site {
            fonts,
            cache: Default::default(),
            state,
        }
    }

    fn draw(site: &mut Site, width: u32, height: u32) {
        site.paint(
            FrameTiming {
                kind: FrameKind::Vsync,
                predicted_presentation_timestamp: std::time::Duration::from_millis(30),
                refresh_interval: std::time::Duration::from_millis(16),
            },
            PhysicalSize { width, height },
            1.,
        )
        .unwrap();
    }

    #[test]
    fn narrow_detail_title_and_actions_fit() {
        let mut site = site(serde_json::json!({
            "light":true,
            "page":{"kind":"detail","title":"Luminous Precision","heading":"SHOWCASES",
            "lead":"Scrub a simulated telemetry stream, send pulses through a signal graph, and compare frosted and clear glass over a mountain landscape.",
            "blocks":[{"kind":"actions","items":[
                {"text":"Run live demo","action":"run","primary":true},
                {"text":"View source","action":"source"}
            ]}]}
        }));
        draw(&mut site, 320, 720);
        let data = site.state.borrow();
        let anchors = &data.output.anchors;
        assert_eq!(anchors["run"], anchors["source"]);
        assert!(
            (400.0..419.0).contains(&anchors["run"]),
            "action top {}",
            anchors["run"]
        );
    }

    #[test]
    fn draw_visible_scene_and_request_assets() {
        let mut site = site(serde_json::json!({"active":true}));
        draw(&mut site, 1440, 950);
        let data = site.state.borrow();
        assert!(data.output.images.len() >= 5);
        assert!(data.output.animate);
    }
}
