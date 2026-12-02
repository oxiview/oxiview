//! Translates SVG path data into absolute Bézier commands in the path's local coordinate space.

mod arc;
mod lexer;

use self::{arc::ArcSpec, lexer::Lexer};
use crate::{BezierPath, Error, PathCommand, Point};

impl BezierPath {
    /// Parses an SVG `d` attribute in local logical points, before any view-box transform.
    /// Accepts absolute and relative commands, including smooth curves and elliptical arcs.
    /// Arcs are approximated by cubic segments. Empty data produces an empty path.
    ///
    /// # Errors
    /// Returns [`Error::InvalidPath`] for malformed syntax, missing arguments, or
    /// coordinates that cannot be represented as finite values.
    pub fn from_svg_path(data: &str) -> Result<Self, Error> {
        let mut input = Lexer::new(data);
        let mut path = Contour::default();
        let mut implicit = None;
        while !input.is_empty() {
            let command = input.command().or(implicit).ok_or(Error::InvalidPath)?;
            path.read(command, &mut input)?;
            implicit = match command {
                b'M' => Some(b'L'),
                b'm' => Some(b'l'),
                b'Z' | b'z' => None,
                _ => Some(command),
            };
        }
        Self::new(path.commands)
    }
}

#[derive(Default)]
struct Contour {
    commands: Vec<PathCommand>,
    current: Point,
    start: Point,
    // Only the last SVG curve of the same family participates in smooth reflection.
    // Cubics emitted for an arc must never leak their controls into a following S.
    control: Control,
}

#[derive(Default)]
enum Control {
    #[default]
    None,
    Quadratic(Point),
    Cubic(Point),
}

impl Contour {
    fn read(&mut self, command: u8, input: &mut Lexer<'_>) -> Result<(), Error> {
        let verb = command.to_ascii_uppercase();
        let origin = if command.is_ascii_lowercase() {
            self.current
        } else {
            Point::default()
        };
        if verb != b'M' {
            match self.commands.last() {
                None => return Err(Error::InvalidPath),
                // SVG lets the next contour start at the point restored by Z.
                Some(PathCommand::Close) => self.commands.push(PathCommand::MoveTo(self.current)),
                _ => {}
            }
        }
        let segment = match verb {
            b'M' => PathCommand::MoveTo(input.point(origin)?),
            b'L' => PathCommand::LineTo(input.point(origin)?),
            b'H' => PathCommand::LineTo(Point::new(origin.x() + input.number()?, self.current.y())),
            b'V' => PathCommand::LineTo(Point::new(self.current.x(), origin.y() + input.number()?)),
            b'C' | b'S' => {
                let first = match (&self.control, verb) {
                    (_, b'C') => input.point(origin)?,
                    (Control::Cubic(last), _) => reflect(*last, self.current),
                    _ => self.current,
                };
                PathCommand::CubicTo(first, input.point(origin)?, input.point(origin)?)
            }
            b'Q' | b'T' => {
                let control = match (&self.control, verb) {
                    (_, b'Q') => input.point(origin)?,
                    (Control::Quadratic(last), _) => reflect(*last, self.current),
                    _ => self.current,
                };
                PathCommand::QuadTo(control, input.point(origin)?)
            }
            b'A' => {
                let arc = ArcSpec {
                    rx: input.number()?,
                    ry: input.number()?,
                    rotation: input.number()?,
                    large: input.flag()?,
                    sweep: input.flag()?,
                };
                let end = input.point(origin)?;
                arc.append(self.current, end, &mut self.commands)?;
                self.current = end;
                self.control = Control::None;
                return Ok(());
            }
            b'Z' => PathCommand::Close,
            _ => return Err(Error::InvalidPath),
        };
        self.push(segment);
        Ok(())
    }

    fn push(&mut self, segment: PathCommand) {
        (self.current, self.control) = match segment {
            PathCommand::MoveTo(end) => {
                self.start = end;
                (end, Control::None)
            }
            PathCommand::LineTo(end) => (end, Control::None),
            PathCommand::QuadTo(control, end) => (end, Control::Quadratic(control)),
            PathCommand::CubicTo(_, second, end) => (end, Control::Cubic(second)),
            PathCommand::Close => (self.start, Control::None),
        };
        self.commands.push(segment);
    }
}

fn reflect(control: Point, around: Point) -> Point {
    Point::new(
        around.x().mul_add(2.0, -control.x()),
        around.y().mul_add(2.0, -control.y()),
    )
}

#[cfg(test)]
mod tests;
