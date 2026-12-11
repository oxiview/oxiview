//! Standard input and workspace outline playgrounds.
use crate::{app::Studio, i18n::Locale, ui::*};
use oxiview::{
    Icon, IconName, IconTone, NumberInput, RadioGroup, RadioOption, RadioOrientation, TextArea,
    TextField, Toggle, ToggleKind, TreeNode, TreeView, View, effect, input::CheckedState,
};
pub(super) fn radio(l: Locale) -> Ui {
    let selected = state(0)?;
    let style = font(TypeRole::LabelSm);
    let group = |orientation, name| {
        RadioGroup::new(
            selected,
            vec![
                RadioOption::new(0, l.tr("Local", "本地")),
                RadioOption::new(1, l.tr("Shared", "共享")),
            ],
        )
        .orientation(orientation)
        .label(name)
        .view(style.clone())
    };
    let a = state(true)?;
    let b = state(false)?;
    let aggregate = state(CheckedState::Mixed)?;
    let mut previous = CheckedState::Mixed;
    effect(move || {
        let current = aggregate.get()?;
        let children = (a.get()?, b.get()?);
        if current != previous {
            a.set_if_changed(current.is_checked())?;
            b.set_if_changed(current.is_checked())?;
            previous = current;
        } else {
            previous = if children.0 == children.1 {
                children.0.into()
            } else {
                CheckedState::Mixed
            };
            aggregate.set_if_changed(previous)?;
        }
        Ok(())
    })
    .map_err(err)?;
    let parent = Toggle::default().bound_mixed_view(
        l.tr("All layers", "全部图层"),
        style.clone(),
        aggregate,
    );
    Ok(col(10.)
        .child(
            wall(24.)
                .child(group(RadioOrientation::Vertical, l.tr("Vertical", "纵向"))?)
                .child(group(
                    RadioOrientation::Horizontal,
                    l.tr("Horizontal", "横向"),
                )?),
        )
        .child(parent)
        .child(
            wall(12.)
                .child(Toggle::default().bound_view(
                    l.tr("Geometry", "几何"),
                    style.clone(),
                    ToggleKind::Checkbox,
                    a,
                ))
                .child(Toggle::default().bound_view(
                    l.tr("Labels", "标签"),
                    style,
                    ToggleKind::Checkbox,
                    b,
                )),
        ))
}
pub(super) fn field(l: Locale) -> Ui {
    let value = state("linear-studio".to_owned())?;
    let read_only = state(false)?;
    let token = state("sk-live-8f42c9".to_owned())?;
    let revealed = state(false)?;

    let name_field = TextField::new("linear-studio")
        .with_leading(|| {
            Icon::new(IconName::File)
                .size(15.)
                .tone(IconTone::Muted)
                .view()
        })
        .with_placeholder(l.tr("Name this workspace", "输入工作区名称..."));
    let name_input = name_field.bound_view("Workspace name", font(TypeRole::BodyMd), value);

    let secret_field = TextField::new("sk-live-8f42c9")
        .secure(true)
        .with_placeholder(l.tr("Enter API token...", "输入访问密钥..."));
    let secret_input = secret_field.bound_view("API token", font(TypeRole::BodyMd), token);
    let reveal_btn = reveal_toggle_button(revealed, l);

    let ro_handle = name_field;
    let sec_handle = secret_field;
    Ok(col(12.)
        .child(
            col(6.)
                .child(
                    row(12.)
                        .child(
                            label(l.tr("Workspace name", "工作区名称"), TypeRole::LabelSm).grow(),
                        )
                        .child(super::playground::toggle(
                            l.tr("Read-only", "只读模式"),
                            read_only,
                        )),
                )
                .child(name_input),
        )
        .child(
            col(6.)
                .child(label(
                    l.tr("API token (secure)", "访问密钥（安全遮罩）"),
                    TypeRole::LabelSm,
                ))
                .child(row(8.).child(secret_input).child(reveal_btn)),
        )
        .child(live(move || {
            let mode = if read_only.get()? {
                l.tr("Read-only (copyable)", "只读可复制")
            } else {
                l.tr("Editable", "可编辑")
            };
            let secret_state = if revealed.get()? {
                l.tr("Revealed", "明文显示")
            } else {
                l.tr("Masked (copy blocked)", "已遮罩（禁止复制）")
            };
            Ok(match l {
                Locale::En => format!(
                    "Committed: {} ({mode})   /   Token: {secret_state}",
                    value.get()?
                ),
                Locale::Zh => {
                    format!(
                        "已提交：{}（{mode}）   /   密钥：{secret_state}",
                        value.get()?
                    )
                }
            })
        }))
        .on_binding(move |id, sender| {
            effect(move || {
                let ro = read_only.get()?;
                let show_plain = revealed.get()?;
                let ro_field = ro_handle.clone();
                let sec_field = sec_handle.clone();
                sender
                    .update(id, move |tree| {
                        ro_field.set_read_only(tree, ro)?;
                        if let Some(editor) = sec_field.node()
                            && sec_field.is_secure() == show_plain
                        {
                            tree.invoke_action(editor, TextField::TOGGLE_REVEAL_ACTION)?;
                        }
                        Ok(())
                    })
                    .map_err(|e| oxiview::ReactiveError::User(e.to_string()))
            })
            .map(|_| ())
            .map_err(err)
        }))
}

pub(crate) fn reveal_toggle_button(revealed: oxiview::Signal<bool>, l: Locale) -> View {
    changing(
        move || revealed.get(),
        move |is_open| {
            let text_label = if is_open {
                l.tr("Hide", "隐藏")
            } else {
                l.tr("Reveal", "显示")
            };
            let sem_name = if is_open { "Hide" } else { "Reveal" };
            let face = row(6.)
                .h(36.)
                .pad(0., 12.)
                .border()
                .theme_type("card")
                .child(
                    Icon::new(IconName::Eye)
                        .size(15.)
                        .tone(if is_open {
                            IconTone::Accent
                        } else {
                            IconTone::Secondary
                        })
                        .view(),
                )
                .child(centered_label(text_label, TypeRole::LabelSm));
            Ok(action(face, sem_name, move || {
                let _ = revealed.update(|v| *v = !*v);
            }))
        },
    )
}

pub(super) fn notes(l: Locale) -> Ui {
    let read_only = state(false)?;
    let invalid = state(false)?;
    let initial = l.tr(
        "Built-in Cmd/Ctrl+C/X/V & macOS Edit menu.\nOversized pastes truncate atomically at 120 chars.",
        "内置 Cmd/Ctrl+C/X/V 与 macOS 编辑菜单。\n超长粘贴按 120 字符上限原子截断并可单步撤销。",
    );
    let value = state(initial.to_owned())?;
    let area = TextArea::new(initial)
        .max_chars(Some(120))
        .min_height(96.)
        .show_character_count(true)
        .with_placeholder(l.tr("Write a release note...", "输入发布说明..."));
    let editor = area.bound_view(
        l.tr("Release notes", "发布说明"),
        font(TypeRole::BodyMd),
        value,
    );
    Ok(col(8.)
        .child(
            wall(16.)
                .child(super::playground::toggle(
                    l.tr("Read-only", "只读模式"),
                    read_only,
                ))
                .child(super::playground::toggle(
                    l.tr("Show validation error", "显示校验错误"),
                    invalid,
                )),
        )
        .child(editor)
        .on_binding(move |id, sender| {
            effect(move || {
                let ro = read_only.get()?;
                let show = invalid.get()?;
                let area = area.clone();
                sender
                    .update(id, move |tree| {
                        area.set_read_only(tree, ro)?;
                        area.set_error(
                            tree,
                            show.then_some(l.tr("Add a release summary.", "请添加发布摘要。")),
                        )
                        .map(|_| ())
                    })
                    .map_err(|e| oxiview::ReactiveError::User(e.to_string()))
            })
            .map(|_| ())
            .map_err(err)
        }))
}
pub(super) fn dimensions(l: Locale) -> Ui {
    let width = state(160.)?;
    let opacity = state(80.)?;
    let scale = state(1.0)?;
    let mut inputs = wall(10.);
    for (name, value, range, step, precision, unit) in [
        (l.tr("Width", "宽度"), width, 32.0..=240., 4., 0, "px"),
        (l.tr("Opacity", "不透明度"), opacity, 0.0..=100., 5., 0, "%"),
        (l.tr("Scale", "比例"), scale, 0.25..=1.5, 0.05, 2, "x"),
    ] {
        inputs = inputs.child(
            col(4.).w(156.).child(note(name)).child(
                NumberInput::new(value, range)
                    .step(step)
                    .precision(precision)
                    .unit(unit)
                    .label(name)
                    .view(font(TypeRole::BodySm)),
            ),
        );
    }
    Ok(col(10.).child(inputs).child(changing(
        move || Ok((width.get()?, opacity.get()?, scale.get()?)),
        move |(w, a, z)| {
            Ok(col(4.)
                .child(
                    oxiview::node()
                        .theme_type("mark")
                        .w(w * z)
                        .h(16.)
                        .style_patch(oxiview::style::StylePatch {
                            opacity: Some(a / 100.),
                            ..Default::default()
                        }),
                )
                .child(note(&format!("{w:.0} px   {a:.0}%   {z:.2}x"))))
        },
    )))
}
pub(super) fn tree(s: &Studio, l: Locale) -> Ui {
    let selected = state(None::<&str>)?;
    let focused = s.focused_row;
    let module = |n| TreeNode::new(n, n).icon(IconName::File);
    let roots = vec![
        TreeNode::new("crates", "crates")
            .icon(IconName::Folder)
            .badge("3")
            .children([
                TreeNode::new("oxiview-core", "oxiview-core")
                    .icon(IconName::Folder)
                    .badge("2")
                    .children([module("ui.rs"), module("layout.rs")]),
                TreeNode::new("oxiview-widgets", "oxiview-widgets")
                    .icon(IconName::Folder)
                    .badge("1")
                    .child(module("controls.rs")),
            ]),
    ];
    Ok(col(8.)
        .child(
            TreeView::new(roots, selected)
                .default_expanded(["crates", "oxiview-core"])
                .label(l.tr("Workspace files", "工作区文件"))
                .view(font(TypeRole::BodySm)),
        )
        .child(live(move || {
            Ok(format!(
                "{}: {}   {}: {}",
                l.tr("Focused", "焦点"),
                focused.get()?,
                l.tr("Selected", "选中"),
                selected.get()?.unwrap_or("-")
            ))
        })))
}
