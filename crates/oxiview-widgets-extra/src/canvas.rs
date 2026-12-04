//! Hybrid retained canvas with a uniform world camera and local scene layers.

mod grid;
mod input;
mod minimap;
pub(crate) mod ui;
mod viewport;
pub use grid::{CanvasGridStyle, paint_grid};
pub use minimap::CanvasMinimapOptions;
pub use viewport::Viewport2D;

use crate::{Error, theme};
use oxiview_base::{Point, Rect, Size};
use oxiview_core::{FocusPolicy, NodeSemantics, SemanticRole, View, component, node};
use oxiview_platform::KeyModifiers;
use oxiview_reactive::{Signal, signal};
use oxiview_scene::{Brush, Primitive};
use oxiview_style::{
    AppearanceMode, Length, Overflow, Style, TransformOrigin, linear::LinearPalette,
};
use std::{ops::RangeInclusive, rc::Rc};

/// How a retained item's layout scales around its world origin.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CanvasPinMode {
    /// Scale the full retained subtree with the world camera.
    #[default]
    ScaleWithZoom,
    /// Keep the item's size in local viewport points.
    ScreenScale,
}

/// A retained child anchored at a world-space origin.
#[must_use]
pub struct CanvasWorldItem {
    /// Position in world points.
    pub origin: Point,
    /// Unscaled logical layout dimensions.
    pub size: Size,
    /// Whether the retained child scales with zoom.
    pub pin_mode: CanvasPinMode,
    /// Child view, mounted once.
    pub view: View,
}
impl CanvasWorldItem {
    /// Mounts a zoom-scaled child at the given world origin.
    pub fn new(origin: Point, size: Size, view: View) -> Self {
        Self {
            origin,
            size,
            view,
            pin_mode: CanvasPinMode::ScaleWithZoom,
        }
    }
    /// Changes how the child scales as the viewport zooms.
    pub fn pin_mode(mut self, mode: CanvasPinMode) -> Self {
        self.pin_mode = mode;
        self
    }
    fn mount(self, camera: Signal<Viewport2D>) -> View {
        node().child(self.view).bind_style(move || {
            let v = camera.get()?;
            let pos = v.world_to_view(self.origin);
            let mut s = ui::absolute(Point::default(), self.size);
            s.transform_origin = TransformOrigin::TOP_LEFT;
            s.transform = oxiview_base::Affine::new([1., 0., 0., 1., pos.x(), pos.y()]);
            if self.pin_mode == CanvasPinMode::ScaleWithZoom {
                s.scale = v.zoom();
            }
            Ok(s)
        })
    }
}

/// Mapping of scroll deltas to camera gestures.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CanvasWheelMode {
    /// Zoom around the last local pointer position.
    #[default]
    ZoomAtPointer,
    /// Pan unless the supplied Control or Meta modifier is held.
    PanAndZoom,
}

type Painter = Box<dyn Fn(Viewport2D, Size, LinearPalette) -> Vec<Primitive>>;
type Marquee = (Signal<Option<Rect>>, Rc<dyn Fn(Rect)>);

/// Builder for a clipped, keyboard-focusable hybrid canvas.
#[must_use]
pub struct InteractiveCanvas {
    viewport: Signal<Viewport2D>,
    limits: RangeInclusive<f64>,
    grid: CanvasGridStyle,
    step: f64,
    bounds: Option<Rect>,
    appearance: Option<Signal<AppearanceMode>>,
    world: Option<Painter>,
    overlay: Option<Painter>,
    items: Vec<CanvasWorldItem>,
    marquee: Option<Marquee>,
    mini: Option<CanvasMinimapOptions>,
    hud: bool,
    label: String,
    wheel: CanvasWheelMode,
    modifiers: Option<Signal<KeyModifiers>>,
}
impl InteractiveCanvas {
    /// Creates a canvas controlled by the supplied world camera.
    pub fn new(viewport: Signal<Viewport2D>) -> Self {
        Self {
            viewport,
            limits: Viewport2D::UNBOUNDED_LIMITS,
            grid: Default::default(),
            step: 24.,
            bounds: None,
            appearance: None,
            world: None,
            overlay: None,
            items: vec![],
            marquee: None,
            mini: None,
            hud: false,
            label: "Canvas".into(),
            wheel: Default::default(),
            modifiers: None,
        }
    }
    /// Sets interactive zoom limits in viewport points per world point.
    pub fn zoom_limits(mut self, v: RangeInclusive<f64>) -> Self {
        self.limits = v;
        self
    }
    /// Selects the background lattice.
    pub fn grid(mut self, v: CanvasGridStyle) -> Self {
        self.grid = v;
        self
    }
    /// Sets the nominal lattice interval in world points.
    pub fn grid_step(mut self, v: f64) -> Self {
        self.step = v;
        self
    }
    /// Sets world bounds used for fitting and minimap normalization.
    pub fn world_bounds(mut self, v: Rect) -> Self {
        self.bounds = Some(v);
        self
    }
    /// Tracks the application's explicit appearance choice.
    pub fn appearance(mut self, v: Signal<AppearanceMode>) -> Self {
        self.appearance = Some(v);
        self
    }
    /// Paints behind retained items. Map world geometry through the camera to local points.
    pub fn paint_world(
        mut self,
        v: impl Fn(Viewport2D, Size, LinearPalette) -> Vec<Primitive> + 'static,
    ) -> Self {
        self.world = Some(Box::new(v));
        self
    }
    /// Paints local viewport primitives above retained children.
    pub fn paint_overlay(
        mut self,
        v: impl Fn(Viewport2D, Size, LinearPalette) -> Vec<Primitive> + 'static,
    ) -> Self {
        self.overlay = Some(Box::new(v));
        self
    }
    /// Mounts interactive retained children at world positions.
    pub fn world_items(mut self, v: Vec<CanvasWorldItem>) -> Self {
        self.items = v;
        self
    }
    /// Publishes the live world rectangle and delivers the final selection on release.
    /// Primary drag selects by default. With modifier input, Shift enables selection.
    pub fn marquee_selection(
        mut self,
        v: Signal<Option<Rect>>,
        done: impl Fn(Rect) + 'static,
    ) -> Self {
        self.marquee = Some((v, Rc::new(done)));
        self
    }
    /// Supplies native modifier state for Shift selection and Control/Meta wheel zoom.
    pub fn modifiers(mut self, v: Signal<KeyModifiers>) -> Self {
        self.modifiers = Some(v);
        self
    }
    /// Sets the scroll gesture mapping.
    pub fn wheel_mode(mut self, v: CanvasWheelMode) -> Self {
        self.wheel = v;
        self
    }
    /// Displays a bottom-right world overview.
    pub fn minimap(mut self, v: CanvasMinimapOptions) -> Self {
        self.mini = Some(v);
        self
    }
    /// Shows the zoom and fit controls.
    pub fn show_hud(mut self, v: bool) -> Self {
        self.hud = v;
        self
    }
    /// Sets the accessible region label.
    pub fn label(mut self, v: impl Into<String>) -> Self {
        self.label = v.into();
        self
    }
    /// Builds the native retained canvas.
    #[must_use = "mount the returned view"]
    pub fn view(self) -> View {
        component(move || self.build().map_err(Error::into_ui_error))
    }
    fn build(self) -> Result<View, Error> {
        let camera = self.viewport;
        let appearance = self.appearance;
        let size = signal(Size::default())?;
        let mut style = Style::default();
        style.layout.width = Length::Percent(1.);
        style.layout.height = Length::Percent(1.);
        style.overflow = Overflow::Clip;
        let controls = input::CameraControls::new(camera, size, self.bounds, self.limits);
        let grid = ui::scene(
            node().style(ui::layer_style()),
            appearance,
            move |size, p| {
                let v = camera.get()?;
                let mut marks = paint_grid(self.grid, v, size, self.step, p);
                if let Some(world) = &self.world {
                    marks.extend(world(v, size, p));
                }
                Ok(marks)
            },
        );
        let root = node()
            .style_patch(ui::layout_patch(style))
            .theme_type("extra-canvas")
            .focusable(FocusPolicy::Tab)
            .semantics(NodeSemantics::new(SemanticRole::Region, self.label));
        let mut content = node()
            .style(ui::layer_style())
            .child(grid)
            .children(self.items.into_iter().map(|i| i.mount(camera)));
        let gestures = self.marquee.clone();
        content = content.child(ui::scene(
            node().style(ui::layer_style()),
            appearance,
            move |s, p| {
                let v = camera.get()?;
                let mut marks = self.overlay.as_ref().map_or_else(Vec::new, |f| f(v, s, p));
                if let Some((selection, _)) = &self.marquee
                    && let Some(rect) = selection.get()?
                {
                    marks.push(Primitive::Stroke(
                        v.world_rect_to_view(rect),
                        Default::default(),
                        1.,
                        Brush::Solid(p.accent),
                    ));
                }
                Ok(marks)
            },
        ));
        if let (Some(mini), Some(bounds)) = (self.mini, self.bounds) {
            content = content.child(mini.view(camera, size, bounds, appearance));
        }
        if self.hud {
            content = content.child(controls.hud());
        }
        let root = input::interactions(
            root,
            content,
            controls.clone(),
            self.wheel,
            self.modifiers,
            gestures,
        );
        Ok(controls
            .keyboard(root)?
            .on_setup(|tree, _| theme::install_theme(tree).map(|_| ())))
    }
}
