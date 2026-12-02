//! Stable command rows, subsequence ranking, and the active result of one search session.

use super::{CommandItem, ui_error};
use crate::{Icon, keycap, productivity::typography};
use oxiview_base::Point;
use oxiview_core::{
    Action, NodeId, NodeSemantics, ScrollAxes, SemanticRole, UiError, UiTree, View, keyed_for,
    node, text,
};
use oxiview_reactive::{ReactiveError, Signal, batch, effect, signal};
use oxiview_style::{
    Alignment, Display, Edges, FlexDirection, LayoutPatch, Length, Overflow, StylePatch,
    linear::TypeRole,
};
use std::{cell::Cell, rc::Rc};

const CHOOSE: &str = "oxiview.palette.choose";

#[derive(Clone)]
pub(super) struct Results(Rc<Session>);

struct Session {
    open: Signal<bool>,
    items: Rc<[CommandItem]>,
    rows: Vec<Row>,
    matches: Signal<Vec<usize>>,
    current: Cell<Option<usize>>,
    has_query: Cell<bool>,
    filtering: Signal<bool>,
    viewport: Cell<Option<NodeId>>,
}

struct Row {
    folded: String,
    highlighted: Signal<bool>,
    node: Cell<Option<NodeId>>,
}

impl Results {
    pub(super) fn new(open: Signal<bool>, items: Rc<[CommandItem]>) -> Result<Self, ReactiveError> {
        let rows = items
            .iter()
            .enumerate()
            .map(|(index, item)| {
                Ok(Row {
                    folded: item.title.to_lowercase(),
                    highlighted: signal(index == 0)?,
                    node: Cell::new(None),
                })
            })
            .collect::<Result<Vec<_>, ReactiveError>>()?;
        let matches = signal((0..rows.len()).collect())?;
        let current = Cell::new((!rows.is_empty()).then_some(0));
        Ok(Self(Rc::new(Session {
            open,
            items,
            rows,
            matches,
            current,
            has_query: Cell::new(false),
            filtering: signal(false)?,
            viewport: Cell::new(None),
        })))
    }

    fn filter(&self, query: &str) -> Result<(), ReactiveError> {
        self.0.has_query.set(!query.is_empty());
        let query = query.trim().to_lowercase();
        let mut ranked = self
            .0
            .rows
            .iter()
            .enumerate()
            .filter_map(|(index, row)| score(&row.folded, &query).map(|rank| (rank, index)))
            .collect::<Vec<_>>();
        ranked.sort_unstable();
        let matches: Vec<_> = ranked.into_iter().map(|(_, index)| index).collect();
        batch(|| {
            self.0.filtering.set_if_changed(!query.is_empty())?;
            self.select(matches.first().copied())?;
            self.0.matches.set_if_changed(matches)?;
            Ok(())
        })
    }

    pub(super) fn on_query(&self, tree: &mut UiTree, query: &str) -> Result<(), UiError> {
        self.filter(query).map_err(ui_error)?;
        self.scroll_to_start(tree)
    }

    pub(super) fn scroll_to_start(&self, tree: &mut UiTree) -> Result<(), UiError> {
        if let Some(id) = self.0.viewport.get() {
            tree.set_scroll_offset(id, Point::new(0., 0.))?;
        }
        Ok(())
    }

    pub(super) fn reset(&self) -> Result<(), ReactiveError> {
        if self.has_query() {
            self.filter("")
        } else {
            self.select((!self.0.rows.is_empty()).then_some(0))
        }
    }

    pub(super) fn has_query(&self) -> bool {
        self.0.has_query.get()
    }

    fn select(&self, next: Option<usize>) -> Result<(), ReactiveError> {
        let previous = self.0.current.replace(next);
        if previous != next {
            if let Some(row) = previous.and_then(|i| self.0.rows.get(i)) {
                row.highlighted.set(false)?;
            }
            if let Some(row) = next.and_then(|i| self.0.rows.get(i)) {
                row.highlighted.set(true)?;
            }
        }
        Ok(())
    }

    pub(super) fn navigate(&self, previous: bool) -> Result<Option<NodeId>, ReactiveError> {
        let next = self.0.matches.with(|matches| {
            let at = matches
                .iter()
                .position(|index| Some(*index) == self.0.current.get());
            if previous {
                at.and_then(|i| i.checked_sub(1))
                    .and_then(|i| matches.get(i))
                    .or(matches.last())
            } else {
                at.and_then(|i| matches.get(i + 1)).or(matches.first())
            }
            .copied()
        })?;
        self.select(next)?;
        Ok(next
            .and_then(|i| self.0.rows.get(i))
            .and_then(|r| r.node.get()))
    }

    pub(super) fn confirm(&self) -> Result<(), ReactiveError> {
        if let Some(i) = self.0.current.get() {
            self.execute(i)?;
        }
        Ok(())
    }

    fn execute(&self, index: usize) -> Result<(), ReactiveError> {
        if let Some(item) = self.0.items.get(index) {
            self.close()?;
            (item.on_execute)();
        }
        Ok(())
    }

    pub(super) fn close(&self) -> Result<(), ReactiveError> {
        self.0.open.set(false)
    }

    pub(super) fn view(&self) -> View {
        let session = self.clone();
        let matches = self.0.matches;
        let rows = keyed_for(
            matches,
            |i| *i,
            move |index| session.row(index.get().map_err(ui_error)?),
        )
        .semantics(NodeSemantics::new(SemanticRole::ListBox, "Commands"))
        .style_patch(StylePatch {
            layout: LayoutPatch {
                display: Some(Display::Flex),
                row_gap: Some(Length::Points(2.)),
                padding: Some(Edges::all(Length::Points(4.))),
                flex_shrink: Some(0.),
                flex_direction: Some(FlexDirection::Column),
                ..Default::default()
            },
            ..Default::default()
        });
        let empty = text("No matching commands", typography(TypeRole::BodySm))
            .theme_type("productivity-modal-description")
            .semantics(NodeSemantics::new(
                SemanticRole::Status,
                "No matching commands",
            ))
            .on_binding(move |id, sender| {
                effect(move || {
                    sender
                        .set_visible(id, matches.with(Vec::is_empty)?)
                        .map_err(|e| ReactiveError::User(e.to_string()))
                })
                .map(|_| ())
                .map_err(ui_error)
            });
        let mounted = self.clone();
        node()
            .on_mount(move |id| mounted.0.viewport.set(Some(id)))
            .auto_scroll(ScrollAxes::VERTICAL)
            .style_patch(StylePatch {
                overflow: Some(Overflow::Clip),
                layout: LayoutPatch {
                    min_height: Some(Length::Points(0.)),
                    max_height: Some(Length::Points(320.)),
                    flex_direction: Some(FlexDirection::Column),
                    ..Default::default()
                },
                ..Default::default()
            })
            .child(rows)
            .child(empty)
    }

    fn row(&self, index: usize) -> Result<View, UiError> {
        let item = self.0.items.get(index).ok_or(UiError::StaleNode)?;
        let highlighted = self
            .0
            .rows
            .get(index)
            .ok_or(UiError::StaleNode)?
            .highlighted;
        let mount = self.clone();
        let execute = self.clone();
        Ok(row_face(item, self.0.filtering)
            .semantics(NodeSemantics::new(SemanticRole::OptionItem, &item.title))
            .on_action(Action::new(CHOOSE, &item.title), move |_, _, _| {
                let _ = execute.execute(index);
            })
            .activate_with(CHOOSE)
            .on_mount(move |id| {
                if let Some(row) = mount.0.rows.get(index) {
                    row.node.set(Some(id));
                }
            })
            .on_binding(move |id, sender| {
                effect(move || {
                    let selected = highlighted.get()?;
                    sender
                        .update(id, move |tree| tree.set_selected(id, selected))
                        .map_err(|e| ReactiveError::User(e.to_string()))
                })
                .map(|_| ())
                .map_err(ui_error)
            }))
    }
}

/// Prefer a literal prefix, then an initial match, then compact matches elsewhere.
/// The catalog index breaks equal scores in declaration order.
fn score(title: &str, query: &str) -> Option<(bool, bool, usize, usize)> {
    let mut title_chars = title.chars().enumerate();
    let mut first = None;
    let mut last = 0;
    for needle in query.chars() {
        let (at, _) = title_chars.find(|(_, c)| *c == needle)?;
        first.get_or_insert(at);
        last = at;
    }
    let first = first.unwrap_or(0);
    Some((!title.starts_with(query), first != 0, last - first, first))
}

fn row_face(item: &CommandItem, filtering: Signal<bool>) -> View {
    let mut row = node()
        .theme_variant("overlay-row", "productivity-command-row")
        .style_patch(StylePatch {
            layout: LayoutPatch {
                height: Some(Length::Points(34.)),
                flex_shrink: Some(0.),
                align_items: Some(Alignment::Center),
                column_gap: Some(Length::Points(8.)),
                padding: Some(Edges {
                    left: Length::Points(8.),
                    right: Length::Points(8.),
                    ..Edges::all(Length::Points(0.))
                }),
                ..Default::default()
            },
            ..Default::default()
        });
    if let Some(icon) = item.icon {
        row = row.child(Icon::new(icon).size(16.).view());
    }
    row = row.child(
        text(&item.title, typography(TypeRole::LabelLg))
            .ellipsis()
            .center_single_line_ink()
            .on_binding(move |label, sender| {
                effect(move || {
                    let role = if filtering.get()? {
                        "productivity-command-match"
                    } else {
                        "overlay-label"
                    };
                    sender
                        .set_theme_type(label, role)
                        .map_err(|error| ReactiveError::User(error.to_string()))
                })
                .map(|_| ())
                .map_err(ui_error)
            })
            .style_patch(StylePatch {
                hit_test: Some(false),
                layout: LayoutPatch {
                    min_width: Some(Length::Points(0.)),
                    flex_grow: Some(1.),
                    ..Default::default()
                },
                ..Default::default()
            }),
    );
    if let Some(group) = &item.group {
        row = row.child(
            text(group, typography(TypeRole::LabelSm))
                .ellipsis()
                .theme_type("productivity-modal-description")
                .semantics(NodeSemantics::new(SemanticRole::Label, group))
                .style_patch(StylePatch {
                    hit_test: Some(false),
                    ..Default::default()
                }),
        );
    }
    if let Some(shortcut) = &item.shortcut {
        row = row.child(keycap(shortcut));
    }
    row
}
