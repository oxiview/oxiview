//! Persistent log viewer shell and its retained control handles.

mod records;
mod style;

pub(crate) use records::{
    apply_record_style, compact, disclosure_indicator, heading_indicator, heading_label,
    list_line_typeface, list_message_width, list_row, severity_text, table_item,
};

use style::{
    BASE, CANVAS, ELEVATED, INK, LINE, MUTED, caption, fill, label, pad, px, surface, typeface,
};

use crate::{
    app::{Intent, Intents, Mode},
    model::Severity,
};
use oxiview_core::{
    FocusPolicy, NodeId, NodeSemantics, PointerEventKind, TextStyle, TextSystem, View, node,
};
use oxiview_platform::PointerButton;
use oxiview_style::{
    Alignment, Edges, FlexDirection, FlexWrap, LayoutPatch, LayoutStyle, Length, Overflow,
    Position, Style, StylePatch,
    linear::{LinearMetrics, TypeRole},
};
use oxiview_widgets::controls::{
    Button, Scrollbar, ScrollbarAxis, Segmented, TextField, Toggle, ToggleKind,
};
use oxiview_window::Error;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

pub(crate) const LIST_HEIGHT: f64 = LinearMetrics::COMPACT_ROW_MAX;
pub(crate) const TABLE_HEIGHT: f64 = LinearMetrics::COMPACT_ROW_MAX;
pub(crate) const HEADER_HEIGHT: f64 = LinearMetrics::COMPACT_ROW_MAX;
pub(crate) const DISCLOSURE_EDGE: f64 = 29.;
const DETAIL_TEXT_PADDING: f64 = LinearMetrics::SPACE_4;

#[derive(Clone, Default)]
pub(crate) struct Slot(Rc<Cell<Option<NodeId>>>);

impl Slot {
    fn mount(&self, view: View) -> View {
        let slot = self.0.clone();
        view.on_mount(move |id| slot.set(Some(id)))
    }

    pub(crate) fn get(&self) -> Result<NodeId, Error> {
        self.0
            .get()
            .ok_or_else(|| Error::Application("Expected a mounted log viewer node".into()))
    }
}

#[derive(Clone)]
pub(crate) struct Ui {
    pub(crate) text: Rc<RefCell<TextSystem>>,
    pub(crate) open: Button,
    pub(crate) copy: Button,
    pub(crate) severity: [Toggle; 5],
    pub(crate) follow: Toggle,
    pub(crate) resume: Button,
    pub(crate) mode: Segmented,
    pub(crate) search: TextField,
    pub(crate) collection: Slot,
    pub(crate) header: Slot,
    pub(crate) legend: Slot,
    pub(crate) detail: Slot,
    pub(crate) detail_body: Slot,
    pub(crate) detail_label: Slot,
    pub(crate) empty: Slot,
    pub(crate) title: Slot,
    pub(crate) status: Slot,
    pub(crate) count: Slot,
    pub(crate) arrivals: Slot,
    pub(crate) horizontal: Scrollbar,
    pub(crate) horizontal_bar: Slot,
    pub(crate) vertical: Scrollbar,
    intents: Intents,
}

pub(crate) struct Inputs {
    mode: View,
    header: View,
    vertical: View,
    horizontal: View,
}

impl Ui {
    pub(crate) fn new(text: TextSystem, intents: Intents) -> Self {
        Self {
            text: Rc::new(RefCell::new(text)),
            open: Button::default(),
            copy: Button::default(),
            severity: Default::default(),
            follow: Toggle::default(),
            resume: Button::default(),
            mode: Segmented::default(),
            search: TextField::new(""),
            collection: Slot::default(),
            header: Slot::default(),
            legend: Slot::default(),
            detail: Slot::default(),
            detail_body: Slot::default(),
            detail_label: Slot::default(),
            empty: Slot::default(),
            title: Slot::default(),
            status: Slot::default(),
            count: Slot::default(),
            arrivals: Slot::default(),
            horizontal: Scrollbar::default(),
            horizontal_bar: Slot::default(),
            vertical: Scrollbar::default(),
            intents,
        }
    }

    pub(crate) fn inputs(&self) -> Result<Inputs, Error> {
        let queue = self.intents.clone();
        let mode = self.mode.view(
            self.text.clone(),
            "Record presentation",
            ["List", "Table"],
            typeface(TypeRole::LabelLg),
            move |index| {
                queue.push(Intent::Mode(if index == 0 {
                    Mode::List
                } else {
                    Mode::Table
                }))
            },
        )?;
        let queue = self.intents.clone();
        let vertical = self.vertical.view(
            ScrollbarAxis::Vertical,
            "Vertical position",
            move |offset| queue.push(Intent::Scrollbar(ScrollbarAxis::Vertical, offset)),
        )?;
        let queue = self.intents.clone();
        let horizontal = self.horizontal.view(
            ScrollbarAxis::Horizontal,
            "Horizontal position",
            move |offset| queue.push(Intent::Scrollbar(ScrollbarAxis::Horizontal, offset)),
        )?;
        let queue = self.intents.clone();
        let header = node().on_pointer(move |event, _, commands| {
            if pointer_interaction(event.kind, event.button, event.buttons) {
                match event.kind {
                    PointerEventKind::Down => commands.capture(event.current_target),
                    PointerEventKind::Up => commands.release_capture(event.current_target),
                    _ => {}
                }
                queue.push(Intent::Heading(*event));
            }
        });
        Ok(Inputs {
            mode,
            header,
            vertical,
            horizontal,
        })
    }
}

fn pointer_interaction(kind: PointerEventKind, button: Option<PointerButton>, buttons: u8) -> bool {
    match kind {
        PointerEventKind::Down | PointerEventKind::Up => button == Some(PointerButton::Primary),
        PointerEventKind::Move => buttons & 1 != 0,
        PointerEventKind::Cancel => true,
        _ => false,
    }
}

fn rule() -> View {
    surface(
        Style {
            layout: LayoutStyle {
                height: px(LinearMetrics::BORDER_WIDTH),
                flex_shrink: 0.,
                ..Default::default()
            },
            hit_test: false,
            ..Default::default()
        },
        LINE,
    )
}

fn bar(height: f64) -> Style {
    Style {
        layout: LayoutStyle {
            height: px(height),
            flex_shrink: 0.,
            padding: pad(LinearMetrics::SPACE_4, 0.),
            column_gap: px(LinearMetrics::SPACE_2),
            align_items: Alignment::Center,
            ..Default::default()
        },
        ..Default::default()
    }
}

fn shell_patch() -> StylePatch {
    StylePatch {
        layout: LayoutStyle {
            width: Length::Percent(1.),
            height: Length::Percent(1.),
            flex_direction: FlexDirection::Column,
            ..Default::default()
        }
        .into(),
        ..Default::default()
    }
}

fn toolbar(ui: &Ui) -> View {
    let queue = ui.intents.clone();
    let open = ui.open.primary_view(
        ui.text.clone(),
        "Open…",
        typeface(TypeRole::LabelLg),
        move || queue.push(Intent::Open),
    );
    let queue = ui.intents.clone();
    let copy = ui
        .copy
        .view(
            ui.text.clone(),
            "Copy",
            typeface(TypeRole::LabelLg),
            move || queue.push(Intent::Copy),
        )
        .disabled(true);
    surface(bar(56.), BASE)
        .child(label(
            ui,
            "Log Viewer",
            typeface(TypeRole::HeadlineLg),
            LayoutStyle {
                width: px(128.),
                flex_shrink: 0.,
                ..Default::default()
            },
            INK,
        ))
        .child(open)
        .child(copy)
        .child(surface(
            Style {
                layout: LayoutStyle {
                    width: px(1.),
                    height: px(20.),
                    margin: pad(4., 0.),
                    ..Default::default()
                },
                hit_test: false,
                ..Default::default()
            },
            LINE,
        ))
        .child(caption(ui, "Search", Length::Auto, MUTED))
        .child(ui.search.view(
            ui.text.clone(),
            "Search records",
            typeface(TypeRole::BodyMd),
        ))
}

fn filters(ui: &Ui, mode: View) -> View {
    let queue = ui.intents.clone();
    let follow = ui.follow.view(
        ui.text.clone(),
        "Follow",
        typeface(TypeRole::LabelLg),
        ToggleKind::Switch,
        false,
        move |checked| queue.push(Intent::Follow(checked)),
    );
    let mut filter_bar = bar(44.);
    filter_bar.layout.height = Length::Auto;
    filter_bar.layout.min_height = px(44.);
    filter_bar.layout.padding = pad(16., 4.);
    filter_bar.layout.flex_wrap = FlexWrap::Wrap;
    filter_bar.layout.row_gap = px(5.);
    surface(filter_bar, BASE)
        .child(caption(ui, "Level", px(40.), MUTED))
        .children(
            Severity::ALL
                .into_iter()
                .enumerate()
                .map(|(index, severity)| {
                    let queue = ui.intents.clone();
                    ui.severity[index].view(
                        ui.text.clone(),
                        severity.label(),
                        typeface(TypeRole::LabelLg),
                        ToggleKind::Checkbox,
                        true,
                        move |checked| queue.push(Intent::Severity(severity, checked)),
                    )
                }),
        )
        .child(node().style(Style {
            layout: fill(),
            hit_test: false,
            ..Default::default()
        }))
        .child(mode)
        .child(follow)
}

fn collection(ui: &Ui, header: View, vertical: View, horizontal: View) -> View {
    let queue = ui.intents.clone();
    let list = surface(
        Style {
            layout: LayoutStyle {
                position: Position::Relative,
                ..fill()
            },
            overflow: Overflow::Clip,
            stationary_hover_updates: true,
            ..Default::default()
        },
        "log-records",
    )
    .focusable(FocusPolicy::Tab)
    .semantics(NodeSemantics {
        role: "list".into(),
        label: "Log records".into(),
        ..Default::default()
    })
    .on_pointer(move |event, _, commands| {
        if pointer_interaction(event.kind, event.button, event.buttons) {
            match event.kind {
                PointerEventKind::Down => commands.capture(event.current_target),
                PointerEventKind::Up => commands.release_capture(event.current_target),
                _ => {}
            }
            queue.push(Intent::RecordPointer(*event));
        }
    });
    let header_box = Style {
        layout: LayoutStyle {
            position: Position::Relative,
            height: px(HEADER_HEIGHT),
            flex_shrink: 0.,
            ..Default::default()
        },
        overflow: Overflow::Clip,
        ..Default::default()
    };
    let legend = surface(
        Style {
            layout: LayoutStyle {
                padding: pad(13., 0.),
                align_items: Alignment::Center,
                ..header_box.layout.clone()
            },
            ..header_box
        },
        BASE,
    )
    .child(caption(ui, "Record", px(68.), MUTED))
    .child(caption(ui, "Time", px(80.), MUTED))
    .child(caption(ui, "Level", px(48.), MUTED))
    .child(caption(ui, "Message", Length::Auto, MUTED));
    let empty = ui.empty.mount(label(
        ui,
        "No records match the current filters.",
        typeface(TypeRole::LabelLg),
        LayoutStyle {
            position: Position::Absolute,
            inset: Edges {
                top: px(19.),
                left: px(16.),
                right: px(16.),
                bottom: Length::Auto,
            },
            ..Default::default()
        },
        MUTED,
    ));
    node()
        .style(Style {
            layout: LayoutStyle {
                flex_direction: FlexDirection::Column,
                ..fill()
            },
            ..Default::default()
        })
        .child(rule())
        .child(
            node()
                .style(Style {
                    layout: fill(),
                    ..Default::default()
                })
                .child(
                    surface(
                        Style {
                            layout: LayoutStyle {
                                flex_direction: FlexDirection::Column,
                                ..fill()
                            },
                            ..Default::default()
                        },
                        BASE,
                    )
                    .child(ui.legend.mount(legend))
                    .child(ui.header.mount(header.style(Style {
                        layout: LayoutStyle {
                            ..header_box.layout
                        },
                        ..header_box
                    })))
                    .child(
                        node()
                            .style(Style {
                                layout: LayoutStyle {
                                    position: Position::Relative,
                                    ..fill()
                                },
                                ..Default::default()
                            })
                            .child(ui.collection.mount(list))
                            .child(empty),
                    ),
                )
                .child(vertical_rail(vertical)),
        )
        .child(
            ui.horizontal_bar.mount(
                node()
                    .style(Style {
                        layout: LayoutStyle {
                            height: px(12.),
                            flex_direction: FlexDirection::Column,
                            margin: Edges {
                                right: px(12.),
                                ..Edges::all(px(0.))
                            },
                            flex_shrink: 0.,
                            ..Default::default()
                        },
                        ..Default::default()
                    })
                    .child(horizontal),
            ),
        )
}

fn vertical_rail(track: View) -> View {
    node()
        .style(Style {
            layout: LayoutStyle {
                width: px(12.),
                flex_direction: FlexDirection::Column,
                flex_shrink: 0.,
                ..Default::default()
            },
            ..Default::default()
        })
        .child(surface(bar(HEADER_HEIGHT), BASE))
        .child(track.style_patch(StylePatch {
            layout: LayoutPatch {
                flex_grow: Some(1.),
                ..Default::default()
            },
            ..Default::default()
        }))
}

fn detail(ui: &Ui) -> View {
    let body = label(
        ui,
        "Select a record to inspect its complete contents.",
        detail_typeface(),
        LayoutStyle {
            width: Length::Percent(1.),
            padding: pad(DETAIL_TEXT_PADDING, 7.),
            flex_shrink: 0.,
            ..Default::default()
        },
        INK,
    );
    node()
        .style(Style {
            layout: LayoutStyle {
                height: px(150.),
                flex_direction: FlexDirection::Column,
                flex_shrink: 0.,
                ..Default::default()
            },
            ..Default::default()
        })
        .child(rule())
        .child(
            surface(bar(32.), BASE)
                .child(caption(ui, "Record detail", px(104.), MUTED))
                .child(ui.detail_label.mount(caption(ui, "", Length::Auto, MUTED))),
        )
        .child(
            ui.detail.mount(
                surface(
                    Style {
                        layout: LayoutStyle {
                            flex_direction: FlexDirection::Column,
                            ..fill()
                        },
                        overflow: Overflow::Clip,
                        ..Default::default()
                    },
                    ELEVATED,
                )
                .semantics(NodeSemantics {
                    role: "document".into(),
                    label: "Selected log record".into(),
                    ..Default::default()
                })
                .child(ui.detail_body.mount(body)),
            ),
        )
}

pub(crate) fn detail_typeface() -> TextStyle {
    typeface(TypeRole::CodeMd)
}

fn footer(ui: &Ui) -> View {
    let queue = ui.intents.clone();
    let resume = ui.resume.view(
        ui.text.clone(),
        "Resume follow",
        typeface(TypeRole::LabelLg),
        move || queue.push(Intent::Follow(true)),
    );
    node()
        .style(Style {
            layout: LayoutStyle {
                flex_direction: FlexDirection::Column,
                ..Default::default()
            },
            ..Default::default()
        })
        .child(rule())
        .child(
            surface(bar(36.), BASE)
                .child(ui.title.mount(caption(ui, "", px(116.), MUTED)))
                .child(ui.count.mount(caption(ui, "", px(128.), INK)))
                .child(ui.status.mount(label(
                    ui,
                    "",
                    typeface(TypeRole::BodySm),
                    LayoutStyle {
                        height: px(TypeRole::BodySm.metrics().line_height),
                        ..fill()
                    },
                    MUTED,
                )))
                .child(
                    ui.arrivals
                        .mount(caption(ui, "", Length::Auto, "log-arrivals")),
                )
                .child(resume),
        )
}

oxiview_macros::oxi_module!("src/screen.oxi");
