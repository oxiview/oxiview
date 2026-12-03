//! Unified patch parsing and deterministic line differencing with recoverable folds.

use std::ops::Range;

/// A line's relationship to the old and new files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiffLineKind {
    /// Present on both sides.
    Context,
    /// Present only in the new file.
    Added,
    /// Present only in the old file.
    Removed,
}
/// One source line without its patch prefix.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffLine {
    /// Change classification.
    pub kind: DiffLineKind,
    /// Old one-based line number when present.
    pub old_number: Option<usize>,
    /// New one-based line number when present.
    pub new_number: Option<usize>,
    /// Code, including leading whitespace.
    pub text: String,
}
/// A contiguous change with surrounding context.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DiffHunk {
    /// Lines in unified order.
    pub lines: Vec<DiffLine>,
}
/// Source labels, changed hunks, and omitted context available for expansion.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DiffDocument {
    /// Old source label.
    pub old_label: String,
    /// New source label.
    pub new_label: String,
    /// Ordered changed regions.
    pub hunks: Vec<DiffHunk>,
    pub(super) folds: Vec<Vec<DiffLine>>,
}
impl DiffDocument {
    /// Parses single-file unified patch text, ignoring metadata and malformed hunk headers.
    pub fn from_unified(patch: &str) -> Self {
        let mut doc = Self::default();
        let mut pos = None;
        for line in patch.lines() {
            if line.starts_with("@@") {
                pos = header(line);
                if pos.is_some() {
                    doc.hunks.push(DiffHunk::default());
                }
                continue;
            }
            if let Some((old, new, old_left, new_left)) = &mut pos {
                let item = match line.as_bytes().first() {
                    Some(b' ') if *old_left > 0 && *new_left > 0 => DiffLineKind::Context,
                    Some(b'+') if *new_left > 0 => DiffLineKind::Added,
                    Some(b'-') if *old_left > 0 => DiffLineKind::Removed,
                    _ => continue,
                };
                let row = number(item, &line[1..], old, new);
                *old_left -= usize::from(row.old_number.is_some());
                *new_left -= usize::from(row.new_number.is_some());
                if let Some(h) = doc.hunks.last_mut() {
                    h.lines.push(row);
                }
                if *old_left == 0 && *new_left == 0 {
                    pos = None;
                }
            } else if let Some(label) = line.strip_prefix("--- ") {
                doc.old_label = file_label(label);
            } else if let Some(label) = line.strip_prefix("+++ ") {
                doc.new_label = file_label(label);
            }
        }
        doc
    }
    /// Computes a line diff with three context lines around each change.
    pub fn from_texts(
        old_label: impl Into<String>,
        old_text: &str,
        new_label: impl Into<String>,
        new_text: &str,
    ) -> Self {
        Self::from_texts_with_context(old_label, old_text, new_label, new_text, 3)
    }
    /// Computes a diff with the specified number of surrounding unchanged lines.
    pub fn from_texts_with_context(
        old_label: impl Into<String>,
        old_text: &str,
        new_label: impl Into<String>,
        new_text: &str,
        context: usize,
    ) -> Self {
        let a: Vec<_> = old_text.split_inclusive('\n').collect();
        let b: Vec<_> = new_text.split_inclusive('\n').collect();
        let mut edits = vec![];
        align(&a, &b, &mut edits);
        let (mut old, mut new) = (1, 1);
        let lines: Vec<_> = edits
            .into_iter()
            .map(|(kind, value)| {
                number(
                    kind,
                    value
                        .strip_suffix("\r\n")
                        .or_else(|| value.strip_suffix('\n'))
                        .unwrap_or(value),
                    &mut old,
                    &mut new,
                )
            })
            .collect();
        let mut ranges: Vec<Range<usize>> = vec![];
        for (i, _) in lines
            .iter()
            .enumerate()
            .filter(|(_, l)| l.kind != DiffLineKind::Context)
        {
            let start = i.saturating_sub(context);
            let end = i.saturating_add(context).saturating_add(1).min(lines.len());
            if let Some(last) = ranges.last_mut()
                && start <= last.end
            {
                last.end = end;
            } else {
                ranges.push(start..end);
            }
        }
        let mut document = Self {
            old_label: old_label.into(),
            new_label: new_label.into(),
            ..Default::default()
        };
        let mut tail = lines.into_iter();
        let mut previous = 0;
        for range in ranges {
            document
                .folds
                .push(tail.by_ref().take(range.start - previous).collect());
            previous = range.end;
            document.hunks.push(DiffHunk {
                lines: tail.by_ref().take(range.len()).collect(),
            });
        }
        document.folds.push(tail.collect());
        document
    }
    /// Number of inserted lines.
    pub fn added_count(&self) -> usize {
        self.count(DiffLineKind::Added)
    }
    /// Number of deleted lines.
    pub fn removed_count(&self) -> usize {
        self.count(DiffLineKind::Removed)
    }
    /// Number of contiguous changed regions.
    pub fn hunk_count(&self) -> usize {
        self.hunks.len()
    }
    fn count(&self, kind: DiffLineKind) -> usize {
        self.hunks
            .iter()
            .flat_map(|h| &h.lines)
            .filter(|l| l.kind == kind)
            .count()
    }
}
fn file_label(s: &str) -> String {
    s.split('\t').next().unwrap_or(s).to_owned()
}
fn header(line: &str) -> Option<(usize, usize, usize, usize)> {
    let (ranges, _) = line.strip_prefix("@@ ")?.split_once(" @@")?;
    let (old, new) = ranges.split_once(' ')?;
    let (old, oc) = range(old.strip_prefix('-')?)?;
    let (new, nc) = range(new.strip_prefix('+')?)?;
    Some((old, new, oc, nc))
}
fn range(s: &str) -> Option<(usize, usize)> {
    let (start, count) = s.split_once(',').unwrap_or((s, "1"));
    Some((start.parse().ok()?, count.parse().ok()?))
}
fn number(kind: DiffLineKind, text: &str, old: &mut usize, new: &mut usize) -> DiffLine {
    let take = |present: bool, n: &mut usize| {
        present.then(|| {
            let value = *n;
            *n = n.saturating_add(1);
            value
        })
    };
    DiffLine {
        kind,
        old_number: take(kind != DiffLineKind::Added, old),
        new_number: take(kind != DiffLineKind::Removed, new),
        text: text.to_owned(),
    }
}
type Edit<'a> = (DiffLineKind, &'a str);
// Hirschberg reconstruction keeps auxiliary storage linear in file length.
fn align<'a>(mut a: &[&'a str], mut b: &[&'a str], out: &mut Vec<Edit<'a>>) {
    use DiffLineKind::{Added, Context, Removed};
    while let (Some((x, ax)), Some((y, by))) = (a.split_first(), b.split_first())
        && x == y
    {
        out.push((Context, x));
        a = ax;
        b = by;
    }
    let common = a
        .iter()
        .rev()
        .zip(b.iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let (a, suffix) = a.split_at(a.len() - common);
    let b = &b[..b.len() - common];
    if a.is_empty() || b.is_empty() {
        out.extend(a.iter().map(|&x| (Removed, x)));
        out.extend(b.iter().map(|&x| (Added, x)));
    } else if a.len() == 1 {
        if let Some(i) = b.iter().position(|x| *x == a[0]) {
            out.extend(b[..i].iter().map(|&x| (Added, x)));
            out.push((Context, a[0]));
            out.extend(b[i + 1..].iter().map(|&x| (Added, x)));
        } else {
            out.push((Removed, a[0]));
            out.extend(b.iter().map(|&x| (Added, x)));
        }
    } else {
        let (left, right) = a.split_at(a.len() / 2);
        let split = split_index(left, right, b);
        align(left, &b[..split], out);
        align(right, &b[split..], out);
    }
    out.extend(suffix.iter().map(|&x| (Context, x)));
}
fn split_index(a: &[&str], rest: &[&str], b: &[&str]) -> usize {
    let left = scores(a.iter().copied(), b, false);
    let right = scores(rest.iter().rev().copied(), b, true);
    (0..=b.len())
        .rev()
        .max_by_key(|&i| left[i] + right[b.len() - i])
        .unwrap_or(0)
}
fn scores<'a>(a: impl Iterator<Item = &'a str>, b: &[&str], reverse: bool) -> Vec<usize> {
    let mut row = vec![0; b.len() + 1];
    for x in a {
        let mut diag = 0;
        for i in 0..b.len() {
            let prev = row[i + 1];
            let y = b[if reverse { b.len() - 1 - i } else { i }];
            row[i + 1] = if x == y { diag + 1 } else { prev.max(row[i]) };
            diag = prev;
        }
    }
    row
}
