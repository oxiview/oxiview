//! Standard controls mounted together at their native logical sizes.
use super::{
    buttons::text_contrast,
    canvas::{Canvas, Result, pixel},
};
use oxiview::{
    Color, FilterChip, Icon, IconName, IconTone, Progress, Rect, RgbaImage, SegmentOption,
    Segmented, Slider, SplitPane, TabItem, TabStyleVariant, Tabs, TextField, Toggle, ToggleKind,
    View,
    input::CheckedState,
    keycap, node, signal,
    style::{AppearanceMode, StylePatch},
};
use oxiview_testing::{assert_region_min_contrast, wcag_contrast_ratio};

pub(super) fn toggles(c: &mut Canvas) -> Result {
    c.caption(28, 121, 600, "Switches, checkboxes and filters")?;
    use CheckedState::{Checked, Mixed, Unchecked};
    let entries = [
        ("Off", ToggleKind::Switch, Unchecked, true),
        ("On", ToggleKind::Switch, Checked, true),
        ("Unchecked", ToggleKind::Checkbox, Unchecked, true),
        ("Checked", ToggleKind::Checkbox, Checked, true),
        ("Mixed", ToggleKind::Checkbox, Mixed, true),
        ("Disabled", ToggleKind::Checkbox, Checked, false),
    ];
    for (i, (label, kind, state, enabled)) in entries.into_iter().enumerate() {
        let toggle = Toggle::default();
        let id = c.place(
            28 + 126 * u32::try_from(i)?,
            150,
            120,
            28,
            toggle.view(label, Default::default(), kind, state.is_checked(), |_| {}),
        )?;
        toggle.set_checked(&mut c.tree, kind, state)?;
        toggle.set_enabled(&mut c.tree, enabled)?;
        let semantics = c.tree.semantics(id)?.ok_or("missing toggle semantics")?;
        assert_eq!(semantics.checked, Some(state));
        assert_eq!(c.tree.interaction_state(id)?.disabled, !enabled);
    }
    for (x, active) in [(808, false), (942, true)] {
        let tone = c.tree.linear_palette().diff_add_accent;
        c.place(
            x,
            151,
            118,
            26,
            FilterChip::default().view("Added", Default::default(), Some(tone), active, |_| {}),
        )?;
    }
    c.place(1094, 154, 58, 20, keycap("⌘K"))?;
    Ok(())
}

pub(super) fn fields(c: &mut Canvas) -> Result {
    for (i, (label, value)) in [
        ("Placeholder", ""),
        ("Value", "Workspace"),
        ("Focused", "Workspace"),
        ("Invalid", "Draft"),
        ("Disabled", "Workspace"),
    ]
    .into_iter()
    .enumerate()
    {
        let x = 28 + 244 * u32::try_from(i)?;
        c.caption(x, 194, 220, label)?;
        let field = TextField::new(value).with_placeholder("Search files");
        c.place(x, 220, 222, 64, field.view("Project", Default::default()))?;
        let editor = field.node().ok_or("missing editor")?;
        match label {
            "Focused" => c.tree.focus(editor)?,
            "Invalid" => field.set_error(&mut c.tree, Some("Name already exists"))?,
            "Disabled" => field.set_enabled(&mut c.tree, false)?,
            _ => {}
        }
        c.flush()?;
        let shell = c.tree.parent(editor)?.ok_or("missing editor shell")?;
        assert_eq!(
            c.tree.bounds(shell)?,
            Rect::new(x.into(), 220., (x + 222).into(), 256.)
        );
    }
    Ok(())
}

pub(super) fn choices(c: &mut Canvas) -> Result {
    c.caption(28, 295, 520, "Segmented")?;
    let pair = Segmented::new(signal(0)?, 0, "List", 1, "Grid");
    c.place(
        28,
        323,
        220,
        32,
        pair.selection_view("Layout", Default::default())?,
    )?;
    let options = [
        ("Files", IconName::File),
        ("Folders", IconName::Folder),
        ("Recent", IconName::Eye),
        ("Search", IconName::Search),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (label, icon))| SegmentOption::new(i, label).icon(icon))
    .collect();
    c.place(
        266,
        323,
        420,
        32,
        Segmented::from_options(signal(1_usize)?, options)
            .selection_view("Browse", Default::default())?,
    )?;
    for (x, variant) in [
        (716, TabStyleVariant::Underline),
        (986, TabStyleVariant::Pill),
    ] {
        c.caption(x, 295, 230, &format!("Tabs / {variant:?}"))?;
        let tabs = Tabs::new(
            signal(0)?,
            vec![TabItem::new(0, "Overview"), TabItem::new(1, "Activity")],
        )
        .variant(variant);
        c.place(x, 323, 230, 36, tabs.view("Project", Default::default())?)?;
    }
    Ok(())
}

fn pane(color: Color) -> View {
    node().style_patch(StylePatch {
        background: Some(color),
        ..Default::default()
    })
}

pub(super) fn icons_and_panes(c: &mut Canvas) -> Result {
    c.caption(28, 385, 500, "Icons / 12, 16 and 24 pt")?;
    let icons = [
        (IconName::Search, IconTone::Primary),
        (IconName::Folder, IconTone::Secondary),
        (IconName::Eye, IconTone::Muted),
        (IconName::Command, IconTone::Accent),
        (IconName::AlertTriangle, IconTone::Warning),
        (IconName::AlertCircle, IconTone::Error),
    ];
    for (col, (name, tone)) in icons.into_iter().enumerate() {
        for (row, size) in [(0, 12), (1, 16), (2, 24)] {
            let x = 38 + 61 * u32::try_from(col)?;
            c.place(
                x,
                412 + row * 32,
                size,
                size,
                Icon::new(name).size(size.into()).tone(tone).view(),
            )?;
        }
    }
    let palette = c.tree.linear_palette();
    for (x, horizontal, title) in [
        (460, true, "Split pane / horizontal"),
        (850, false, "Split pane / vertical"),
    ] {
        c.caption(x, 385, 330, title)?;
        let first = pane(palette.elevated);
        let second = pane(palette.container);
        let ratio = signal(0.45)?;
        let split = if horizontal {
            SplitPane::horizontal(ratio, first, second)
        } else {
            SplitPane::vertical(ratio, first, second)
        };
        c.place(x, 412, 356, 90, split.view())?;
    }
    Ok(())
}

pub(super) fn meters(c: &mut Canvas) -> Result {
    for (i, (label, value, disabled)) in [
        ("Slider / 0%", 0., false),
        ("50%", 0.5, false),
        ("100%", 1., false),
        ("Disabled", 0.5, true),
    ]
    .into_iter()
    .enumerate()
    {
        let x = 28 + 202 * u32::try_from(i)?;
        c.caption(x, 530, 180, label)?;
        c.place(
            x,
            553,
            176,
            32,
            Slider::new(signal(value)?, 0.0..=1.0)
                .disabled(disabled)
                .view(),
        )?;
    }
    for (x, title, progress) in [
        (846, "Determinate", Progress::determinate(signal(0.65)?)),
        (1048, "Indeterminate", Progress::indeterminate()),
    ] {
        c.caption(x, 530, 180, title)?;
        c.place(x, 566, 174, 12, progress.view())?;
    }
    Ok(())
}

pub(super) fn audit(c: &Canvas, frame: &RgbaImage) -> Result {
    let palette = c.tree.linear_palette();
    // Three interior samples span the horizontal mixed mark, away from its border.
    for x in [568, 571, 574] {
        assert!(wcag_contrast_ratio(pixel(frame, x, 164), pixel(frame, x, 161)) >= 3.);
    }
    // Every icon cell must contribute actual ink in its allotted square.
    for col in 0..6 {
        for (row, size) in [(0, 12), (1, 16), (2, 24)] {
            let x = f64::from(38 + col * 61);
            let y = f64::from(412 + row * 32);
            assert_region_min_contrast(
                frame,
                Rect::new(x, y, x + f64::from(size), y + f64::from(size)),
                1.8,
            )?;
        }
    }
    // On a 176-point slider the 8-point thumb radius leaves 160 points of travel.
    for (x, offset) in [(28, 0), (230, 80), (432, 160)] {
        assert_eq!(
            pixel(frame, x + 8 + offset, 569),
            palette.on_accent,
            "{:?} slider thumb at offset {offset}",
            c.mode
        );
    }
    // Sample within the value editor only, excluding its border, caret and decorations.
    text_contrast(
        frame,
        Rect::new(281., 225., 392., 251.),
        12.,
        c.mode == AppearanceMode::Dark,
    )?;
    // Identical padding positions in the selected and unselected halves of the track.
    let selected = pixel(frame, 48, 339);
    let track = pixel(frame, 158, 339);
    let ratio = wcag_contrast_ratio(selected, track);
    assert!(
        ratio >= 1.10,
        "{:?} segmented thumb / track: {ratio}",
        c.mode
    );
    Ok(())
}
