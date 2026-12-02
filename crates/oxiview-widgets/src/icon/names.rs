//! Defines Linear Precision icon centerlines on a 16-point square grid.

use oxiview_base::{BezierPath, Error};
use std::sync::LazyLock;

// Each entry supplies its public name, geometry, and place in the catalog test together.
macro_rules! icon_catalog {
    ($( $(#[$doc:meta])* $name:ident => $path:expr, )+) => {
        /// A built-in Linear Precision symbol drawn in a 16 × 16 logical-point view box.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum IconName {
            $( $(#[$doc])* $name, )+
        }

        impl IconName {
            pub(super) fn path(self) -> Result<BezierPath, Error> {
                match self {
                    $(Self::$name => {
                        static PATH: LazyLock<Result<BezierPath, Error>> =
                            LazyLock::new(|| BezierPath::from_svg_path($path));
                        PATH.clone()
                    },)+
                }
            }

            #[cfg(test)]
            const ALL: &[Self] = &[$(Self::$name,)+];
        }
    };
}

icon_catalog! {
    /// A magnifying glass.
    Search => "M11.25 6.75a4.5 4.5 0 1 1-9 0a4.5 4.5 0 1 1 9 0z M10 10l4 4",
    /// A check mark.
    Check => "M2.5 8.25l3.75 3.5L13.5 4.25",
    /// A horizontal subtraction mark.
    Minus => "M3 8h10",
    /// An addition mark.
    Plus => "M3 8h10 M8 3v10",
    /// A diagonal cross.
    Close => "M3.5 3.5l9 9 M12.5 3.5l-9 9",
    /// A circled exclamation mark.
    AlertCircle => concat!(
        "M14.25 8a6.25 6.25 0 1 1-12.5 0a6.25 6.25 0 1 1 12.5 0z ",
        "M8 4.75v3.5 M8 10.75v.25",
    ),
    /// An exclamation mark in a warning triangle.
    AlertTriangle => concat!(
        "M7 2.75q1-1.75 2 0l5.25 9.5q.75 1.5-1 1.5H2.75q-1.75 0-1-1.5z ",
        "M8 6.25v2.5 M8 11v.25",
    ),
    /// A circled information mark.
    Info => concat!(
        "M14.25 8a6.25 6.25 0 1 1-12.5 0a6.25 6.25 0 1 1 12.5 0z ",
        "M8 5v.25 M8 7.75v3.5",
    ),
    /// A left-pointing chevron.
    ChevronLeft => "M10 3.5L5.5 8l4.5 4.5",
    /// A right-pointing chevron.
    ChevronRight => "M6 3.5L10.5 8 6 12.5",
    /// An upward-pointing chevron.
    ChevronUp => "M3.5 10L8 5.5l4.5 4.5",
    /// A downward-pointing chevron.
    ChevronDown => "M3.5 6L8 10.5 12.5 6",
    /// A left-pointing arrow.
    ArrowLeft => "M13.5 8h-11 M7 3.5L2.5 8 7 12.5",
    /// A right-pointing arrow.
    ArrowRight => "M2.5 8h11 M9 3.5l4.5 4.5L9 12.5",
    /// An upward-pointing arrow.
    ArrowUp => "M8 13.5v-11 M3.5 7L8 2.5 12.5 7",
    /// A downward-pointing arrow.
    ArrowDown => "M8 2.5v11 M3.5 9L8 13.5 12.5 9",
    /// A folder with a raised tab.
    Folder => "M1.75 4.25q0-1.5 1.5-1.5h3L8 4.5h4.75q1.5 0 1.5 1.5v5.75q0 1.5-1.5 1.5h-9.5q-1.5 0-1.5-1.5z",
    /// A document with a folded corner.
    File => "M9 1.75H4.25q-1 0-1 1v10.5q0 1 1 1h7.5q1 0 1-1V5.5z M9 1.75V5.5h3.75",
    /// Two overlapping sheets.
    Copy => concat!(
        "M5.75 7.25q0-1.5 1.5-1.5h5.5q1.5 0 1.5 1.5v5.5q0 1.5-1.5 1.5h-5.5q-1.5 0-1.5-1.5z ",
        "M3.25 10.25q-1.5 0-1.5-1.5v-5.5q0-1.5 1.5-1.5h5.5q1.5 0 1.5 1.5",
    ),
    /// A clipboard with a top clip.
    Clipboard => concat!(
        "M5.5 3.25H4.25q-1.25 0-1.25 1.25V13q0 1.25 1.25 1.25h7.5Q13 14.25 13 13V4.5q0-1.25-1.25-1.25H10.5 ",
        "M6.5 1.75h3q1 0 1 1v1q0 1-1 1h-3q-1 0-1-1v-1q0-1 1-1z",
    ),
    /// Three horizontal adjustment sliders.
    Sliders => "M2 3.5h12 M5.5 1.75v3.5 M2 8h12 M10.5 6.25v3.5 M2 12.5h12 M6.5 10.75v3.5",
    /// The four-loop Command key symbol.
    Command => "M5.75 5.75h-2a2 2 0 1 1 2-2v8.5a2 2 0 1 1-2-2h8.5a2 2 0 1 1-2 2v-8.5a2 2 0 1 1 2 2z",
    /// A four-point sparkle with a smaller glint.
    Sparkles => concat!(
        "M6.5 3q.75 4.75 5.25 5.75Q7.25 9.75 6.5 14.5 5.75 9.75 1.25 8.75 5.75 7.75 6.5 3z ",
        "M12.5 1.5V5 M10.75 3.25h3.5",
    ),
    /// An arrow leaving the upper-right corner of a square.
    ExternalLink => "M7 2.75H3.5q-1.25 0-1.25 1.25v8.5q0 1.25 1.25 1.25H12q1.25 0 1.25-1.25V9 M9 2.25h4.75V7 M13.75 2.25 7.5 8.5",
    /// A horizontal three-dot menu.
    MoreHorizontal => "M3 7.875v.25 M8 7.875v.25 M13 7.875v.25",
    /// An eye with a circular pupil.
    Eye => "M1.25 8Q4 3.5 8 3.5T14.75 8Q12 12.5 8 12.5T1.25 8z M9.75 8a1.75 1.75 0 1 1-3.5 0a1.75 1.75 0 1 1 3.5 0z",
}

#[cfg(test)]
mod tests {
    use super::IconName;
    use oxiview_base::{PathCommand, Point};
    use oxiview_style::linear::LinearMetrics;

    #[test]
    fn catalog_default_strokes_fit_the_sixteen_point_view_box() {
        let margin = LinearMetrics::ICON_STROKE / 2.0;
        let interior = margin..=16.0 - margin;
        for &name in IconName::ALL {
            let path = name
                .path()
                .unwrap_or_else(|error| panic!("{name:?} has invalid path data: {error}"));
            let mut segments = 0;
            // The control hull and half-stroke margin bound all round caps, joins and curves.
            let check = |point: Point| {
                assert!(
                    interior.contains(&point.x()) && interior.contains(&point.y()),
                    "{name:?} extends outside the stroke-safe view box at {point:?}"
                );
            };
            for command in path.commands() {
                match *command {
                    PathCommand::MoveTo(point) => check(point),
                    PathCommand::LineTo(end) => {
                        check(end);
                        segments += 1;
                    }
                    PathCommand::QuadTo(control, end) => {
                        check(control);
                        check(end);
                        segments += 1;
                    }
                    PathCommand::CubicTo(first, second, end) => {
                        check(first);
                        check(second);
                        check(end);
                        segments += 1;
                    }
                    PathCommand::Close => {}
                }
            }
            assert!(segments > 0, "{name:?} needs drawable geometry");
        }
    }
}
