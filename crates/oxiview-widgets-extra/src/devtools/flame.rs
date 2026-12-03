//! Interactive time profiler with synchronized geometry, labels and inspection.

mod geometry;
use super::{FlameSpan, FlameTrace, diff::column, state};
use crate::{Error, canvas::ui, palette::SeriesPalette, theme};
use geometry::{FrameWindow, percent, time};
use oxiview_base::{CornerRadii, Point, Rect, Size};
use oxiview_core::{
    Action, FocusPolicy, NodeSemantics, PointerEventKind, SemanticRole, UiError, View, component,
    node,
};
use oxiview_platform::{KeyCode, LogicalKey, PointerButton};
use oxiview_reactive::{ReactiveError, Signal, signal};
use oxiview_scene::{Brush, Primitive};
use oxiview_style::{
    AppearanceMode, Length, Overflow, Style,
    linear::{LinearPalette, TypeRole},
};
use std::rc::Rc;

/// Vertical stack orientation.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum FlameLayout {
    /// Root at the top, callees below.
    #[default]
    IcicleTopDown,
    /// Root at the bottom, callees above.
    FlameBottomUp,
}
/// Native profiler with zoom, search and keyboard traversal.
#[must_use]
pub struct Flamegraph {
    trace: FlameTrace,
    focus: Option<Signal<Option<String>>>,
    selection: Option<Signal<Option<String>>>,
    query: Option<Signal<String>>,
    direction: Option<Signal<FlameLayout>>,
    appearance: Option<Signal<AppearanceMode>>,
    height: f64,
    toolbar: bool,
    label: String,
}
impl Flamegraph {
    /// Creates an icicle inspector for a validated trace.
    pub fn new(trace: FlameTrace) -> Self {
        Self {
            trace,
            focus: None,
            selection: None,
            query: None,
            direction: None,
            appearance: None,
            height: 22.,
            toolbar: true,
            label: "Flamegraph".into(),
        }
    }
    /// Controls whether the built-in search and layout toolbar is rendered.
    pub fn show_toolbar(mut self, v: bool) -> Self {
        self.toolbar = v;
        self
    }
    /// Binds the identifier filling the horizontal time axis.
    pub fn focused_span(mut self, v: Signal<Option<String>>) -> Self {
        self.focus = Some(v);
        self
    }
    /// Binds the inspected frame identifier.
    pub fn selected_span(mut self, v: Signal<Option<String>>) -> Self {
        self.selection = Some(v);
        self
    }
    /// Binds case-insensitive label and category search.
    pub fn search_query(mut self, v: Signal<String>) -> Self {
        self.query = Some(v);
        self
    }
    /// Binds the live vertical stack direction.
    pub fn layout_direction(mut self, v: Signal<FlameLayout>) -> Self {
        self.direction = Some(v);
        self
    }
    /// Binds the application's explicit window appearance.
    pub fn appearance(mut self, v: Signal<AppearanceMode>) -> Self {
        self.appearance = Some(v);
        self
    }
    /// Sets stack row height in local logical points.
    pub fn row_height(mut self, v: f64) -> Self {
        if v.is_finite() && v > 1. {
            self.height = v;
        }
        self
    }
    /// Sets the accessible region label.
    pub fn label(mut self, v: impl Into<String>) -> Self {
        self.label = v.into();
        self
    }
    /// Builds the native profiler.
    #[must_use = "mount the returned view"]
    pub fn view(self) -> View {
        component(move || self.build().map_err(Error::into_ui_error))
    }
    fn build(self) -> Result<View, Error> {
        let m = Model {
            trace: Rc::new(self.trace),
            focus: state(self.focus, None)?,
            selection: state(self.selection, None)?,
            query: state(self.query, String::new())?,
            direction: state(self.direction, FlameLayout::IcicleTopDown)?,
            hover: signal(None)?,
            size: signal(Size::default())?,
            height: self.height,
        };
        let mut root = column()
            .focusable(FocusPolicy::Tab)
            .semantics(NodeSemantics::new(SemanticRole::Region, self.label));
        root = m.keyboard(root)?;
        let mut s = Style::default();
        s.layout.width = Length::Percent(1.);
        s.layout.height = Length::Points((m.trace.max_depth() as f64 + 1.) * m.height);
        s.layout.flex_shrink = 0.;
        s.overflow = Overflow::Clip;
        let painter = m.clone();
        let canvas = ui::scene(
            node().style(ui::layer_style()),
            self.appearance,
            move |size, p| painter.paint(size, p),
        );
        let size = m.size;
        let mut surface = node().style(s).child(canvas).on_setup(move |tree, id| {
            tree.set_scroll_content_extent(id, Size::default())?;
            tree.add_scroll_listener(id, move |state, _| {
                size.set_if_changed(state.viewport)
                    .map_err(Error::from)
                    .map_err(Error::into_ui_error)?;
                Ok(())
            })
        });
        for (i, span) in m.trace.spans.iter().enumerate() {
            let model = m.clone();
            let label =
                ui::label(&span.label, TypeRole::CodeSm, "extra-text").bind_style(move || {
                    let win = model.window()?;
                    let size = model.size.get()?;
                    let rect = win.rect(&model.trace.spans[i], size);
                    let [l, t, r, _] = rect.edges();
                    let mut style = ui::absolute(
                        Point::new(l + 3., t),
                        Size::new((r - l - 6.).max(0.), model.height),
                    );
                    style.hit_test = false;
                    style.overflow = Overflow::Clip;
                    if r - l < 38. {
                        style.layout.display = oxiview_style::Display::None;
                    }
                    Ok(style)
                });
            surface = surface.child(label);
        }
        let hit = m.clone();
        surface = surface.on_pointer(move |e, _, _| {
            if e.kind == PointerEventKind::Leave {
                let _ = hit.hover.set(None);
                return;
            }
            if !matches!(e.kind, PointerEventKind::Move | PointerEventKind::Down) {
                return;
            }
            if let (Ok(win), Ok(size)) = (hit.window(), hit.size.get()) {
                let i = hit
                    .trace
                    .spans
                    .iter()
                    .rposition(|s| win.contains(s, size, e.local_position));
                let _ = hit.hover.set_if_changed(i);
                if e.kind == PointerEventKind::Down
                    && e.button == Some(PointerButton::Primary)
                    && let Some(i) = i
                {
                    hit.select(i, true);
                }
            }
        });
        let scroller = oxiview_widgets::ScrollArea::default().vertical("Trace frames", surface)?;
        if self.toolbar {
            root = root.child(m.toolbar());
        }
        Ok(root
            .child(m.ruler())
            .child(scroller)
            .child(m.footer())
            .on_setup(|t, _| theme::install_theme(t).map(|_| ())))
    }
}
#[derive(Clone)]
struct Model {
    trace: Rc<FlameTrace>,
    focus: Signal<Option<String>>,
    selection: Signal<Option<String>>,
    query: Signal<String>,
    direction: Signal<FlameLayout>,
    hover: Signal<Option<usize>>,
    size: Signal<Size>,
    height: f64,
}
impl Model {
    fn window(&self) -> Result<FrameWindow, ReactiveError> {
        Ok(FrameWindow::new(
            &self.trace,
            self.focus.get()?.as_deref(),
            self.direction.get()?,
            self.height,
        ))
    }
    fn select(&self, i: usize, zoom: bool) {
        let id = Some(self.trace.spans[i].id.clone());
        let _ = self.selection.set_if_changed(id.clone());
        if zoom {
            let _ = self.focus.set_if_changed(id);
        }
    }
    fn paint(&self, size: Size, p: LinearPalette) -> Result<Vec<Primitive>, ReactiveError> {
        let win = self.window()?;
        let query = self.query.get()?.to_lowercase();
        let selection = self.selection.get()?;
        let colors = SeriesPalette::for_palette(p);
        let mut marks = vec![];
        for (s, &slot) in self.trace.spans.iter().zip(&self.trace.category_slots) {
            let rect = win.rect(s, size);
            if rect.size().width() <= 0. {
                continue;
            }
            let matched = !query.is_empty() && s.matches(&query);
            let dim = (!query.is_empty() && !matched) || win.ancestor(s);
            let brush = Brush::Solid(colors.fill_tint(slot, if dim { 0.20 } else { 0.66 }));
            let radii = CornerRadii::uniform(2.);
            marks.push(Primitive::Fill(rect, radii, brush));
            if matched {
                marks.push(Primitive::Stroke(rect, radii, 1., Brush::Solid(p.accent)));
            }
            if selection.as_deref() == Some(&s.id) {
                marks.push(Primitive::Stroke(
                    rect,
                    radii,
                    1.,
                    Brush::Solid(p.text_primary),
                ));
            }
        }
        Ok(marks)
    }
    fn toolbar(&self) -> View {
        let focus = self.focus;
        let layout = self.direction;
        node()
            .theme_type("extra-strip")
            .child(
                oxiview_widgets::TextField::default()
                    .with_placeholder("Search frames")
                    .bound_view("Search frames", Default::default(), self.query),
            )
            .child(ui::button("Reset Zoom", move || {
                let _ = focus.set(None);
            }))
            .child(ui::button("Flip layout", move || {
                if let Ok(v) = layout.get() {
                    let _ = layout.set(match v {
                        FlameLayout::IcicleTopDown => FlameLayout::FlameBottomUp,
                        FlameLayout::FlameBottomUp => FlameLayout::IcicleTopDown,
                    });
                }
            }))
    }
    fn footer(&self) -> View {
        let inspector = self.clone();
        let matched = self.clone();
        let mut style = Style::default();
        style.layout.column_gap = Length::Points(12.);
        node()
            .theme_type("extra-strip")
            .style_patch(ui::layout_patch(style))
            .child(
                ui::label("", TypeRole::TabularSm, "extra-text")
                    .bind_text(move || inspector.inspect()),
            )
            .child(
                ui::label("", TypeRole::TabularSm, "extra-muted").bind_text(move || {
                    let q = matched.query.get()?;
                    if q.is_empty() {
                        return Ok(String::new());
                    }
                    let t = matched.trace.matched_time_us(&q);
                    Ok(format!(
                        "Matched {} ({:.1}%)",
                        time(t),
                        percent(t, matched.trace.total_duration_us())
                    ))
                }),
            )
    }
    fn ruler(&self) -> View {
        let mut row = node().theme_type("extra-strip");
        for i in 0..4 {
            let model = self.clone();
            let mut s = Style::default();
            s.layout.width = Length::Percent(0.25);
            row = row.child(
                ui::label("", TypeRole::TabularSm, "extra-muted")
                    .style(s)
                    .bind_text(move || {
                        let win = model.window()?;
                        Ok(time(win.start + f64::from(i) * 0.25 * win.duration))
                    }),
            );
        }
        row
    }
    fn inspect(&self) -> Result<String, ReactiveError> {
        let i = self
            .hover
            .get()?
            .or(self.selection.get()?.and_then(|id| self.trace.index(&id)));
        let Some(s) = i.and_then(|i| self.trace.spans.get(i)) else {
            return Ok(format!(
                "Trace total {}",
                time(self.trace.total_duration_us())
            ));
        };
        Ok(format!(
            "{} · {}   Total: {} ({:.1}%)   Self: {}   {}",
            s.label,
            s.category,
            time(s.duration_us),
            percent(s.duration_us, self.trace.total_duration_us()),
            time(s.self_us.unwrap_or(0.)),
            s.detail.as_deref().unwrap_or("")
        ))
    }
    fn keyboard(&self, mut root: View) -> Result<View, UiError> {
        let mut keys = vec![];
        for (id, key) in [
            ("previous", KeyCode::ArrowLeft),
            ("next", KeyCode::ArrowRight),
            ("child", KeyCode::ArrowDown),
            ("parent", KeyCode::ArrowUp),
            ("zoom", KeyCode::Enter),
            ("reset", KeyCode::Escape),
        ] {
            keys.push((id, LogicalKey::Named(key)));
            let model = self.clone();
            root = root.on_action(Action::new(id, id), move |_, _, _| model.navigate(id));
        }
        Ok(root.keymap(ui::keys(keys)?))
    }
    fn navigate(&self, id: &str) {
        if id == "reset" {
            let _ = self.focus.set(None);
            return;
        }
        let current = self
            .selection
            .get()
            .ok()
            .flatten()
            .and_then(|s| self.trace.index(&s));
        let Some(i) = current else {
            if let Some(&i) = self.trace.roots.first() {
                self.select(i, id == "zoom");
            }
            return;
        };
        let parent = self.trace.parents[i];
        let target = match id {
            "zoom" => Some(i),
            "parent" => parent,
            "child" => self.trace.children[i].first().copied(),
            _ => {
                let siblings = parent.map_or(&self.trace.roots, |p| &self.trace.children[p]);
                siblings
                    .iter()
                    .position(|&n| n == i)
                    .and_then(|p| {
                        if id == "next" {
                            siblings.get(p + 1)
                        } else {
                            p.checked_sub(1).and_then(|j| siblings.get(j))
                        }
                    })
                    .copied()
            }
        };
        if let Some(t) = target {
            self.select(t, id == "zoom");
        }
    }
}
