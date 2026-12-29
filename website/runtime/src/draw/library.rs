//! Responsive document and catalog layout. Positions are in viewport CSS pixels.
//! Only content and current control state arrive from the semantic document.

mod catalog;
mod code;

use super::{Box2, Ink, Paint};
use serde_json::Value;

#[derive(Clone, Copy)]
struct Column {
    x: f64,
    w: f64,
}

impl Column {
    fn rect(self, y: f64, height: f64) -> Box2 {
        Box2::new(self.x, y, self.w, height)
    }

    fn inset(self, pad: f64) -> Self {
        Self {
            x: self.x + pad,
            w: (self.w - 2. * pad).max(1.),
        }
    }
}

trait Fields {
    fn s(&self, key: &str) -> &str;
    fn yes(&self, key: &str) -> bool;
    fn list(&self, key: &str) -> &[Value];
    fn ratio(&self) -> f64;
}

impl Fields for Value {
    fn s(&self, key: &str) -> &str {
        self[key].as_str().unwrap_or_default()
    }

    fn yes(&self, key: &str) -> bool {
        self[key].as_bool().unwrap_or(false)
    }

    fn list(&self, key: &str) -> &[Value] {
        self[key].as_array().map_or(&[], Vec::as_slice)
    }

    fn ratio(&self) -> f64 {
        self["ratio"].as_f64().filter(|r| *r > 0.).unwrap_or(1.74)
    }
}

pub(super) fn tiles(p: &mut Paint<'_>, items: &[Value], y: f64) -> f64 {
    let col = Column {
        x: p.left,
        w: p.wrap,
    };
    catalog::grid(p, items, col, y, false)
}

pub(super) fn source(p: &mut Paint<'_>, b: Box2, data: &Value) -> f64 {
    code::draw(p, Column { x: b.x, w: b.w }, b.y, data)
}

fn width(p: &mut Paint<'_>, text: &str, size: f64, weight: u16, mono: bool) -> f64 {
    p.measure(text, size, weight, 100_000., size * 1.4, mono).0
}
