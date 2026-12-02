//! List rows, table cells, and column headings mounted by the virtual collections.

use super::{
    DISCLOSURE_EDGE, DISCLOSURE_WIDTH, LEVEL_WIDTH, LIST_INSET, RECORD_WIDTH, TIME_WIDTH, Ui,
    style::{INK, MUTED, fill, label, pad, px, typeface},
};
use crate::{
    app::Intent,
    model::{Column, LogBook, Severity},
};
use oxiview_base::{BezierPath, Color, CornerRadii, PathCommand, Point, Rect, Size};
use oxiview_core::{
    Action, NodeId, NodeSemantics, RichText, SemanticRole, TextSpan, TextSpanStyle, TextStyle,
    UiError, UiTree, View, node,
};
use oxiview_scene::{Brush, FillRule, Primitive};
use oxiview_style::{
    Alignment, Edges, FlexDirection, LayoutStyle, Length, Overflow, Position, Style, StylePatch,
    linear::{LinearMetrics, LinearPalette, TypeRole},
};
use oxiview_widgets::collection::{ListRow, TableItem};

const LIST_MESSAGE_X: f64 = DISCLOSURE_EDGE + RECORD_WIDTH + TIME_WIDTH + LEVEL_WIDTH;

pub(crate) fn severity_text(
    level: Severity,
    palette: LinearPalette,
) -> Result<RichText, oxiview_text::Error> {
    let label = level.label();
    let color = match level {
        Severity::Trace | Severity::Debug => palette.text_secondary,
        Severity::Info => palette.text_primary,
        Severity::Warn => palette.warning_text,
        Severity::Error => palette.error,
    };
    RichText::new(
        label,
        vec![TextSpan {
            range: 0..label.len(),
            style: TextSpanStyle {
                color: Some(color),
                ..Default::default()
            },
        }],
    )
}

fn row_role(index: usize, selected: bool) -> &'static str {
    if selected {
        "log-row-selected"
    } else if index.is_multiple_of(2) {
        "log-row-even"
    } else {
        "log-row-odd"
    }
}

fn record_indicator(
    size: Size,
    selected: bool,
    focused: bool,
    palette: LinearPalette,
) -> Vec<Primitive> {
    let mut marks = Vec::new();
    if selected {
        marks.push(Primitive::Fill(
            Rect::new(0., 0., 2.5, size.height()),
            CornerRadii::uniform(0.),
            Brush::Solid(palette.accent),
        ));
    }
    let inset = 0.75;
    if focused && size.width() > 2. * inset && size.height() > 2. * inset {
        marks.push(Primitive::Stroke(
            Rect::new(inset, inset, size.width() - inset, size.height() - inset),
            CornerRadii::uniform(2.),
            1.5,
            Brush::Solid(palette.focus_ring),
        ));
    }
    marks
}

pub(crate) fn apply_record_style(
    tree: &mut UiTree,
    node: NodeId,
    index: usize,
    selected: bool,
    focused: bool,
    palette: LinearPalette,
) -> Result<(), UiError> {
    tree.set_theme_type(node, row_role(index, selected))?;
    let marks = if selected || focused {
        record_indicator(tree.layout_bounds(node)?.size(), selected, focused, palette)
    } else {
        Vec::new()
    };
    tree.set_content(node, marks)
}

pub(crate) fn list_line_typeface() -> TextStyle {
    typeface(TypeRole::BodySm)
}

pub(crate) fn list_message_width(row_width: f64) -> f64 {
    (row_width - LIST_MESSAGE_X - LIST_INSET).max(1.)
}

fn row_layout() -> LayoutStyle {
    LayoutStyle {
        position: Position::Relative,
        min_width: px(0.),
        min_height: px(0.),
        border_width: Edges::all(LinearMetrics::BORDER_WIDTH),
        ..Default::default()
    }
}

fn record_surface(layout: LayoutStyle, role: &str) -> View {
    node().theme_type(role).style_patch(StylePatch {
        layout: layout.into(),
        overflow: Some(Overflow::Clip),
        ..Default::default()
    })
}

pub(crate) fn list_row(
    book: &LogBook,
    row: ListRow,
    selected: bool,
    expanded: bool,
    palette: LinearPalette,
) -> View {
    let Some(record) = book.record_at(row.index) else {
        return node();
    };
    let mut layout = row_layout();
    layout.align_items = Alignment::Start;
    layout.padding = Edges {
        left: px(LIST_INSET - layout.border_width.left),
        right: px(LIST_INSET - layout.border_width.right),
        top: px(7.),
        bottom: px(5.),
    };
    record_surface(layout, row_role(row.index, selected))
        .semantics(
            NodeSemantics::new(SemanticRole::ListItem, format!("Record {}", record.line))
                .with_value(record.severity.label())
                .with_selected(selected)
                .with_expanded(expanded),
        )
        .content(record_indicator(row.frame.size(), selected, false, palette))
        .child(disclosure(expanded, palette))
        .child(list_label(
            format!("#{}", record.line),
            TypeRole::TabularSm,
            RECORD_WIDTH,
        ))
        .child(list_label(
            book.cell(row.index, Column::Time).into_owned(),
            TypeRole::TabularSm,
            TIME_WIDTH,
        ))
        .child(level_label(record.severity, LEVEL_WIDTH, palette))
        .child(if expanded {
            node()
                .style(Style {
                    layout: LayoutStyle {
                        align_self: Some(Alignment::Stretch),
                        flex_direction: FlexDirection::Column,
                        ..fill()
                    },
                    overflow: Overflow::Clip,
                    ..Default::default()
                })
                .child(label(
                    record.message.as_str(),
                    list_line_typeface(),
                    LayoutStyle {
                        width: Length::Percent(1.),
                        flex_shrink: 0.,
                        ..Default::default()
                    },
                    INK,
                ))
        } else {
            label(
                compact(&record.message),
                list_line_typeface(),
                LayoutStyle {
                    height: px(18.),
                    ..fill()
                },
                INK,
            )
        })
}

pub(crate) fn compact(value: &str) -> String {
    const MAX_CHARS: usize = 384;
    let mut chars = value.chars();
    let mut out = String::with_capacity(value.len().min(MAX_CHARS));
    for char in chars.by_ref().take(MAX_CHARS) {
        out.push(match char {
            '\n' | '\r' | '\t' => ' ',
            char => char,
        });
    }
    if chars.next().is_some() {
        out.push('…');
    }
    out
}

fn triangle(points: [(f64, f64); 3], ink: Color) -> Vec<Primitive> {
    let [first, second, third] = points.map(|(x, y)| Point::new(x, y));
    BezierPath::new(vec![
        PathCommand::MoveTo(first),
        PathCommand::LineTo(second),
        PathCommand::LineTo(third),
        PathCommand::Close,
    ])
    .map(|path| Primitive::FillPath(path, FillRule::NonZero, Brush::Solid(ink)))
    .into_iter()
    .collect()
}

pub(super) fn list_label(value: impl Into<String>, typography: TypeRole, width: f64) -> View {
    label(
        value,
        typeface(typography),
        LayoutStyle {
            width: px(width),
            height: px(16.),
            flex_shrink: 0.,
            ..Default::default()
        },
        MUTED,
    )
}

fn level_label(level: Severity, width: f64, palette: LinearPalette) -> View {
    let value = severity_text(level, palette).unwrap_or_else(|_| RichText::plain(level.label()));
    oxiview_core::rich_text(value, typeface(TypeRole::LabelSm)).style(Style {
        layout: LayoutStyle {
            width: px(width),
            height: px(16.),
            flex_shrink: 0.,
            ..Default::default()
        },
        hit_test: false,
        overflow: Overflow::Clip,
        ..Default::default()
    })
}

fn disclosure(expanded: bool, palette: LinearPalette) -> View {
    node()
        .style(Style {
            layout: LayoutStyle {
                width: px(DISCLOSURE_WIDTH),
                height: px(16.),
                flex_shrink: 0.,
                ..Default::default()
            },
            hit_test: false,
            ..Default::default()
        })
        .content(disclosure_indicator(expanded, palette))
}

pub(crate) fn disclosure_indicator(expanded: bool, palette: LinearPalette) -> Vec<Primitive> {
    let points = if expanded {
        [(1., 6.), (8., 6.), (4.5, 10.)]
    } else {
        [(2., 4.), (6., 7.5), (2., 11.)]
    };
    triangle(
        points,
        if expanded {
            palette.accent
        } else {
            palette.text_muted
        },
    )
}

pub(crate) fn heading_label(book: &LogBook, column: Column) -> String {
    match book.sort() {
        Some((active, ascending)) if active == column => format!(
            "{} ({})",
            column.label(),
            if ascending { "ascending" } else { "descending" }
        ),
        _ => column.label().into(),
    }
}

pub(crate) fn heading_indicator(book: &LogBook, column: Column, accent: Color) -> Vec<Primitive> {
    match book.sort() {
        Some((active, true)) if active == column => {
            triangle([(0., 8.), (7., 8.), (3.5, 4.)], accent)
        }
        Some((active, false)) if active == column => {
            triangle([(0., 5.), (7., 5.), (3.5, 9.)], accent)
        }
        _ => Vec::new(),
    }
}

pub(crate) fn table_item(
    ui: &Ui,
    book: &LogBook,
    item: TableItem,
    column: Column,
    palette: LinearPalette,
) -> View {
    let mut layout = row_layout();
    layout.align_items = Alignment::Center;
    layout.padding = pad(10., 0.);
    let is_row_header = column == Column::Number;
    let (value, role, label, theme) = match item.row {
        Some((_, index)) => {
            let value = compact(book.cell(index, column).as_ref());
            let (typography, ink) = match column {
                Column::Number | Column::Time | Column::Bytes => (TypeRole::TabularSm, MUTED),
                Column::Message => (TypeRole::BodySm, INK),
                _ => (TypeRole::BodySm, MUTED),
            };
            let text =
                if let Some(record) = book.record_at(index).filter(|_| column == Column::Level) {
                    level_label(record.severity, 48., palette)
                } else {
                    cell_label(&value, typography, ink)
                };
            (
                value,
                if is_row_header {
                    SemanticRole::RowHeader
                } else {
                    SemanticRole::Cell
                },
                text,
                row_role(index, false),
            )
        }
        None => {
            let value = heading_label(book, column);
            (
                value,
                SemanticRole::ColumnHeader,
                cell_label(column.label(), TypeRole::LabelSm, MUTED),
                "log-column-heading",
            )
        }
    };
    let cell = record_surface(layout, theme)
        .semantics(NodeSemantics::new(role, value))
        .child(label)
        .child(super::style::surface(
            Style {
                layout: LayoutStyle {
                    position: Position::Absolute,
                    width: px(LinearMetrics::BORDER_WIDTH),
                    inset: Edges {
                        right: px(0.),
                        top: px(0.),
                        bottom: px(0.),
                        left: Length::Auto,
                    },
                    ..Default::default()
                },
                hit_test: false,
                ..Default::default()
            },
            super::style::LINE,
        ));
    if item.row.is_some() {
        cell
    } else {
        let queue = ui.intents.clone();
        cell.child(
            node()
                .style(Style {
                    layout: LayoutStyle {
                        width: px(9.),
                        height: px(13.),
                        flex_shrink: 0.,
                        ..Default::default()
                    },
                    hit_test: false,
                    ..Default::default()
                })
                .content(heading_indicator(book, column, palette.accent)),
        )
        .on_action(
            Action::new("log.sort-column", "Sort by this column"),
            move |_, _, _| {
                queue.push(Intent::Sort(column));
            },
        )
    }
}

fn cell_label(value: &str, typography: TypeRole, ink: &str) -> View {
    label(
        value,
        typeface(typography),
        LayoutStyle {
            height: px(18.),
            ..fill()
        },
        ink,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        model::{Batch, Record},
        view::LIST_HEIGHT,
    };
    use oxiview_core::{TextSystem, UiTree};
    use std::path::Path;

    #[test]
    fn list_row_announces_the_source_line_after_a_source_switch()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut book = LogBook::with_sample_count(2);
        book.apply(
            Path::new("new-source.log"),
            Batch {
                reset: true,
                replace_partial: false,
                records: vec![Record::parse("First line of the new source".into())],
            },
            true,
        )?;
        let record = book.record_at(0).ok_or("missing record")?;
        assert_eq!(record.line, 1);
        assert_ne!(record.id, record.line as u64);

        let mut text = TextSystem::without_system_fonts();
        text.register_font(
            include_bytes!("../../../../crates/oxiview-text/tests/fonts/NotoSans.ttf").to_vec(),
        )?;
        let mut tree = UiTree::with_text_system(std::rc::Rc::new(std::cell::RefCell::new(text)))?;
        let row = ListRow {
            key: record.id,
            index: 0,
            frame: Rect::new(0., 0., 640., LIST_HEIGHT),
        };
        let node = tree.mount(
            tree.root(),
            list_row(&book, row, false, false, LinearPalette::light()),
        )?;
        let semantics = tree.semantics(node)?.ok_or("missing row semantics")?;
        assert_eq!(semantics.role, SemanticRole::ListItem);
        assert_eq!(semantics.label, "Record 1");
        assert_eq!(semantics.selected, Some(false));
        assert_eq!(semantics.expanded, Some(false));
        Ok(())
    }
}
