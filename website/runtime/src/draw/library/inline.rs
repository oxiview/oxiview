//! Compact rich prose for documentation. Links share one action across all
//! wrapped fragments, including long source paths and unspaced Chinese text.

use super::{Box2, Column, Fields, Ink, Paint, Value, width};

struct Span<'a> {
    action: &'a str,
    size: f64,
    weight: u16,
    ink: Ink,
    mono: bool,
    pad: f64,
}

impl<'a> Span<'a> {
    fn new(p: &Paint<'_>, run: &'a Value, base: f64, source: bool) -> Self {
        let c = p.colors;
        let action = run.s("action");
        let code = run.s("kind") == "code";
        let bold = matches!(run.s("kind"), "b" | "strong");
        let link = !action.is_empty();
        let ink = if link && !p.hot(action) {
            c.accent
        } else if link || bold || code {
            c.ink
        } else if source {
            c.muted
        } else {
            c.text
        };
        Self {
            action,
            ink,
            size: if code { base * 0.88 } else { base },
            weight: if bold {
                600
            } else if link && !source {
                550
            } else {
                400
            },
            mono: code || (link && source),
            pad: if code { 5. } else { 0. },
        }
    }

    fn width(&self, p: &mut Paint<'_>, s: &str) -> f64 {
        width(p, s, self.size, self.weight, self.mono) + self.pad * 2.
    }

    fn paint(&self, p: &mut Paint<'_>, b: Box2, s: &str) {
        if !p.visible(b) {
            p.anchor(self.action, b.y);
            return;
        }
        if self.pad > 0. {
            p.fill(Box2::new(b.x, b.y + 3., b.w, b.h - 6.), 5., p.colors.raised);
        }
        p.text(
            Box2::new(b.x + self.pad, b.y, b.w - 2. * self.pad + 2., b.h),
            s,
            self.size,
            self.weight,
            self.ink,
            b.h,
            self.mono,
        );
        if !self.action.is_empty() {
            p.hit(b, self.action);
            if p.hot(self.action) {
                p.fill(Box2::new(b.x, b.y + b.h - 3., b.w, 1.), 0., self.ink);
            }
        }
    }

    // Prefer whitespace boundaries, but always make progress on a long path.
    fn split(&self, p: &mut Paint<'_>, s: &str, limit: f64, new_line: bool) -> usize {
        if self.width(p, s) <= limit {
            return s.len();
        }
        let boundaries: Vec<_> = s.char_indices().map(|(i, c)| i + c.len_utf8()).collect();
        let fit = boundaries.partition_point(|&i| self.width(p, &s[..i]) <= limit);
        if fit == 0 {
            return if new_line { boundaries[0] } else { 0 };
        }
        let prefix = &s[..boundaries[fit - 1]];
        let fallback = if new_line { prefix.len() } else { 0 };
        soft_break(s, prefix).unwrap_or(fallback)
    }
}

// Keep CJK closers on the preceding line and openers with the text they
// introduce. A run narrower than one cluster still has a progress fallback.
fn soft_break(s: &str, prefix: &str) -> Option<usize> {
    const OPEN: &str = "\u{ff08}\u{300a}\u{300c}\u{300e}\u{3010}\u{201c}\u{2018}";
    const CLOSE: &str = "\u{3002}\u{3001}\u{ff0c}\u{ff1a}\u{ff1b}\u{ff1f}\u{ff01}\u{ff09}\u{300b}\u{300d}\u{300f}\u{3011}\u{201d}\u{2019}";
    prefix.char_indices().rev().find_map(|(i, ch)| {
        let end = i + ch.len_utf8();
        let boundary = ch.is_whitespace() || ch == '/' || !ch.is_ascii();
        let closing = s
            .get(end..)?
            .trim_start()
            .chars()
            .next()
            .is_some_and(|c| CLOSE.contains(c));
        (boundary && !OPEN.contains(ch) && !closing).then_some(end)
    })
}

pub(super) fn paragraph(p: &mut Paint<'_>, data: &Value, mut col: Column, mut y: f64) -> f64 {
    let source = data.yes("source");
    let size = if source {
        13.
    } else if p.w <= 610. {
        15.
    } else {
        16.
    };
    let line = size * 1.75;
    if data.yes("bullet") {
        p.fill(
            Box2::new(col.x + 21., y + line * 0.5 - 2., 4., 4.),
            2.,
            p.colors.text,
        );
        col.x += 40.;
        col.w -= 40.;
    }
    let runs = data.list("runs");
    if let [plain] = runs
        && plain.s("kind").is_empty()
    {
        return y + p.text(
            col.rect(y, 500.),
            plain.s("text"),
            size,
            400,
            p.colors.text,
            line,
            false,
        );
    }
    let mut x = col.x;
    let mut pending_space = false;
    for run in runs {
        let span = Span::new(p, run, size, source);
        let raw = run.s("text");
        let mut s = raw.trim();
        if source && !span.action.is_empty() {
            x += 6.;
        }
        if s.is_empty() {
            pending_space = true;
            continue;
        }
        if x > col.x && (pending_space || raw.starts_with(char::is_whitespace)) {
            x += size * 0.27;
        }
        pending_space = raw.ends_with(char::is_whitespace);
        while !s.is_empty() {
            let at = span.split(p, s, col.x + col.w - x, x == col.x);
            let part = s[..at].trim_end();
            if !part.is_empty() {
                let w = span.width(p, part);
                span.paint(p, Box2::new(x, y, w, line), part);
                x += w;
            }
            s = s[at..].trim_start();
            if !s.is_empty() {
                x = col.x;
                y += line;
            }
        }
    }
    y + line
}

#[cfg(test)]
mod tests {
    use super::soft_break;

    #[test]
    fn chinese_punctuation_stays_with_the_adjacent_word() {
        assert_eq!(soft_break("版本。打开", "版本"), Some("版".len()));
        assert_eq!(soft_break("文档“示例”", "文档“"), Some("文档".len()));
        assert_eq!(
            soft_break("source/path", "source/pa"),
            Some("source/".len())
        );
    }
}
