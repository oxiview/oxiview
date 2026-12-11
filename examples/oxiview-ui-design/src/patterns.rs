//! Desktop workflows combining validation, filtered inspection and reversible commands.
mod explorer;
use crate::{app::Studio, i18n::Locale, ui::*};
use oxiview::{
    Button, ContextMenu, Dialog, DropdownMenu, Icon, IconName, IconTone, MenuEntry, Select,
    SelectOption, Signal, Slider, TextField, ToastSpec, Toggle, ToggleKind, View, effect,
};

pub(crate) const REGIONS: [&str; 3] = ["Europe", "Americas", "Asia Pacific"];
const REGION_CODES: [&str; 3] = ["eu", "us", "ap"];

pub(crate) const fn region_names(l: Locale) -> [&'static str; 3] {
    match l {
        Locale::En => REGIONS,
        Locale::Zh => [
            "欧洲区 (Europe)",
            "美洲区 (Americas)",
            "亚太区 (Asia Pacific)",
        ],
    }
}

pub(crate) fn region(value: Signal<usize>, l: Locale) -> View {
    let names = region_names(l);
    Select::new(
        value,
        names
            .iter()
            .enumerate()
            .map(|(i, &s)| SelectOption::new(i, s))
            .collect(),
    )
    .label(l.tr("Region", "部署区域"))
    .view()
}

pub(crate) fn page(s: &Studio, i: usize, l: Locale) -> Ui {
    match i {
        0 => form(s, l),
        1 => explorer::page(s, l),
        _ => {
            let intro = title(
                l.tr("Modal & Context Workflows", "模态确认与上下文菜单"),
                l.tr(
                    "Archive a working copy from its toolbar or context menu, then restore it with Undo.",
                    "从工具栏下拉菜单或画布右键菜单发起归档确认，随后在右下角通知栏一键撤销恢复。",
                ),
            );
            Ok(col(18.).child(intro).child(
                panel()
                    .child(heading(l.tr("Revision actions", "修订版本操作台")))
                    .child(menus(s, true, l)?),
            ))
        }
    }
}

fn validate(name: &str, l: Locale) -> Option<String> {
    let name = name.trim();
    if !(3..=32).contains(&name.len())
        || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
    {
        Some(
            l.tr(
                "Use 3 to 32 letters, numbers or hyphens.",
                "请输入 3–32 位字母、数字或连字符（-）。",
            )
            .into(),
        )
    } else {
        None
    }
}

fn form_switches(share: Signal<bool>, alerts: Signal<bool>, l: Locale) -> View {
    row(20.).children(
        [
            (l.tr("Team access", "团队协作访问"), share),
            (l.tr("Usage alerts", "配额告警通知"), alerts),
        ]
        .map(|(label_text, checked)| {
            Toggle::default().bound_view(
                label_text,
                font(TypeRole::LabelLg),
                ToggleKind::Switch,
                checked,
            )
        }),
    )
}

fn form_credentials(
    endpoint: Signal<String>,
    secret: Signal<String>,
    l: Locale,
) -> Ui<(View, View)> {
    let revealed = state(false)?;
    let endpoint_view = TextField::default()
        .read_only(true)
        .with_leading(|| {
            Icon::new(IconName::ExternalLink)
                .size(15.)
                .tone(IconTone::Muted)
                .view()
        })
        .bound_view("Endpoint URL", font(TypeRole::BodyMd), endpoint);
    let secret_field = TextField::new("whsec-linear-2026")
        .secure(true)
        .with_placeholder(l.tr("At least 8 characters...", "至少 8 位签名密钥..."));
    let secret_view = secret_field.bound_view("Webhook secret", font(TypeRole::BodyMd), secret);
    let secret_row = row(8.)
        .child(secret_view)
        .child(crate::components::reveal_toggle_button(revealed, l))
        .on_binding(move |id, sender| {
            let sec_handle = secret_field;
            effect(move || {
                let show_plain = revealed.get()?;
                let sec = sec_handle.clone();
                sender
                    .update(id, move |tree| {
                        if let Some(editor) = sec.node()
                            && sec.is_secure() == show_plain
                        {
                            tree.invoke_action(editor, TextField::TOGGLE_REVEAL_ACTION)?;
                        }
                        Ok(())
                    })
                    .map_err(|e| oxiview::ReactiveError::User(e.to_string()))
            })
            .map(|_| ())
            .map_err(err)
        });
    Ok((endpoint_view, secret_row))
}

fn form_field(title_text: &str, control: View) -> View {
    col(6.)
        .child(label(title_text, TypeRole::LabelSm))
        .child(control)
}

#[derive(Clone, Copy)]
struct WorkspaceDraft {
    name: Signal<String>,
    area: Signal<usize>,
    quota: Signal<f64>,
    share: Signal<bool>,
    alerts: Signal<bool>,
}

fn create_workspace_button(
    draft: WorkspaceDraft,
    pending: Signal<Option<String>>,
    busy: Signal<bool>,
    enabled: Signal<bool>,
    l: Locale,
) -> View {
    let button = Button::default();
    let submit = button.primary_view(
        l.tr("Create workspace", "创建工作区"),
        font(TypeRole::LabelLg),
        move || {
            if let Ok(value) = draft.name.get()
                && validate(&value, l).is_none()
                && let (Ok(region_idx), Ok(storage), Ok(team), Ok(alerts_on)) = (
                    draft.area.get(),
                    draft.quota.get(),
                    draft.share.get(),
                    draft.alerts.get(),
                )
            {
                let access = if team { "team" } else { "private" };
                let notices = if alerts_on { "alerts on" } else { "alerts off" };
                let summary = format!(
                    "{} in {} ({storage:.0} GB, {access}, {notices})",
                    value.trim(),
                    REGIONS[region_idx]
                );
                let _ = pending.set(Some(summary));
            }
        },
    );
    button.bind_enabled(button.bind_loading(submit, busy), enabled)
}

fn form(s: &Studio, l: Locale) -> Ui {
    let initial = "studio!";
    let name = state(initial.to_owned())?;
    let error = state(validate(initial, l))?;
    let area = state(0usize)?;
    let endpoint = state("https://eu.oxiview.app/studio!".to_owned())?;
    let secret = state("whsec-linear-2026".to_owned())?;
    let share = state(false)?;
    let alerts = state(true)?;
    let quota = state(40.)?;
    let pending = s.submitting;
    let enabled = state(false)?;
    let busy = state(false)?;
    effect(move || {
        let raw = name.get()?;
        let issue = validate(&raw, l);
        let slug = raw.trim();
        let slug = if slug.is_empty() { "workspace" } else { slug };
        let host_code = REGION_CODES[area.get()?.min(2)];
        endpoint.set_if_changed(format!("https://{host_code}.oxiview.app/{slug}"))?;
        let has_secret = secret.get()?.trim().len() >= 8;
        let loading = pending.get()?.is_some();
        enabled.set_if_changed(issue.is_none() && has_secret && !loading)?;
        error.set_if_changed(issue)?;
        busy.set_if_changed(loading)?;
        Ok(())
    })
    .map_err(err)?;
    let field = TextField::new(initial).bound_view_with_validation(
        "Workspace slug",
        font(TypeRole::BodyMd),
        name,
        error,
    );
    let (endpoint_view, secret_row) = form_credentials(endpoint, secret, l)?;
    let draft = WorkspaceDraft {
        name,
        area,
        quota,
        share,
        alerts,
    };
    let submit = create_workspace_button(draft, pending, busy, enabled, l);
    let intro = title(
        l.tr("Form Validation & Recovery", "表单校验与恢复"),
        l.tr(
            "Validate slugs, copy read-only endpoints, and guard masked secrets before creation.",
            "实时校验工作区标识符、复制只读分配端点、保护遮罩签名密钥并演示异步提交流程。",
        ),
    );
    let status = live(move || {
        Ok(if busy.get()? {
            l.tr("Creating workspace...", "正在创建工作区...")
        } else if enabled.get()? {
            l.tr("Ready to create", "校验通过，可提交创建")
        } else {
            l.tr(
                "Check workspace slug and secret",
                "请先修正标识符并填写至少 8 位密钥",
            )
        }
        .into())
    });
    let settings = panel()
        .child(heading(l.tr("Workspace settings", "工作区参数配置")))
        .child(form_field(l.tr("Workspace slug", "工作区标识符"), field))
        .child(form_field(
            l.tr("Hosting region", "托管区域"),
            region(area, l),
        ))
        .child(form_field(
            l.tr("Provisioned endpoint (read-only)", "分配端点（只读可复制）"),
            endpoint_view,
        ))
        .child(form_field(
            l.tr(
                "Webhook signing secret (secure)",
                "Webhook 签名密钥（安全遮罩）",
            ),
            secret_row,
        ))
        .child(form_switches(share, alerts, l))
        .child(live(move || {
            Ok(match l {
                Locale::En => format!("Storage quota   {:.0} GB", quota.get()?),
                Locale::Zh => format!("存储配额上限   {:.0} GB", quota.get()?),
            })
        }))
        .child(
            Slider::new(quota, 10.0..=100.)
                .step(5.)
                .label("Storage quota")
                .view(),
        )
        .child(row(12.).child(submit).child(status));
    Ok(col(18.).child(intro).child(settings))
}

fn entries(open: Signal<bool>, status: Signal<String>, exists: bool, l: Locale) -> Vec<MenuEntry> {
    let inspected_msg = l.tr("Revision inspected", "已检视当前修订").to_owned();
    vec![
        MenuEntry::item(l.tr("Inspect revision", "检视修订详情"), move || {
            let _ = status.set(inspected_msg.clone());
        })
        .icon(IconName::Eye),
        MenuEntry::separator(),
        MenuEntry::item(
            l.tr("Archive revision", "归档此修订版本"),
            move || {
                let _ = open.set(true);
            },
        )
        .icon(IconName::Folder)
        .destructive(true)
        .disabled(!exists),
    ]
}

pub(crate) fn menus(s: &Studio, workflow: bool, l: Locale) -> Ui {
    let open = state(false)?;
    let exists = s.active_revision;
    let status = s.revision_status;
    let actions_label = l.tr("Actions", "更多操作");
    let controls = changing(
        move || exists.get(),
        move |exists| {
            let trigger = row(8.)
                .h(32.)
                .pad(0., 12.)
                .theme_type("card")
                .semantics(oxiview::input::NodeSemantics::new(
                    oxiview::input::SemanticRole::Button,
                    "Actions",
                ))
                .border()
                .child(Icon::new(IconName::MoreHorizontal).view())
                .child(centered_label(actions_label, TypeRole::LabelLg));
            let menu = DropdownMenu::new(trigger, entries(open, status, exists, l)).view();
            let target = col(8.)
                .pad(16., 18.)
                .theme_type("sample")
                .child(
                    row(9.)
                        .child(Icon::new(IconName::File).view())
                        .child(heading(if exists {
                            l.tr("Desktop revision", "活跃桌面修订本")
                        } else {
                            l.tr("Archived revision", "已归档修订本")
                        })),
                )
                .child(note(l.tr(
                    "Right-click this surface for revision commands.",
                    "在此面板任意位置点击鼠标右键也可唤起相同上下文菜单。",
                )));
            Ok(col(12.)
                .child(row(10.).child(menu))
                .child(ContextMenu::new(target, entries(open, status, exists, l)).view()))
        },
    );
    let dialog = confirmation(s, open, exists, status, l);
    Ok(col(12.).child(controls).child(dialog).child(live(move || {
        let prefix = if workflow {
            l.tr("Workflow", "工作流状态")
        } else {
            l.tr("Last action", "最近操作")
        };
        Ok(format!("{prefix}: {}", status.get()?))
    })))
}

fn confirmation(
    s: &Studio,
    open: Signal<bool>,
    exists: Signal<bool>,
    status: Signal<String>,
    l: Locale,
) -> View {
    let studio = s.clone();
    let canceled = l.tr("Archive canceled", "已取消归档").to_owned();
    let archived = l.tr("Revision archived", "修订版本已归档").to_owned();
    let restored = l.tr("Revision restored", "修订版本已恢复").to_owned();
    let undo_label = l.tr("Undo", "撤销");
    let cancel = button(l.tr("Cancel", "取消"), move || {
        let _ = open.set(false);
        let _ = status.set(canceled.clone());
    });
    let confirm = primary(l.tr("Archive revision", "确认归档"), move || {
        let _ = open.set(false);
        let _ = exists.set(false);
        let _ = status.set(archived.clone());
        let restored_msg = restored.clone();
        let _ = studio.show_toast(
            ToastSpec::new(archived.clone()).action(undo_label, move || {
                let _ = exists.set(true);
                let _ = status.set(restored_msg.clone());
            }),
        );
    });
    let explanation = note(l.tr(
        "The revision will leave the active workspace. Choose Undo in the notification to restore it.",
        "确认后该修订版本将移出活跃工作区；你可在右下角弹出的通知卡片中点击撤销立即恢复。",
    ));
    Dialog::new(
        open,
        l.tr("Archive revision?", "确认归档该修订版本？"),
        explanation,
    )
    .footer(row(8.).child(cancel).child(confirm))
    .view()
}

pub(crate) fn confirm_demo(s: &Studio, l: Locale) -> Ui {
    let open = state(false)?;
    let exists = s.active_revision;
    let status = s.revision_status;
    let request = Button::default();
    let face = request.primary_view(
        l.tr("Review archive request", "发起归档确认对话框"),
        font(TypeRole::LabelLg),
        move || {
            let _ = open.set(true);
        },
    );
    Ok(col(12.)
        .child(row(0.).child(request.bind_enabled(face, exists)))
        .child(confirmation(s, open, exists, status, l))
        .child(live(move || {
            Ok(format!(
                "{}: {}",
                l.tr("Last action", "最近操作"),
                status.get()?
            ))
        })))
}
