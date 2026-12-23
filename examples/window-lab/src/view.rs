//! Persistent controls and semantic Linear Precision styling.

use crate::WindowResult;
use oxiview::{
    Button, ScrollAxes, Signal, TextArea, TextField, View, node, signal,
    style::{
        Alignment, Edges, FlexWrap, LayoutPatch,
        Length::{Percent, Points},
        StylePatch,
        linear::{LinearPalette, TypeRole},
    },
    text,
    text::{TextStyle, linear_text_style},
};
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Copy)]
pub(crate) enum Action {
    Open,
    Save,
    Copy,
    Wake,
    New,
}

#[derive(Clone)]
pub(crate) struct Ui {
    pub(crate) title: TextField,
    pub(crate) body: TextArea,
    pub(crate) secure: TextField,
    pub(crate) note: Signal<String>,
    pub(crate) status: Signal<String>,
    pub(crate) ticks: Signal<u64>,
    pub(crate) wakes: Signal<usize>,
    pub(crate) action: Rc<Cell<Option<Action>>>,
    pub(crate) copy: Button,
    pub(crate) open: Button,
    pub(crate) save: Button,
    pub(crate) wake: Button,
    pub(crate) new_window: Button,
}

impl Ui {
    pub(crate) fn new() -> WindowResult<Self> {
        let note = "Try typing Chinese here, then copy the note.\n你好，世界！";
        Ok(Self {
            title: TextField::new("Field notes"),
            body: TextArea::new(note).min_height(96.),
            secure: TextField::default()
                .secure(true)
                .with_placeholder("Try a sample password"),
            note: signal(note.to_owned())?,
            status: signal("Open and Save show paths only. Files are left unchanged.".into())?,
            ticks: signal(0)?,
            wakes: signal(0)?,
            action: Rc::default(),
            copy: Button::default(),
            open: Button::default(),
            save: Button::default(),
            wake: Button::default(),
            new_window: Button::default(),
        })
    }
}

fn page() -> StylePatch {
    StylePatch::layout(
        LayoutPatch::column(Points(16.))
            .size(Percent(1.), Percent(1.))
            .padding(Edges::all(Points(24.))),
    )
}

fn paper() -> StylePatch {
    StylePatch::layout(LayoutPatch {
        flex_shrink: Some(0.),
        ..LayoutPatch::column(Points(8.))
            .padding(Edges::all(Points(20.)))
            .border_width(Edges::all(1.))
    })
}

fn row() -> View {
    node().style_patch(StylePatch::layout(LayoutPatch {
        flex_wrap: Some(FlexWrap::Wrap),
        flex_shrink: Some(0.),
        row_gap: Some(Points(8.)),
        ..LayoutPatch::row(Points(8.)).align_items(Alignment::Center)
    }))
}

fn label(value: &str, role: TypeRole) -> View {
    text(
        value,
        linear_text_style(role, LinearPalette::light().text_primary),
    )
    .theme_type("lab-ink")
}

fn header(ui: &Ui) -> View {
    let ticks = ui.ticks;
    let wakes = ui.wakes;
    row().children([
        label("Window Lab", TypeRole::HeadlineLg)
            .style_patch(StylePatch::layout(LayoutPatch::fill())),
        label("", TypeRole::TabularSm)
            .theme_type("lab-hint")
            .bind_text(move || {
                Ok(format!(
                    "Timer  {} s   ·   Replies  {}",
                    ticks.get()?,
                    wakes.get()?
                ))
            }),
        ui.new_window
            .view("New window", TextStyle::default(), queue(ui, Action::New)),
    ])
}

fn actions(ui: &Ui) -> View {
    row().children([
        ui.copy
            .primary_view("Copy note", TextStyle::default(), queue(ui, Action::Copy)),
        ui.open
            .view("Open…", TextStyle::default(), queue(ui, Action::Open)),
        ui.save
            .view("Save as…", TextStyle::default(), queue(ui, Action::Save)),
        ui.wake
            .view("Ping worker", TextStyle::default(), queue(ui, Action::Wake)),
    ])
}

fn queue(ui: &Ui, action: Action) -> impl FnMut() + 'static {
    let pending = ui.action.clone();
    move || pending.set(Some(action))
}

fn status(ui: &Ui) -> View {
    let message = ui.status;
    label("", TypeRole::BodySm)
        .theme_type("lab-hint")
        .ellipsis()
        .bind_text(move || message.get())
}

oxiview::oxi_module!("src/screen.oxi");
