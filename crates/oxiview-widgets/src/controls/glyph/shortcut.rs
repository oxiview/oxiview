//! Font-independent keycap artwork in a ten-point logical box.

use super::ink::adaptive_ink;
use oxiview_base::{BezierPath, PathCommand, Point};
use oxiview_core::{UiError, View, node};
use oxiview_scene::{Brush, Primitive, StrokeStyle};
use oxiview_style::{LayoutPatch, Length, StylePatch, linear::LinearPalette};

#[derive(Clone, Copy)]
pub(super) enum ShortcutGlyph {
    Command,
    Right,
    Up,
    Left,
    Down,
}

impl ShortcutGlyph {
    pub(super) fn split(label: &str) -> Option<(Self, &str)> {
        match label {
            "→" => Some((Self::Right, "")),
            "↑" => Some((Self::Up, "")),
            "←" => Some((Self::Left, "")),
            "↓" => Some((Self::Down, "")),
            _ => label
                .strip_prefix('⌘')
                .map(|suffix| (Self::Command, suffix)),
        }
    }

    pub(super) fn view(self) -> View {
        node()
            .style_patch(StylePatch {
                hit_test: Some(false),
                layout: LayoutPatch {
                    width: Some(Length::Points(10.)),
                    height: Some(Length::Points(10.)),
                    flex_shrink: Some(0.),
                    ..Default::default()
                },
                ..Default::default()
            })
            .on_setup(move |tree, id| {
                let path = BezierPath::new(self.commands())
                    .map_err(|error| UiError::View(error.to_string()))?;
                let stroke = |palette: LinearPalette| {
                    vec![Primitive::StrokePath(
                        path.clone(),
                        StrokeStyle::round(1.2),
                        Brush::Solid(palette.text_primary),
                    )]
                };
                let ink = adaptive_ink(
                    stroke(LinearPalette::light()),
                    stroke(LinearPalette::dark()),
                );
                tree.mount(id, ink).map(|_| ())
            })
    }

    fn commands(self) -> Vec<PathCommand> {
        use PathCommand::{LineTo, MoveTo};
        let turns = match self {
            Self::Command => return command_outline(),
            Self::Right => 0,
            Self::Up => 1,
            Self::Left => 2,
            Self::Down => 3,
        };
        let p = |x, y| rotated(x, y, turns);
        vec![
            MoveTo(p(1., 5.)),
            LineTo(p(9., 5.)),
            MoveTo(p(5.5, 1.5)),
            LineTo(p(9., 5.)),
            LineTo(p(5.5, 8.5)),
        ]
    }
}

fn rotated(x: f64, y: f64, quarter_turns: u8) -> Point {
    match quarter_turns {
        0 => Point::new(x, y),
        1 => Point::new(y, 10. - x),
        2 => Point::new(10. - x, 10. - y),
        _ => Point::new(10. - y, x),
    }
}

fn command_outline() -> Vec<PathCommand> {
    use PathCommand::{Close, CubicTo, LineTo, MoveTo};
    let mut path = vec![MoveTo(Point::new(7.8, 3.5))];
    // Each arm flows into a three-quarter loop and then into the next arm.
    for turn in 0..4 {
        let p = |x, y| rotated(x, y, turn);
        path.extend([
            LineTo(p(2.2, 3.5)),
            CubicTo(p(1.48, 3.5), p(0.9, 2.92), p(0.9, 2.2)),
            CubicTo(p(0.9, 1.48), p(1.48, 0.9), p(2.2, 0.9)),
            CubicTo(p(2.92, 0.9), p(3.5, 1.48), p(3.5, 2.2)),
        ]);
    }
    path.push(Close);
    path
}
