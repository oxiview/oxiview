//! Native scene primitives for the prism, drafting board and material studies.
use crate::ui::*;
use oxiview::style::{Alignment, ContentAlignment, LayoutPatch, Overflow, StylePatch};
use oxiview::window::{BezierPath, Brush, ColorStop, FillRule, Primitive, StrokeStyle};
use oxiview::{Color, CornerRadii, Point, Rect, Signal, View, node};

pub(crate) struct Drawing {
    pub shapes: Vec<Primitive>,
    pub p: LinearPalette,
}
impl Drawing {
    pub(crate) fn new(p: LinearPalette) -> Self {
        Self { shapes: vec![], p }
    }
    pub(crate) fn fill(&mut self, b: [f64; 4], r: f64, c: Color) {
        self.paint(b, r, Brush::Solid(c));
    }
    pub(crate) fn paint(&mut self, b: [f64; 4], r: f64, brush: Brush) {
        self.shapes
            .push(Primitive::Fill(rect(b), CornerRadii::uniform(r), brush));
    }
    pub(crate) fn outline(&mut self, b: [f64; 4], r: f64, c: Color) {
        self.shapes.push(Primitive::Stroke(
            rect(b),
            CornerRadii::uniform(r),
            1.,
            Brush::Solid(c),
        ));
    }
    pub(crate) fn dot(&mut self, x: f64, y: f64, r: f64, c: Color) {
        self.fill([x - r, y - r, 2. * r, 2. * r], r, c);
    }
    pub(crate) fn stroke(&mut self, svg: &str, style: StrokeStyle, c: Color) -> Ui<()> {
        self.shapes.push(Primitive::StrokePath(
            BezierPath::from_svg_path(svg).map_err(err)?,
            style,
            Brush::Solid(c),
        ));
        Ok(())
    }
    pub(crate) fn shape(&mut self, svg: &str, brush: Brush) -> Ui<()> {
        self.shapes.push(Primitive::FillPath(
            BezierPath::from_svg_path(svg).map_err(err)?,
            FillRule::NonZero,
            brush,
        ));
        Ok(())
    }
    pub(crate) fn window(&mut self, b: [f64; 4]) {
        let [x, y, w, h] = b;
        let p = self.p;
        self.fill([x + 3., y + 5., w, h], 7., alpha(p.text_primary, 0.09));
        self.fill(b, 7., p.elevated);
        self.outline(b, 7., p.border_subtle);
        self.fill([x, y + 18., w, 1.], 0., p.border_subtle);
        for (i, c) in [p.error, p.warning_border, p.diff_add_accent]
            .into_iter()
            .enumerate()
        {
            self.dot(x + 10. + i as f64 * 8., y + 9., 2.4, c);
        }
    }
}
fn rect([x, y, w, h]: [f64; 4]) -> Rect {
    Rect::new(x, y, x + w, y + h)
}
pub(crate) fn alpha(c: Color, a: f32) -> Color {
    let mut rgba = c.to_srgb();
    rgba[3] = a;
    Color::from_srgb(rgba)
}
pub(crate) fn stops(a: Color, b: Color) -> Vec<ColorStop> {
    vec![
        ColorStop {
            position: 0.,
            color: a,
        },
        ColorStop {
            position: 1.,
            color: b,
        },
    ]
}
pub(crate) fn gradient(a: Color, b: Color, end: Point) -> Brush {
    Brush::LinearGradient(Point::new(0., 0.), end, stops(a, b))
}
pub(crate) fn artwork(
    dark: Signal<usize>,
    size: [f64; 2],
    draw: impl Fn(&mut Drawing) -> Ui<()> + 'static,
) -> Ui {
    let paint = move |index| {
        let mut d = Drawing::new(LinearPalette::for_dark(index == 1));
        draw(&mut d)?;
        Ok::<_, oxiview::UiError>(d.shapes)
    };
    let initial = paint(dark.get().map_err(err)?)?;
    Ok(node()
        .w(size[0])
        .h(size[1])
        .content(initial)
        .bind_content(move || {
            paint(dark.get()?).map_err(|e| oxiview::ReactiveError::User(e.to_string()))
        })
        .style_patch(StylePatch {
            hit_test: Some(false),
            ..Default::default()
        }))
}
pub(crate) fn centered() -> View {
    node().style_patch(StylePatch {
        overflow: Some(Overflow::Clip),
        layout: LayoutPatch {
            align_items: Some(Alignment::Center),
            justify_content: Some(ContentAlignment::Center),
            ..Default::default()
        },
        ..Default::default()
    })
}
pub(crate) fn prism(dark: Signal<usize>) -> Ui {
    artwork(dark, [24., 24.], |d| {
        let p = d.p;
        d.shape(
            "M1 13 L12 6 L23 13 L12 21 Z",
            Brush::Solid(p.accent_pressed),
        )?;
        d.shape(
            "M1 10 L12 3 L23 10 L12 17 Z",
            gradient(p.accent_hover, p.accent, Point::new(24., 20.)),
        )?;
        d.stroke(
            "M2 10 L12 16 L22 10",
            StrokeStyle::round(1.2),
            alpha(p.on_accent, 0.7),
        )
    })
}
pub(crate) fn hero(dark: Signal<usize>) -> Ui {
    let board = artwork(dark, [900., 210.], blueprint)?;
    let overlay = |x, y, v: View| {
        v.style_patch(patch(LayoutPatch {
            position: Some(oxiview::style::Position::Absolute),
            inset: Some(oxiview::style::Edges {
                left: px(x),
                top: px(y),
                ..oxiview::style::Edges::all(oxiview::style::Length::Auto)
            }),
            ..Default::default()
        }))
    };
    let board = board
        .style_patch(patch(LayoutPatch {
            position: Some(oxiview::style::Position::Relative),
            flex_shrink: Some(0.),
            ..Default::default()
        }))
        .child(overlay(
            37.,
            34.,
            label("BEZIER STUDIO", TypeRole::CaptionXs),
        ))
        .child(overlay(
            37.,
            145.,
            label("Curve geometry", TypeRole::HeadlineLg),
        ))
        .child(overlay(38., 173., note("Cubic path   /   2 handles")))
        .child(overlay(723., 75., label("Aa", TypeRole::DisplayLg)))
        .child(overlay(
            719.,
            144.,
            label("TYPE BASELINE", TypeRole::CaptionXs),
        ));
    Ok(centered()
        .theme_type("hero")
        .h(210.)
        .child(board)
        .on_setup(|tree, id| {
            let board = tree.children(id)?[0];
            tree.set_scroll_content_extent(id, oxiview::Size::default())?;
            tree.add_scroll_listener(id, move |state, tree| {
                let scale = (state.viewport.width() / 900.).clamp(0.01, 1.);
                if (tree.style(board)?.scale - scale).abs() > 0.0001 {
                    let mut style = tree.style(board)?.clone();
                    style.scale = scale;
                    style.transform_origin = oxiview::TransformOrigin::CENTER;
                    tree.set_style(board, style)?;
                }
                Ok(())
            })
        }))
}
fn blueprint(d: &mut Drawing) -> Ui<()> {
    let p = d.p;
    let glow = Point::new(450., 95.);
    d.paint(
        [0., 0., 900., 210.],
        12.,
        Brush::RadialGradient {
            start_center: glow,
            start_radius: 0.,
            end_center: glow,
            end_radius: 520.,
            stops: stops(alpha(p.accent, 0.29), alpha(p.accent_container, 0.3)),
        },
    );
    for x in (18..900).step_by(32) {
        d.stroke(
            &format!("M{x} 0v210"),
            StrokeStyle::round(0.65).dashed(2., 4.),
            alpha(p.accent, 0.34),
        )?;
    }
    for y in (12..210).step_by(32) {
        d.stroke(
            &format!("M0 {y}h900"),
            StrokeStyle::round(0.65).dashed(2., 4.),
            alpha(p.accent, 0.34),
        )?;
    }
    for (x, y) in [(344., 80.), (556., 130.)] {
        d.stroke(
            &format!("M{x} 0v210 M0 {y}h900"),
            StrokeStyle::round(0.85).dashed(6., 4.),
            alpha(p.accent, 0.38),
        )?;
    }
    drafting_prism(d)?;
    draw_curve(d)?;
    swatches_and_ruler(d)
}
fn drafting_prism(d: &mut Drawing) -> Ui<()> {
    let p = d.p;
    for (y, opacity) in [(12., 0.18), (6., 0.42), (0., 1.0)] {
        let outline = format!("M43 {} l43 -23 45 23 -45 24 Z", 95. + y);
        let paint = Brush::LinearGradient(
            Point::new(43., 69.),
            Point::new(131., 124.),
            stops(
                alpha(p.accent_hover, opacity),
                alpha(p.accent_pressed, opacity),
            ),
        );
        d.shape(&outline, paint)?;
        d.stroke(&outline, StrokeStyle::round(1.), alpha(p.on_accent, 0.65))?;
    }
    d.stroke(
        "M43 95l43 2 45-2 M86 72v47",
        StrokeStyle::round(0.7),
        alpha(p.on_accent, 0.65),
    )
}
fn draw_curve(d: &mut Drawing) -> Ui<()> {
    let p = d.p;
    d.window([211., 22., 358., 164.]);
    for i in 0..7 {
        let y = 55. + f64::from(i) * 18.;
        d.fill([229., y, 321., 0.65], 0., p.border_subtle);
    }
    for i in 0..13 {
        d.fill(
            [230. + f64::from(i) * 26., 50., 0.65, 122.],
            0.,
            p.border_subtle,
        );
    }
    d.stroke(
        "M239 148 C291 148 295 71 354 86 S452 168 523 52 L523 164 L239 164 Z",
        StrokeStyle::round(0.5),
        p.accent_container,
    )?;
    d.shape(
        "M239 148 C291 148 295 71 354 86 S452 168 523 52 L523 164 L239 164 Z",
        gradient(
            alpha(p.accent, 0.5),
            alpha(p.accent, 0.04),
            Point::new(0., 174.),
        ),
    )?;
    d.stroke(
        "M239 148 C291 148 295 71 354 86 S452 168 523 52",
        StrokeStyle::round(3.),
        p.accent,
    )?;
    d.stroke(
        "M295 71 L413 101",
        StrokeStyle::round(1.).dashed(3., 2.),
        p.accent_hover,
    )?;
    for (x, y) in [
        (239., 148.),
        (295., 71.),
        (354., 86.),
        (413., 101.),
        (523., 52.),
    ] {
        d.dot(x, y, 4.2, p.accent);
        d.dot(x, y, 2.3, p.elevated);
    }
    Ok(())
}
fn swatches_and_ruler(d: &mut Drawing) -> Ui<()> {
    let p = d.p;
    for (i, c) in [p.accent_pressed, p.accent, p.accent_hover]
        .into_iter()
        .enumerate()
    {
        let x = 532. + i as f64 * 19.;
        let y = 92. - i as f64 * 17.;
        d.fill([x + 3., y + 5., 84., 79.], 7., alpha(p.text_primary, 0.12));
        let b = [x, y, 84., 79.];
        d.shapes.push(Primitive::BackdropBlur {
            rect: rect(b),
            radii: CornerRadii::uniform(7.),
            sigma: 5.,
        });
        d.fill(b, 7., alpha(p.elevated, 0.82));
        d.outline(b, 7., alpha(p.on_accent, 0.48));
        d.fill([x + 5., y + 5., 74., 51.], 4., c);
        d.fill([x + 9., y + 65., 37., 3.], 1.5, p.border_strong);
    }
    d.stroke(
        "M701 118h120 M701 87h120",
        StrokeStyle::round(0.85).dashed(5., 3.),
        p.accent,
    )?;
    for i in 0..23 {
        d.fill(
            [
                702. + f64::from(i) * 5.,
                127.,
                1.,
                if i % 5 == 0 { 8. } else { 4. },
            ],
            0.,
            p.text_muted,
        );
    }
    Ok(())
}
pub(crate) fn materials(dark: Signal<usize>) -> Ui {
    artwork(dark, [520., 126.], |d| {
        let p = d.p;
        let center = Point::new(193., 48.);
        let colors = stops(p.accent_hover, p.accent_container);
        d.paint(
            [0., 8., 114., 102.],
            10.,
            gradient(p.accent, p.accent_container, Point::new(110., 110.)),
        );
        d.paint(
            [130., 8., 114., 102.],
            10.,
            Brush::RadialGradient {
                start_center: center,
                start_radius: 0.,
                end_center: center,
                end_radius: 70.,
                stops: colors.clone(),
            },
        );
        d.paint(
            [260., 8., 114., 102.],
            10.,
            Brush::SweepGradient {
                center: Point::new(317., 60.),
                start_angle: 0.,
                end_angle: std::f64::consts::TAU,
                stops: colors,
            },
        );
        for i in 0..10 {
            d.fill(
                [392. + i as f64 * 12., 8., 12., 102.],
                0.,
                [p.accent, p.diff_add_accent, p.warning_border][i % 3],
            );
        }
        let b = [398., 32., 105., 55.];
        d.shapes.push(Primitive::BackdropBlur {
            rect: rect(b),
            radii: CornerRadii::uniform(8.),
            sigma: 12.,
        });
        d.fill(b, 8., alpha(p.elevated, 0.3));
        d.outline(b, 8., alpha(p.on_accent, 0.8));
        Ok(())
    })
}
