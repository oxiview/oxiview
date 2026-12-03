//! Standard input and workspace outline playgrounds.
use crate::{app::Studio, i18n::Locale, ui::*};
use oxiview::{
    IconName, NumberInput, RadioGroup, RadioOption, RadioOrientation, TextArea, Toggle, ToggleKind,
    TreeNode, TreeView, effect, input::CheckedState,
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
pub(super) fn notes(l: Locale) -> Ui {
    let invalid = state(false)?;
    let area = TextArea::new("")
        .max_chars(Some(240))
        .min_height(96.)
        .show_character_count(true)
        .with_placeholder(l.tr("Write a release note...", "输入发布说明..."));
    let editor = area.view(l.tr("Release notes", "发布说明"), font(TypeRole::BodyMd));
    Ok(col(8.)
        .child(super::playground::toggle(
            l.tr("Show validation error", "显示校验错误"),
            invalid,
        ))
        .child(editor)
        .on_binding(move |id, sender| {
            effect(move || {
                let show = invalid.get()?;
                let area = area.clone();
                sender
                    .update(id, move |tree| {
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
