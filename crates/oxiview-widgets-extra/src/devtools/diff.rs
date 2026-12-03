//! Synchronized unified and split retained diff rows.

use super::{DiffDocument, DiffLine, DiffLineKind, state};
use crate::{Error, canvas::ui, theme};
use oxiview_core::{
    Action, FocusPolicy, NodeSemantics, SemanticRole, UiError, View, component, node, show,
};
use oxiview_platform::{KeyCode, LogicalKey};
use oxiview_reactive::{ReactiveError, Signal, effect, signal};
use oxiview_style::{FlexDirection, Length, Style, linear::TypeRole};
use oxiview_widgets::ScrollArea;
use std::rc::Rc;

/// Presentation of changed source lines.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum DiffLayoutMode {
    /// One sequence of signed lines.
    #[default]
    Unified,
    /// Aligned old and new cells sharing a scroll position.
    Split,
}
type Select = Rc<dyn Fn(usize, DiffLine)>;

/// Retained diff inspector with navigable hunks.
#[must_use]
pub struct DiffView {
    document: DiffDocument,
    mode: Option<Signal<DiffLayoutMode>>,
    active: Option<Signal<usize>>,
    header: bool,
    folds: bool,
    select: Option<Select>,
    label: String,
}
impl DiffView {
    /// Displays a parsed or computed document.
    pub fn new(document: DiffDocument) -> Self {
        Self {
            document,
            mode: None,
            active: None,
            header: true,
            folds: true,
            select: None,
            label: "Source diff".into(),
        }
    }
    /// Binds the live unified/split switch.
    pub fn mode(mut self, v: Signal<DiffLayoutMode>) -> Self {
        self.mode = Some(v);
        self
    }
    /// Binds the zero-based active hunk.
    pub fn active_hunk(mut self, v: Signal<usize>) -> Self {
        self.active = Some(v);
        self
    }
    /// Controls the file and navigation header.
    pub fn show_header(mut self, v: bool) -> Self {
        self.header = v;
        self
    }
    /// Enables expansion of omitted source context.
    pub fn collapsible_folds(mut self, v: bool) -> Self {
        self.folds = v;
        self
    }
    /// Delivers the owning hunk index and clicked source line.
    pub fn on_select_line(mut self, v: impl Fn(usize, DiffLine) + 'static) -> Self {
        self.select = Some(Rc::new(v));
        self
    }
    /// Sets the accessible inspector label.
    pub fn label(mut self, v: impl Into<String>) -> Self {
        self.label = v.into();
        self
    }
    /// Builds the native diff inspector.
    #[must_use = "mount the returned view"]
    pub fn view(self) -> View {
        component(move || self.build().map_err(Error::into_ui_error))
    }
    fn build(self) -> Result<View, Error> {
        let mode = state(self.mode, DiffLayoutMode::Unified)?;
        let active = state(self.active, 0)?;
        let count = self.document.hunk_count();
        let mut root = column()
            .focusable(FocusPolicy::Tab)
            .semantics(NodeSemantics::new(SemanticRole::Region, &self.label));
        let mut keys = vec![];
        for (id, letter, key, forward) in [
            ("next-hunk", "j", KeyCode::ArrowDown, true),
            ("prev-hunk", "k", KeyCode::ArrowUp, false),
        ] {
            keys.extend([
                (id, LogicalKey::Character(letter.into())),
                (id, LogicalKey::Named(key)),
            ]);
            root = root.on_action(Action::new(id, id), move |_, _, _| {
                step(active, count, forward);
            });
        }
        root = root.keymap(ui::keys(keys)?);
        if self.header {
            root = root.child(header(&self.document, mode, active));
        }
        let mut body = column();
        let mut folds = self.document.folds.into_iter();
        for (index, hunk) in self.document.hunks.into_iter().enumerate() {
            body = append_fold(body, folds.next(), self.folds, index, mode, &self.select)?;
            let heading = ui::label(
                format!("Hunk {}", index + 1),
                TypeRole::TabularSm,
                "extra-muted",
            )
            .on_binding(move |id, sender| {
                effect(move || {
                    if active.get()? == index {
                        sender
                            .update(id, move |tree| tree.reveal_node(id).map(|_| ()))
                            .map_err(|e| ReactiveError::User(e.to_string()))?;
                    }
                    Ok(())
                })
                .map_err(|e| UiError::Reactive(e.to_string()))?;
                Ok(())
            });
            body = body
                .child(heading)
                .child(rows(hunk.lines, index, mode, self.select.clone())?);
        }
        body = append_fold(
            body,
            folds.next(),
            self.folds,
            count.saturating_sub(1),
            mode,
            &self.select,
        )?;
        Ok(root
            .child(ScrollArea::default().both(&self.label, body)?)
            .on_setup(|t, _| theme::install_theme(t).map(|_| ())))
    }
}
pub(super) fn column() -> View {
    let mut s = Style::default();
    s.layout.flex_direction = FlexDirection::Column;
    s.layout.min_height = Length::Points(0.);
    s.layout.flex_grow = 1.;
    node().style(s)
}
fn step(active: Signal<usize>, count: usize, forward: bool) {
    if let Ok(i) = active.get() {
        let next = if forward {
            i.saturating_add(1)
        } else {
            i.saturating_sub(1)
        };
        let _ = active.set(next.min(count.saturating_sub(1)));
    }
}
fn header(doc: &DiffDocument, mode: Signal<DiffLayoutMode>, active: Signal<usize>) -> View {
    let n = doc.hunk_count();
    node()
        .theme_type("extra-strip")
        .child(ui::label(
            format!("{} → {}", doc.old_label, doc.new_label),
            TypeRole::LabelSm,
            "extra-text",
        ))
        .child(ui::label(
            format!("+{}", doc.added_count()),
            TypeRole::TabularSm,
            "extra-added-text",
        ))
        .child(ui::label(
            format!("−{}", doc.removed_count()),
            TypeRole::TabularSm,
            "extra-removed-text",
        ))
        .child(ui::button("Prev", move || step(active, n, false)))
        .child(
            ui::label("", TypeRole::TabularSm, "extra-muted")
                .bind_text(move || Ok(format!("{} / {n}", active.get()?.saturating_add(1).min(n)))),
        )
        .child(ui::button("Next", move || step(active, n, true)))
        .child(ui::button("Unified", move || {
            let _ = mode.set(DiffLayoutMode::Unified);
        }))
        .child(ui::button("Split", move || {
            let _ = mode.set(DiffLayoutMode::Split);
        }))
}
fn append_fold(
    body: View,
    lines: Option<Vec<DiffLine>>,
    expandable: bool,
    index: usize,
    mode: Signal<DiffLayoutMode>,
    select: &Option<Select>,
) -> Result<View, Error> {
    let Some(lines) = lines.filter(|l| !l.is_empty()) else {
        return Ok(body);
    };
    let title = format!("⋯ {} unchanged lines", lines.len());
    if !expandable {
        return Ok(body.child(ui::label(title, TypeRole::CodeSm, "extra-muted")));
    }
    let open = signal(false)?;
    let callback = select.clone();
    Ok(body
        .child(ui::button(&title, move || {
            if let Ok(v) = open.get() {
                let _ = open.set(!v);
            }
        }))
        .child(show(open, move || {
            rows(lines.clone(), index, mode, callback.clone()).map_err(Error::into_ui_error)
        })))
}
fn rows(
    lines: Vec<DiffLine>,
    index: usize,
    mode: Signal<DiffLayoutMode>,
    select: Option<Select>,
) -> Result<View, Error> {
    let lines = Rc::new(lines);
    let mut root = column();
    for layout in [DiffLayoutMode::Unified, DiffLayoutMode::Split] {
        let visible = signal(mode.get()? == layout)?;
        effect(move || visible.set_if_changed(mode.get()? == layout).map(|_| ()))?;
        let lines = lines.clone();
        let select = select.clone();
        root = root.child(show(visible, move || {
            Ok(if layout == DiffLayoutMode::Unified {
                column().children(lines.iter().map(|l| cell(Some(l), index, &select)))
            } else {
                split(&lines, index, &select)
            })
        }));
    }
    Ok(root)
}
fn split(lines: &[DiffLine], index: usize, select: &Option<Select>) -> View {
    let heading = |name| {
        let mut style = Style::default();
        style.layout.flex_grow = 1.;
        style.layout.flex_basis = Length::Points(0.);
        ui::label(name, TypeRole::TabularSm, "extra-muted").style(style)
    };
    let mut root = column().child(
        node()
            .child(heading("Old"))
            .child(strip(1., "extra-divider"))
            .child(heading("New")),
    );
    let mut rest = lines;
    while let Some((line, tail)) = rest.split_first() {
        if line.kind == DiffLineKind::Context {
            root = root.child(pair(Some(line), Some(line), index, select));
            rest = tail;
            continue;
        }
        let n = rest
            .iter()
            .take_while(|l| l.kind != DiffLineKind::Context)
            .count();
        let (changes, tail) = rest.split_at(n);
        rest = tail;
        let mut old = changes.iter().filter(|l| l.kind == DiffLineKind::Removed);
        let mut new = changes.iter().filter(|l| l.kind == DiffLineKind::Added);
        loop {
            let (a, b) = (old.next(), new.next());
            if a.is_none() && b.is_none() {
                break;
            }
            root = root.child(pair(a, b, index, select));
        }
    }
    root
}
fn pair(a: Option<&DiffLine>, b: Option<&DiffLine>, index: usize, select: &Option<Select>) -> View {
    node()
        .child(cell_side(a, index, select, true))
        .child(strip(1., "extra-divider"))
        .child(cell_side(b, index, select, false))
}
fn strip(width: f64, theme: &str) -> View {
    let mut style = Style::default();
    style.layout.width = Length::Points(width);
    style.layout.flex_shrink = 0.;
    node()
        .style_patch(ui::layout_patch(style))
        .theme_type(theme)
}
fn cell_side(line: Option<&DiffLine>, index: usize, select: &Option<Select>, old: bool) -> View {
    let number = line
        .and_then(|l| if old { l.old_number } else { l.new_number })
        .map_or_else(String::new, |n| n.to_string());
    line_view(line, index, select, number)
}
fn cell(line: Option<&DiffLine>, index: usize, select: &Option<Select>) -> View {
    let nums = line.map_or_else(String::new, |l| {
        format!(
            "{:>4} {:>4}",
            l.old_number.map_or_else(String::new, |n| n.to_string()),
            l.new_number.map_or_else(String::new, |n| n.to_string())
        )
    });
    line_view(line, index, select, nums)
}
fn line_view(
    line: Option<&DiffLine>,
    index: usize,
    select: &Option<Select>,
    number: String,
) -> View {
    let mut s = Style::default();
    s.layout.flex_grow = 1.;
    s.layout.flex_basis = Length::Points(0.);
    s.layout.column_gap = Length::Points(4.);
    s.layout.min_height = Length::Points(22.);
    let mut cell = node().style_patch(ui::layout_patch(s));
    let Some(l) = line else {
        return cell.theme_type("extra-empty");
    };
    let (bg, bar, ink, sign) = match l.kind {
        DiffLineKind::Context => ("extra-empty", "extra-empty", "extra-text", " "),
        DiffLineKind::Added => ("extra-added", "extra-added-bar", "extra-added-text", "+"),
        DiffLineKind::Removed => (
            "extra-removed",
            "extra-removed-bar",
            "extra-removed-text",
            "−",
        ),
    };
    cell = cell
        .theme_type(bg)
        .child(strip(2., bar))
        .child(ui::label(&number, TypeRole::CodeSm, ink))
        .child(ui::label(sign, TypeRole::CodeSm, ink))
        .child(ui::label(&l.text, TypeRole::CodeMd, ink));
    if let Some(f) = select.clone() {
        let l = l.clone();
        let change = if l.kind == DiffLineKind::Context {
            "context"
        } else {
            sign
        };
        cell = cell
            .focusable(FocusPolicy::Tab)
            .semantics(NodeSemantics::new(
                SemanticRole::Button,
                format!("Line {} {change} {}", number.trim(), l.text),
            ))
            .on_action(Action::new("select-line", "Select line"), move |_, _, _| {
                f(index, l.clone());
            })
            .activate_with("select-line");
    }
    cell
}
