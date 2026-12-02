//! Project header, file collection, clipboard and status in the right workspace.

use super::*;
use oxiview::{ScrollAxes, style::FlexWrap};

// The clipboard heading and three actions occupy one line at this card width.
const CLIPBOARD_WIDTH: f64 = 336.;
const FILES_WIDTH: f64 = 200.;

impl WorkbenchView {
    pub(super) fn workspace(&self, state: &ProjectState, actions: &Actions) -> View {
        let folder =
            panel(
                LayoutStyle {
                    height: px(34.),
                    border_width: Edges::all(1.),
                    padding: padding(12., 0.),
                    ..row(8.)
                },
                "workbench-folder",
            )
            .child(label("Folder", TypeRole::BodySm, MUTED))
            .child(self.slots.folder.mount(
                label("", TypeRole::CodeSm, INK).style_patch(StylePatch {
                    layout: LayoutPatch {
                        min_width: Some(px(0.)),
                        flex_shrink: Some(1.),
                        ..Default::default()
                    },
                    overflow: Some(Overflow::Clip),
                    ..Default::default()
                }),
            ));
        let content = node()
            .auto_scroll(ScrollAxes::BOTH)
            .child(self.header(state, actions))
            .child(folder)
            .child(
                group(LayoutStyle {
                    flex_wrap: FlexWrap::Wrap,
                    min_width: px(CLIPBOARD_WIDTH),
                    flex_grow: 1.,
                    align_content: ContentAlignment::Stretch,
                    column_gap: px(12.),
                    row_gap: px(12.),
                    ..fixed()
                })
                .child(self.files())
                .child(self.clipboard(actions)),
            );
        let status = panel(
            LayoutStyle {
                height: px(28.),
                padding: padding(16., 0.),
                border_width: Edges {
                    top: 1.,
                    ..Edges::all(0.)
                },
                ..row(6.)
            },
            "workbench-divider",
        )
        .child(panel(
            LayoutStyle {
                width: px(6.),
                height: px(6.),
                ..fixed()
            },
            "workbench-status-dot",
        ))
        .child(
            self.slots
                .status
                .mount(label("", TypeRole::CaptionXs, SECONDARY)),
        );
        panel(column(0., 0., fill()), WORKSPACE)
            .child(self.slots.workspace_content.mount(content))
            .child(status)
    }

    fn header(&self, state: &ProjectState, actions: &Actions) -> View {
        let text = group(column(
            0.,
            3.,
            LayoutStyle {
                flex_basis: px(180.),
                ..fill()
            },
        ))
        .child(label(state.project.name(), TypeRole::DisplayLg, INK))
        .child(label(state.project.note(), TypeRole::BodySm, SECONDARY));
        let buttons = group(row(8.))
            .child(button(actions, &Button::default(), Action::ChooseFolder))
            .child(button(actions, &self.attach, Action::AttachFiles));
        group(LayoutStyle {
            justify_content: ContentAlignment::SpaceBetween,
            align_items: Alignment::Start,
            flex_wrap: FlexWrap::Wrap,
            row_gap: px(8.),
            column_gap: px(12.),
            ..fixed()
        })
        .child(text)
        .child(buttons)
    }

    fn files(&self) -> View {
        let count = panel(
            LayoutStyle {
                padding: padding(6., 1.),
                ..row(0.)
            },
            "workbench-count",
        )
        .child(
            self.slots
                .count
                .mount(label("", TypeRole::TabularSm, MUTED)),
        );
        let heading = group(LayoutStyle {
            justify_content: ContentAlignment::SpaceBetween,
            ..row(4.)
        })
        .child(label("Project files", TypeRole::TitleSm, INK))
        .child(count);
        card(LayoutStyle {
            min_width: px(FILES_WIDTH),
            min_height: px(156.),
            ..fill()
        })
        .child(heading)
        .child(self.slots.files.mount(group(column(0., 0., fill())).child(
            self.slots.empty_files.mount(label(
                "No files collected yet.",
                TypeRole::BodySm,
                SECONDARY,
            )),
        )))
    }

    fn clipboard(&self, actions: &Actions) -> View {
        let buttons = group(row(4.)).children(
            [Action::CopyText, Action::CopyPng, Action::Paste].map(|action| {
                let queue = actions.clone();
                Button::default()
                    .view(action.label(), typeface(TypeRole::CaptionXs), move || {
                        queue.borrow_mut().push_back(action);
                    })
                    .style_patch(StylePatch {
                        layout: LayoutPatch {
                            height: Some(px(26.)),
                            padding: Some(padding(6., 0.)),
                            ..Default::default()
                        },
                        ..Default::default()
                    })
            }),
        );
        let header = group(LayoutStyle {
            justify_content: ContentAlignment::SpaceBetween,
            flex_wrap: FlexWrap::Wrap,
            row_gap: px(4.),
            ..row(4.)
        })
        .child(label("Clipboard & drops", TypeRole::TitleSm, INK))
        .child(buttons);
        card(LayoutStyle {
            min_width: px(CLIPBOARD_WIDTH),
            flex_grow: 1.1,
            ..fill()
        })
        .child(header)
        .child(self.preview())
        .child(self.slots.pasted_text.mount(excerpt()))
        .child(self.slots.dropped_text.mount(excerpt()))
    }

    fn preview(&self) -> View {
        panel(
            LayoutStyle {
                padding: Edges::all(px(6.)),
                ..row(10.)
            },
            "workbench-preview",
        )
        .child(
            self.slots.preview.mount(
                panel(
                    LayoutStyle {
                        width: px(PREVIEW.width()),
                        height: px(PREVIEW.height()),
                        ..fixed()
                    },
                    "workbench-preview-mat",
                )
                .style_patch(StylePatch {
                    overflow: Some(Overflow::Clip),
                    ..Default::default()
                }),
            ),
        )
        .child(
            group(column(0., 0., fixed()))
                .child(
                    self.slots
                        .preview_label
                        .mount(label("", TypeRole::TitleSm, INK)),
                )
                .child(
                    self.slots
                        .preview_size
                        .mount(label("", TypeRole::TabularSm, SECONDARY)),
                ),
        )
    }
}
