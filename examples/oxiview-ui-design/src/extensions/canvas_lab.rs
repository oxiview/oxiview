//! Camera gestures with world geometry and retained pins.
use super::*;
use crate::art::Drawing;
use oxiview::extra::*;
use oxiview::{Point, Rect, Size, Toggle, ToggleKind};

pub(super) fn page(s: &Studio, l: Locale) -> Ui {
    let camera = state(Viewport2D::default())?;
    let grid = state(CanvasGridStyle::Dots)?;
    let selection = state(None)?;
    let enabled = state(true)?;
    let count = state(0_u64)?;
    let appearance = s.appearance_mode;
    let modifiers = s.modifiers;
    let bar = wall(8.)
        .child(choice(
            l.tr("Grid", "网格"),
            grid,
            [
                (CanvasGridStyle::Dots, l.tr("Dots", "点阵")),
                (CanvasGridStyle::Lines, l.tr("Lines", "线条")),
                (CanvasGridStyle::Crosses, l.tr("Crosses", "十字")),
                (CanvasGridStyle::None, l.tr("None", "无")),
            ],
            294.,
        )?)
        .child(button(l.tr("Reset Camera", "重置相机"), move || {
            let _ = camera.set(Default::default());
        }))
        .child(live(move || {
            let v = camera.get()?;
            Ok(format!(
                "{}   x {:.0}   y {:.0}",
                v.format_percent(),
                v.pan().x(),
                v.pan().y()
            ))
        }));
    let canvas = changing(
        move || grid.get(),
        move |style| {
            let card = panel()
                .child(heading(l.tr("Orbital station", "轨道站")))
                .child(Toggle::default().bound_view(
                    l.tr("Telemetry", "遥测"),
                    font(TypeRole::LabelSm),
                    ToggleKind::Switch,
                    enabled,
                ))
                .child(button(l.tr("Sample", "采样"), move || {
                    let _ = count.update(|v| *v += 1);
                }))
                .child(live(move || {
                    Ok(format!("{} {}", count.get()?, l.tr("samples", "个样本")))
                }));
            Ok(host(
                InteractiveCanvas::new(camera)
                    .appearance(appearance)
                    .modifiers(modifiers)
                    .grid(style)
                    .show_hud(true)
                    .world_bounds(Rect::new(-120., -80., 800., 520.))
                    .minimap(Default::default())
                    .marquee_selection(selection, move |r| {
                        let _ = selection.set(Some(r));
                    })
                    .paint_world(paint_reticle)
                    .world_items(vec![
                        CanvasWorldItem::new(Point::new(48., 52.), Size::new(162., 176.), card),
                        CanvasWorldItem::new(
                            Point::new(343., 186.),
                            Size::new(84., 22.),
                            badge(l.tr("Origin", "原点")),
                        )
                        .pin_mode(CanvasPinMode::ScreenScale),
                    ])
                    .view(),
                404.,
            ))
        },
    );
    Ok(col(10.).child(bar).child(canvas))
}

fn paint_reticle(
    v: Viewport2D,
    size: Size,
    p: oxiview::style::linear::LinearPalette,
) -> Vec<oxiview::window::Primitive> {
    let mut d = Drawing::new(p);
    let c = v.world_to_view(Point::new(360., 180.));
    for radius in [34., 70., 108.] {
        let r = radius * v.zoom();
        if ring_intersects_viewport(c, r, size) {
            d.outline([c.x() - r, c.y() - r, r * 2., r * 2.], r, p.accent);
        }
    }
    let span = 150. * v.zoom();
    let x0 = (c.x() - span).max(-2.);
    let x1 = (c.x() + span).min(size.width() + 2.);
    if x1 > x0 && c.y() >= -2. && c.y() <= size.height() + 2. {
        d.fill([x0, c.y(), x1 - x0, 1.], 0., p.border_strong);
    }
    let y0 = (c.y() - span).max(-2.);
    let y1 = (c.y() + span).min(size.height() + 2.);
    if y1 > y0 && c.x() >= -2. && c.x() <= size.width() + 2. {
        d.fill([c.x(), y0, 1., y1 - y0], 0., p.border_strong);
    }
    d.shapes
}

fn ring_intersects_viewport(c: Point, radius: f64, size: Size) -> bool {
    if !(size.width() > 0. && size.height() > 0.) {
        return true;
    }
    let nearest_x = c.x().clamp(0., size.width());
    let nearest_y = c.y().clamp(0., size.height());
    let min_dist = (c.x() - nearest_x).hypot(c.y() - nearest_y);
    let max_dx = c.x().abs().max((c.x() - size.width()).abs());
    let max_dy = c.y().abs().max((c.y() - size.height()).abs());
    let max_dist = max_dx.hypot(max_dy);
    radius + 2. >= min_dist && radius - 2. <= max_dist
}
