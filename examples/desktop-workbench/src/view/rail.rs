//! Full-height navigation over the native sidebar material or its painted fallback.

use super::*;
use oxiview::{
    desktop::{LogicalKey, ShortcutPlatform},
    input::{
        Action as UiAction, FocusPolicy, KeyBinding, KeyChord, Keymap, NodeSemantics, SemanticRole,
    },
    widgets::controls::keycap,
};

const NEW_WINDOW: &str = "workbench.new-window";

pub(super) fn bind_new_window(tree: &mut UiTree, actions: &Actions) -> Result<(), Error> {
    let root = tree.root();
    let actions = actions.clone();
    tree.register_action(
        root,
        UiAction::new(NEW_WINDOW, Action::NewWindow.label()),
        move |_, _, _| {
            actions.borrow_mut().push_back(Action::NewWindow);
        },
    )?;
    let chord = KeyChord::logical(
        LogicalKey::Character("n".into()),
        ShortcutPlatform::current().primary_modifier(),
    );
    tree.set_keymap(
        root,
        Keymap::new([KeyBinding::new(NEW_WINDOW, [chord])]).map_err(app_error)?,
    )?;
    Ok(())
}

impl WorkbenchView {
    pub(super) fn rail(&self, state: &ProjectState, actions: &Actions) -> View {
        let title = group(LayoutStyle {
            padding: padding(6., 2.),
            ..column(0., 0., fixed())
        })
        .child(label("Desktop Workbench", TypeRole::TitleSm, INK))
        .child(label("Project workspace", TypeRole::CaptionXs, SECONDARY));
        let stack = self.slots.rail_stack.mount(
            node()
                .child(title)
                .child(project_group(state, actions))
                .child(self.chrome_group(actions)),
        );
        let hint = group(LayoutStyle {
            padding: padding(6., 0.),
            ..row(6.)
        })
        .child(keycap("⌘N"))
        .child(label("Sibling window", TypeRole::CaptionXs, MUTED));
        self.slots.rail.mount(
            panel(
                LayoutStyle {
                    width: px(196.),
                    justify_content: ContentAlignment::SpaceBetween,
                    border_width: Edges {
                        right: 1.,
                        ..Edges::all(0.)
                    },
                    padding: Edges {
                        bottom: px(14.),
                        ..padding(12., 0.)
                    },
                    ..column(0., 0., fixed())
                },
                "workbench-rail",
            )
            .child(stack)
            .child(hint),
        )
    }

    fn chrome_group(&self, actions: &Actions) -> View {
        panel(
            LayoutStyle {
                padding: Edges {
                    top: px(10.),
                    ..Edges::all(px(0.))
                },
                border_width: Edges {
                    top: 1.,
                    ..Edges::all(0.)
                },
                ..column(0., 6., fixed())
            },
            "workbench-divider",
        )
        .child(
            group(LayoutStyle {
                padding: padding(6., 0.),
                ..fixed()
            })
            .child(label("CHROME", TypeRole::CaptionXs, MUTED)),
        )
        .child(setting(
            actions,
            Action::ToggleMaterial,
            "Material",
            &self.slots.material,
        ))
        .child(setting(
            actions,
            Action::ToggleTitleBar,
            "Title Bar",
            &self.slots.title_bar,
        ))
    }
}

fn project_group(state: &ProjectState, actions: &Actions) -> View {
    let heading = group(LayoutStyle {
        padding: Edges {
            bottom: px(4.),
            ..padding(8., 0.)
        },
        ..fixed()
    })
    .child(label("WORKSPACE", TypeRole::CaptionXs, MUTED));
    let active = panel(
        LayoutStyle {
            height: px(28.),
            ..row(6.)
        },
        "workbench-project",
    )
    .child(panel(
        LayoutStyle {
            width: px(2.),
            height: px(16.),
            ..fixed()
        },
        "workbench-indicator",
    ))
    .child(label(state.project.name(), TypeRole::TitleSm, INK));
    let queue = actions.clone();
    let new_window = panel(
        LayoutStyle {
            height: px(28.),
            padding: padding(8., 0.),
            ..row(0.)
        },
        "workbench-quiet",
    )
    .focusable(FocusPolicy::Tab)
    .semantics(NodeSemantics::new(
        SemanticRole::Button,
        Action::NewWindow.label(),
    ))
    .on_action(
        UiAction::new(NEW_WINDOW, Action::NewWindow.label()),
        move |_, _, _| queue.borrow_mut().push_back(Action::NewWindow),
    )
    .activate_with(NEW_WINDOW)
    .child(label("+ New Window", TypeRole::LabelLg, SECONDARY));
    group(column(0., 2., fixed()))
        .child(heading)
        .child(active)
        .child(new_window)
}

fn setting(actions: &Actions, action: Action, name: &str, value: &Slot) -> View {
    let queue = actions.clone();
    Button::default()
        .view(name, typeface(TypeRole::LabelSm), move || {
            queue.borrow_mut().push_back(action);
        })
        .style_patch(StylePatch {
            layout: LayoutPatch {
                height: Some(px(28.)),
                justify_content: Some(ContentAlignment::SpaceBetween),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(value.mount(label("", TypeRole::CodeSm, SECONDARY)))
}
