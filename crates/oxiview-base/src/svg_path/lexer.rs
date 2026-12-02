//! Scans SVG commands, maximal numeric tokens, and single-byte arc flags without allocation.

use crate::{Error, Point};

const SPACE: [char; 4] = [' ', '\t', '\r', '\n'];

pub(super) struct Lexer<'a> {
    rest: &'a str,
}

impl<'a> Lexer<'a> {
    pub(super) fn new(data: &'a str) -> Self {
        Self {
            rest: data.trim_start_matches(SPACE),
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.rest.is_empty()
    }

    pub(super) fn command(&mut self) -> Option<u8> {
        let byte = *self.rest.as_bytes().first()?;
        if !byte.is_ascii_alphabetic() {
            return None;
        }
        self.rest = self.rest[1..].trim_start_matches(SPACE);
        Some(byte)
    }

    pub(super) fn point(&mut self, origin: Point) -> Result<Point, Error> {
        Ok(Point::new(
            origin.x() + self.number()?,
            origin.y() + self.number()?,
        ))
    }

    pub(super) fn flag(&mut self) -> Result<bool, Error> {
        let flag = match self.rest.as_bytes().first() {
            Some(b'0') => false,
            Some(b'1') => true,
            _ => return Err(Error::InvalidPath),
        };
        self.finish_argument(1)?;
        Ok(flag)
    }

    pub(super) fn number(&mut self) -> Result<f64, Error> {
        let bytes = self.rest.as_bytes();
        let mut len = usize::from(matches!(bytes.first(), Some(b'+' | b'-')));
        len += digits(&bytes[len..]);
        if bytes.get(len) == Some(&b'.') {
            len += 1;
            len += digits(&bytes[len..]);
        }
        if matches!(bytes.get(len), Some(b'e' | b'E')) {
            len += 1;
            len += usize::from(matches!(bytes.get(len), Some(b'+' | b'-')));
            len += digits(&bytes[len..]);
        }
        // Only ASCII grammar bytes have advanced len, including on malformed or Unicode input.
        let value = self.rest[..len]
            .parse::<f64>()
            .map_err(|_| Error::InvalidPath)?;
        if !value.is_finite() {
            return Err(Error::InvalidPath);
        }
        self.finish_argument(len)?;
        Ok(value)
    }

    fn finish_argument(&mut self, len: usize) -> Result<(), Error> {
        self.rest = self.rest[len..].trim_start_matches(SPACE);
        if let Some(tail) = self.rest.strip_prefix(',') {
            self.rest = tail.trim_start_matches(SPACE);
            // A comma separates two arguments. Commands and end-of-input cannot follow it.
            if !matches!(
                self.rest.as_bytes().first(),
                Some(b'0'..=b'9' | b'.' | b'+' | b'-')
            ) {
                return Err(Error::InvalidPath);
            }
        }
        Ok(())
    }
}

fn digits(bytes: &[u8]) -> usize {
    bytes.iter().take_while(|b| b.is_ascii_digit()).count()
}
