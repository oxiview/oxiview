use crate::{AppResult, Controls, Intent, Intents, app_error};
use oxiview_base::Size;
use oxiview_core::{
    NodeId, NodeSemantics, TextStyle, TextSystem, UiTree, View, linear_text_style, node, text,
};
use oxiview_style::{
    Alignment, ContentAlignment, Edges, FlexDirection, FlexWrap, LayoutPatch, LayoutStyle, Length,
    Position, Style, StylePatch,
    linear::{LinearPalette, TypeRole},
};
use oxiview_widgets::{
    collection::ListRow,
    controls::{ScrollbarAxis, ToggleKind},
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

pub(crate) const WIDTH: u32 = 728;
pub(crate) const HEIGHT: u32 = 484;
pub(crate) const SIZE: Size = Size::new(728., 484.);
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

const PAGE_MARGIN: f64 = 20.;
const PANEL_PADDING: f64 = 24.;
const PANEL_BORDER: f64 = 1.;
const PANEL_GAP: f64 = 24.;
const FORM_WIDTH: f64 = 312.;
const LIST_WIDTH: f64 = 224.;
const TWO_COLUMN_WIDTH: f64 =
    2. * (PAGE_MARGIN + PANEL_PADDING + PANEL_BORDER) + FORM_WIDTH + PANEL_GAP + LIST_WIDTH;

pub(crate) struct Labels {
    system: Rc<RefCell<TextSystem>>,
    deterministic: bool,
}

impl Labels {
    pub(crate) fn new(deterministic: bool) -> AppResult<Self> {
        let mut system = if deterministic {
            TextSystem::without_system_fonts()
        } else {
            TextSystem::new()
        };
        if deterministic {
            system
                .register_font(
                    include_bytes!("../../../crates/oxiview-text/tests/fonts/NotoSans.ttf")
                        .to_vec(),
                )
                .map_err(app_error)?;
        }
        Ok(Self {
            system: Rc::new(RefCell::new(system)),
            deterministic,
        })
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
            style.family = Some("Noto Sans".into());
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
        text(self.system.clone(), value, self.style(role, secondary))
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
            .semantics(NodeSemantics {
                role: "listitem".into(),
                label: name.clone(),
                ..Default::default()
            });
        if numbered {
            result = result.child(self.label(&format!("{:03}", row.key), TypeRole::CodeSm, true));
        }
        result.child(self.label(&name, TypeRole::BodySm, false))
    }
}

pub(crate) struct Nodes {
    pub(crate) page: NodeId,
    canvas: NodeId,
    columns: NodeId,
    form: NodeId,
    pub(crate) viewport: NodeId,
    pub(crate) range: NodeId,
    pub(crate) status: NodeId,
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

    pub(crate) fn sync_page_extent(&self, tree: &mut UiTree, viewport: Size) -> AppResult {
        let bottom = tree.layout_bounds(self.canvas)?.edges()[3];
        tree.set_scroll_content_extent(
            self.page,
            Size::new(viewport.width(), bottom + PAGE_MARGIN),
        )?;
        Ok(())
    }
}

pub(crate) fn mount(
    tree: &mut UiTree,
    controls: &Controls,
    labels: &Labels,
    intents: &Intents,
) -> AppResult<Nodes> {
    let page = Rc::new(Cell::new(None));
    let canvas_id = Rc::new(Cell::new(None));
    let columns_id = Rc::new(Cell::new(None));
    let form_id = Rc::new(Cell::new(None));
    let viewport = Rc::new(Cell::new(None));
    let range = Rc::new(Cell::new(None));
    let status = Rc::new(Cell::new(None));
    let system = &labels.system;
    let button = labels.control(TypeRole::LabelLg);
    let emit = intents.clone();
    let appearance = controls.appearance.view(
        system.clone(),
        "Appearance",
        ["Light", "Dark"],
        button.clone(),
        move |index| emit.push(Intent::Appearance(index)),
    )?;
    let emit = intents.clone();
    let numbers = controls
        .numbers
        .view(
            system.clone(),
            "Show row numbers",
            button.clone(),
            ToggleKind::Checkbox,
            true,
            move |checked| emit.push(Intent::Numbers(checked)),
        )
        .style_patch(StylePatch {
            layout: LayoutPatch {
                width: Some(Length::Percent(1.)),
                justify_content: Some(ContentAlignment::Start),
                ..Default::default()
            },
            ..Default::default()
        });
    let emit = intents.clone();
    let reset = controls
        .reset
        .view(system.clone(), "Reset name", button.clone(), move || {
            emit.push(Intent::Reset)
        });
    let emit = intents.clone();
    let apply =
        controls
            .apply
            .primary_view(system.clone(), "Apply name", button.clone(), move || {
                emit.push(Intent::Apply)
            });
    let emit = intents.clone();
    let finish = controls
        .finish
        .view(system.clone(), "Finish", button, move || {
            emit.push(Intent::Finish)
        });
    let emit = intents.clone();
    let scrollbar =
        controls
            .scrollbar
            .view(ScrollbarAxis::Vertical, "Sample records scroll", move |y| {
                emit.push(Intent::Scroll(y))
            })?;

    let heading = |name: &str| labels.label(name, TypeRole::HeadlineMd, false);
    let caption = |name: &str| labels.label(name, TypeRole::LabelSm, true);

    let title = layout(column(4.)).children([
        labels.label("Widget Gallery", TypeRole::HeadlineLg, false),
        labels.label(
            "Tab to move. Space or Enter to activate.",
            TypeRole::BodySm,
            true,
        ),
    ]);
    let header = layout(LayoutStyle {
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
        .children([caption("Appearance"), appearance]),
    ]);

    let field = controls.name.view_with_validation(
        system.clone(),
        "Workspace name",
        labels.control(TypeRole::BodyMd),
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
            .on_mount(record_id(&status)),
    ]);
    let form = layout(LayoutStyle {
        width: px(FORM_WIDTH),
        min_width: px(0.),
        ..column(12.)
    })
    .children([input, rule(), choices, rule(), actions])
    .on_mount(record_id(&form_id));

    let records_header = layout(LayoutStyle {
        flex_wrap: FlexWrap::Wrap,
        row_gap: px(4.),
        ..row(8.)
    })
    .children([
        heading("Sample records"),
        labels
            .label("", TypeRole::CodeSm, true)
            .on_mount(record_id(&range)),
    ]);
    let records_viewport = layout(LayoutStyle {
        position: Position::Relative,
        flex_grow: 1.,
        min_width: px(0.),
        min_height: px(4. * ROW_HEIGHT),
        ..Default::default()
    })
    .semantics(NodeSemantics {
        role: "list".into(),
        label: "Sample records".into(),
        ..Default::default()
    })
    .on_mount(record_id(&viewport));
    let records_panel = themed(
        "gallery-records",
        LayoutPatch {
            flex_grow: Some(1.),
            column_gap: Some(px(4.)),
            border_width: Some(1.),
            padding: Some(Edges::all(px(4.))),
            ..Default::default()
        },
    )
    .children([records_viewport, scrollbar]);
    let list = layout(LayoutStyle {
        flex_grow: 1.,
        min_width: px(0.),
        ..column(8.)
    })
    .children([records_header, records_panel]);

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
            border_width: Some(PANEL_BORDER),
            ..Default::default()
        },
    )
    .child(columns)
    .on_mount(record_id(&canvas_id));
    let shell = themed(
        "gallery-shell",
        LayoutPatch {
            width: Some(Length::Percent(1.)),
            height: Some(Length::Percent(1.)),
            flex_direction: Some(FlexDirection::Column),
            row_gap: Some(px(16.)),
            padding: Some(Edges::all(px(PAGE_MARGIN))),
            ..Default::default()
        },
    )
    .children([header, canvas])
    .on_mount(record_id(&page));
    tree.mount(tree.root(), shell)?;

    Ok(Nodes {
        page: page.get().ok_or_else(|| app_error("Page did not mount"))?,
        canvas: canvas_id
            .get()
            .ok_or_else(|| app_error("Canvas did not mount"))?,
        columns: columns_id
            .get()
            .ok_or_else(|| app_error("Columns did not mount"))?,
        form: form_id
            .get()
            .ok_or_else(|| app_error("Form did not mount"))?,
        viewport: viewport
            .get()
            .ok_or_else(|| app_error("Record viewport did not mount"))?,
        range: range
            .get()
            .ok_or_else(|| app_error("Record range did not mount"))?,
        status: status
            .get()
            .ok_or_else(|| app_error("Action status did not mount"))?,
    })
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
