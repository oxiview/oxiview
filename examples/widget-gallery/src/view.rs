use crate::{AppResult, Controls, DEFAULT_NAME, Signals, app_error};
use oxiview::input::{NodeSemantics, SemanticRole};
use oxiview::reactive::untrack;
use oxiview::style::{
    Alignment, AppearanceMode, ContentAlignment, Edges, FlexDirection, FlexWrap, LayoutPatch,
    LayoutStyle, Length, Position, Style, StylePatch,
    linear::{LinearPalette, TypeRole},
};
use oxiview::text::{TextStyle, linear_text_style};
use oxiview::widgets::{
    collection::ListRow,
    controls::{ScrollbarAxis, ToggleKind},
    keycap,
};
use oxiview::{NodeId, ReactiveError, ScrollAxes, Size, UiError, UiTree, View, effect, node, text};
use std::{cell::Cell, rc::Rc};

pub(crate) const WIDTH: u32 = 728;
pub(crate) const HEIGHT: u32 = 484;
pub(crate) const SIZE: Size = Size::new(WIDTH as f64, HEIGHT as f64);
pub(crate) const ROW_HEIGHT: f64 = 32.;
const TEAMS: [&str; 10] = [
    "Design",
    "Engineering",
    "Research",
    "Product",
    "Support",
    "Operations",
    "Marketing",
    "Editorial",
    "Finance",
    "People",
];
const RECORDS: [&str; 12] = [
    "Review notes",
    "Weekly plan",
    "Meeting agenda",
    "Project brief",
    "Decision log",
    "Release checklist",
    "Open questions",
    "Kickoff notes",
    "Draft proposal",
    "Feedback summary",
    "Status update",
    "Handoff notes",
];
pub(crate) const COUNT: usize = TEAMS.len() * RECORDS.len();

const fn px(points: f64) -> Length {
    Length::Points(points)
}

const PAGE_MARGIN: f64 = 18.;
const PANEL_PADDING: f64 = 20.;
const PANEL_BORDER: f64 = 1.;
const PANEL_GAP: f64 = 20.;
const FORM_WIDTH: f64 = 312.;
const LIST_WIDTH: f64 = 224.;
const TWO_COLUMN_WIDTH: f64 =
    2. * (PAGE_MARGIN + PANEL_PADDING + PANEL_BORDER) + FORM_WIDTH + PANEL_GAP + LIST_WIDTH;

pub(crate) struct Labels {
    deterministic: bool,
}

impl Labels {
    pub(crate) fn new(deterministic: bool) -> Self {
        Self { deterministic }
    }

    fn style(&self, role: TypeRole, secondary: bool) -> TextStyle {
        let palette = LinearPalette::light();
        let ink = if secondary {
            palette.text_secondary
        } else {
            palette.text_primary
        };
        let mut style = linear_text_style(role, ink);
        if self.deterministic {
            style.family = Some("Noto Sans, Oxiview Editing Fixture".into());
        }
        style
    }

    fn control(&self, role: TypeRole) -> TextStyle {
        if self.deterministic {
            self.style(role, false)
        } else {
            TextStyle::default()
        }
    }

    fn label(&self, value: &str, role: TypeRole, secondary: bool) -> View {
        text(value, self.style(role, secondary))
            .theme_type(if secondary {
                "gallery-secondary"
            } else {
                "gallery-ink"
            })
            .style(Style {
                hit_test: false,
                ..Default::default()
            })
    }

    pub(crate) fn record(&self, row: ListRow, numbered: bool) -> View {
        let team_index = row.index % TEAMS.len();
        let team = TEAMS[team_index];
        let title = RECORDS[(row.index / TEAMS.len() + team_index) % RECORDS.len()];
        let name = format!("{team} · {title}");
        let mut result = node()
            .style(Style {
                hit_test: false,
                layout: LayoutStyle {
                    padding: Edges {
                        left: px(12.),
                        right: px(4.),
                        ..Edges::all(px(0.))
                    },
                    align_items: Alignment::Center,
                    column_gap: px(12.),
                    ..Default::default()
                },
                ..Default::default()
            })
            .semantics(NodeSemantics::new(SemanticRole::ListItem, name));
        if numbered {
            result = result.child(
                self.label(&format!("{:03}", row.key), TypeRole::TabularSm, true)
                    .theme_type("gallery-record-number"),
            );
        }
        result.child(
            layout(LayoutStyle {
                column_gap: px(3.),
                align_items: Alignment::Center,
                min_width: px(0.),
                ..Default::default()
            })
            .children([
                self.label(team, TypeRole::BodySm, false)
                    .theme_type("gallery-record-team"),
                self.label(&format!("· {title}"), TypeRole::BodySm, true),
            ]),
        )
    }
}

pub(crate) struct Nodes {
    #[cfg(test)]
    pub(crate) page: NodeId,
    columns: NodeId,
    pub(crate) form: NodeId,
    pub(crate) viewport: NodeId,
}

impl Nodes {
    pub(crate) fn resize(&self, tree: &mut UiTree, from: Size, to: Size) -> AppResult {
        let stacked = to.width() < TWO_COLUMN_WIDTH;
        if stacked != (from.width() < TWO_COLUMN_WIDTH) {
            let mut columns = tree.style(self.columns)?.clone();
            let mut form = tree.style(self.form)?.clone();
            if stacked {
                columns.layout.flex_direction = FlexDirection::Column;
                form.layout.width = Length::Auto;
            } else {
                columns.layout.flex_direction = FlexDirection::Row;
                form.layout.width = px(FORM_WIDTH);
            }
            tree.set_style(self.columns, columns)?;
            tree.set_style(self.form, form)?;
        }
        Ok(())
    }
}

pub(crate) fn mount(
    tree: &mut UiTree,
    controls: &Controls,
    labels: &Labels,
    signals: Signals,
) -> AppResult<Nodes> {
    #[cfg(test)]
    let page = Rc::new(Cell::new(None));
    let columns_id = Rc::new(Cell::new(None));
    let form_id = Rc::new(Cell::new(None));
    let header = gallery_header(controls, labels, signals)?;
    let form = name_form(tree, controls, labels, signals).on_mount(record_id(&form_id));
    let list = records_list(controls, labels, signals)?;

    let columns = layout(LayoutStyle {
        flex_grow: 1.,
        min_width: px(0.),
        row_gap: px(PANEL_GAP),
        column_gap: px(PANEL_GAP),
        ..Default::default()
    })
    .children([form, list])
    .on_mount(record_id(&columns_id));
    let canvas = themed(
        "gallery-canvas",
        LayoutPatch {
            flex_grow: Some(1.),
            flex_shrink: Some(0.),
            min_width: Some(px(0.)),
            padding: Some(Edges::all(px(PANEL_PADDING))),
            border_width: Some(Edges::all(PANEL_BORDER)),
            ..Default::default()
        },
    )
    .child(columns);
    let appearance_sig = signals.appearance;
    let shell = themed(
        "gallery-shell",
        LayoutPatch {
            width: Some(Length::Percent(1.)),
            height: Some(Length::Percent(1.)),
            flex_direction: Some(FlexDirection::Column),
            row_gap: Some(px(14.)),
            padding: Some(Edges::all(px(PAGE_MARGIN))),
            ..Default::default()
        },
    )
    .auto_scroll(ScrollAxes::VERTICAL)
    .on_binding(move |shell_id, sender| {
        effect(move || {
            let next = appearance_sig.get()?;
            sender
                .update(shell_id, move |tree| {
                    let is_dark = usize::from(tree.linear_palette() == LinearPalette::dark());
                    if is_dark != next {
                        tree.set_appearance_mode(if next == 0 {
                            AppearanceMode::Light
                        } else {
                            AppearanceMode::Dark
                        })?;
                    }
                    Ok(())
                })
                .map_err(|error| ReactiveError::User(error.to_string()))
        })
        .map(|_| ())
        .map_err(|error| UiError::Reactive(error.to_string()))
    })
    .children([header, canvas]);
    #[cfg(test)]
    let shell = shell.on_mount(record_id(&page));
    tree.mount(tree.root(), shell)?;

    Ok(Nodes {
        #[cfg(test)]
        page: page.get().ok_or_else(|| app_error("Page did not mount"))?,
        columns: columns_id
            .get()
            .ok_or_else(|| app_error("Columns did not mount"))?,
        form: form_id
            .get()
            .ok_or_else(|| app_error("Form did not mount"))?,
        viewport: controls
            .records_viewport
            .node()
            .ok_or_else(|| app_error("Record viewport did not mount"))?,
    })
}

fn gallery_header(controls: &Controls, labels: &Labels, signals: Signals) -> AppResult<View> {
    let button = labels.control(TypeRole::LabelLg);
    let appearance = controls.appearance.bound_view(
        "Appearance",
        ["Light", "Dark"],
        button,
        signals.appearance,
    )?;
    let shortcuts = layout(LayoutStyle {
        justify_content: ContentAlignment::Start,
        ..row(4.)
    })
    .children([
        keycap("Tab"),
        labels.label("move ·", TypeRole::BodySm, true),
        keycap("Space"),
        labels.label("or", TypeRole::BodySm, true),
        keycap("Enter"),
        labels.label("activate", TypeRole::BodySm, true),
    ]);
    let title = layout(column(4.)).children([
        labels.label("Widget Gallery", TypeRole::HeadlineLg, false),
        shortcuts,
    ]);
    Ok(layout(LayoutStyle {
        flex_wrap: FlexWrap::Wrap,
        row_gap: px(8.),
        min_width: px(0.),
        ..row(16.)
    })
    .children([
        title,
        layout(LayoutStyle {
            flex_wrap: FlexWrap::Wrap,
            row_gap: px(4.),
            min_width: px(0.),
            ..row(8.)
        })
        .children([
            labels.label("Appearance", TypeRole::LabelSm, true),
            appearance,
        ]),
    ]))
}

fn name_form(tree: &UiTree, controls: &Controls, labels: &Labels, signals: Signals) -> View {
    let button = labels.control(TypeRole::LabelLg);
    let numbers = controls
        .numbers
        .bound_view(
            "Show row numbers",
            button,
            ToggleKind::Checkbox,
            signals.numbered,
        )
        .style_patch(StylePatch {
            layout: LayoutPatch {
                width: Some(Length::Percent(1.)),
                justify_content: Some(ContentAlignment::Start),
                ..Default::default()
            },
            ..Default::default()
        });

    let heading = |name: &str| labels.label(name, TypeRole::HeadlineMd, false);
    let caption = |name: &str| labels.label(name, TypeRole::LabelSm, true);

    let field = controls.name.bound_view_with_validation(
        "Workspace name",
        labels.control(TypeRole::BodyMd),
        signals.name,
        signals.error,
    );
    let input = layout(column(8.)).children([
        heading("Input"),
        layout(column(4.)).children([
            caption("Workspace name"),
            field.style_patch(StylePatch {
                layout: LayoutPatch {
                    min_height: Some(px(60.)),
                    flex_grow: Some(0.),
                    flex_shrink: Some(0.),
                    flex_basis: Some(Length::Auto),
                    ..Default::default()
                },
                ..Default::default()
            }),
        ]),
    ]);
    let choices = layout(column(4.)).children([heading("Choices"), layout(row(0.)).child(numbers)]);
    let [apply, reset, finish] = action_buttons(tree, controls, labels, signals);
    let status_sig = signals.status;
    let actions = layout(column(8.)).children([
        heading("Actions"),
        layout(LayoutStyle {
            justify_content: ContentAlignment::Start,
            flex_wrap: FlexWrap::Wrap,
            row_gap: px(8.),
            ..row(8.)
        })
        .children([apply, reset, finish]),
        labels
            .label("No name applied.", TypeRole::BodySm, true)
            .bind_text(move || status_sig.get()),
    ]);
    layout(LayoutStyle {
        width: px(FORM_WIDTH),
        min_width: px(0.),
        ..column(12.)
    })
    .children([input, rule(), choices, rule(), actions])
}

fn action_buttons(
    tree: &UiTree,
    controls: &Controls,
    labels: &Labels,
    signals: Signals,
) -> [View; 3] {
    let button = labels.control(TypeRole::LabelLg);
    let reset = controls.reset.view("Reset name", button.clone(), move || {
        let _ = signals.name.set_if_changed(DEFAULT_NAME.to_owned());
        let _ = signals.pending_name.set_if_changed(None);
        let _ = signals.loading.set_if_changed(false);
        let _ = signals.finish_enabled.set_if_changed(false);
        let _ = signals
            .status
            .set_if_changed("Name reset. Ready to apply.".into());
    });

    let sender = tree.command_sender();
    let name_control = controls.name.clone();
    let apply = controls
        .apply
        .primary_view("Apply name", button.clone(), move || {
            let is_invalid = untrack(|| signals.error.get()).ok().flatten().is_some();
            let pending = untrack(|| signals.pending_name.get()).ok().flatten();
            if !is_invalid && pending.is_none() {
                let trimmed = untrack(|| signals.name.get())
                    .unwrap_or_default()
                    .trim()
                    .to_owned();
                let _ = signals.pending_name.set_if_changed(Some(trimmed));
                let _ = signals.loading.set_if_changed(true);
                let _ = signals.finish_enabled.set_if_changed(true);
                let _ = signals
                    .status
                    .set_if_changed("Applying name… Select Finish to complete.".into());
            } else if is_invalid && let Some(field_id) = name_control.node() {
                let _ = sender.focus(field_id);
            }
        });
    let apply = controls.apply.bind_loading(apply, signals.loading);

    let finish = controls.finish.view("Finish", button, move || {
        if let Some(applied) = untrack(|| signals.pending_name.get()).ok().flatten() {
            let _ = signals.pending_name.set_if_changed(None);
            let _ = signals.loading.set_if_changed(false);
            let _ = signals.finish_enabled.set_if_changed(false);
            let _ = signals
                .status
                .set_if_changed(format!("Applied “{applied}”."));
        }
    });
    let finish = controls.finish.bind_enabled(finish, signals.finish_enabled);

    [apply, reset, finish]
}

fn records_list(controls: &Controls, labels: &Labels, signals: Signals) -> AppResult<View> {
    let scrollbar = controls.scrollbar.bound_view(
        ScrollbarAxis::Vertical,
        "Sample records scroll",
        &controls.records_viewport,
    )?;

    let range_sig = signals.range_text;
    let records_header = layout(LayoutStyle {
        flex_wrap: FlexWrap::Wrap,
        row_gap: px(4.),
        ..row(8.)
    })
    .children([
        labels.label("Sample records", TypeRole::HeadlineMd, false),
        labels
            .label("", TypeRole::TabularSm, true)
            .bind_text(move || range_sig.get()),
    ]);
    let records_viewport = controls.records_viewport.mount_virtual(
        layout(LayoutStyle {
            position: Position::Relative,
            flex_grow: 1.,
            min_width: px(0.),
            min_height: px(4. * ROW_HEIGHT),
            ..Default::default()
        })
        .semantics(NodeSemantics::new(SemanticRole::List, "Sample records")),
    );
    let records_panel = themed(
        "gallery-records",
        LayoutPatch {
            flex_grow: Some(1.),
            column_gap: Some(px(4.)),
            border_width: Some(Edges::all(1.)),
            padding: Some(Edges {
                left: px(4.),
                right: px(4.),
                top: px(10.),
                bottom: px(10.),
            }),
            ..Default::default()
        },
    )
    .children([records_viewport, scrollbar]);
    Ok(layout(LayoutStyle {
        flex_grow: 1.,
        min_width: px(0.),
        ..column(8.)
    })
    .children([records_header, records_panel]))
}

fn record_id(slot: &Rc<Cell<Option<NodeId>>>) -> impl FnOnce(NodeId) + 'static {
    let slot = slot.clone();
    move |id| slot.set(Some(id))
}

fn layout(layout: LayoutStyle) -> View {
    node().style(Style {
        layout,
        ..Default::default()
    })
}

fn themed(widget: &str, layout: LayoutPatch) -> View {
    node().theme_type(widget).style_patch(StylePatch {
        layout,
        ..Default::default()
    })
}

fn column(gap: f64) -> LayoutStyle {
    LayoutStyle {
        flex_direction: FlexDirection::Column,
        flex_shrink: 0.,
        row_gap: px(gap),
        ..Default::default()
    }
}

fn row(gap: f64) -> LayoutStyle {
    LayoutStyle {
        align_items: Alignment::Center,
        justify_content: ContentAlignment::SpaceBetween,
        column_gap: px(gap),
        flex_shrink: 0.,
        ..Default::default()
    }
}

fn rule() -> View {
    themed(
        "gallery-rule",
        LayoutPatch {
            height: Some(px(1.)),
            flex_shrink: Some(0.),
            ..Default::default()
        },
    )
}
