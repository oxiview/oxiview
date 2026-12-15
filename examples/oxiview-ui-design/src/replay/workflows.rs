//! Window-free interaction checks for spinner motion, full-code copy, dialogs, forms and collections.
use super::{Replay, STEP};
use crate::{
    Result,
    catalog::{Kind, Page},
    snippets,
};
use oxiview::desktop::{
    ClipboardRequest, ClipboardResponse, EditAction, KeyCode, KeyModifiers, PlatformCommand,
    WindowEvent,
};
use oxiview::window::Application;
use std::time::Duration;

pub(super) fn exercise(r: &mut Replay) -> Result<()> {
    r.key(
        KeyCode::KeyK,
        KeyModifiers {
            control: cfg!(target_os = "macos"),
            meta: !cfg!(target_os = "macos"),
            ..Default::default()
        },
    )?;
    if !r.window.host().studio.palette.get()? {
        return Err("Alternate Quick Jump chord failed".into());
    }
    r.input("Switch to Dark")?;
    r.key(KeyCode::Enter, KeyModifiers::default())?;
    if r.window.tree().appearance_mode() != oxiview::style::AppearanceMode::Dark {
        return Err("Appearance command failed".into());
    }
    motion_scope_resets_across_pages(r)?;
    clipboard_and_spinner(r)?;
    editors(r)?;
    form(r)?;
    archive(r)?;
    collection(r)?;
    extensions(r)?;
    super::compositing::exercise()?;
    super::devtools::exercise()
}

fn motion_scope_resets_across_pages(r: &mut Replay) -> Result<()> {
    r.scene(Page::Design(2), 0)?;
    r.click("Always reduce")?;
    if !r.window.tree().reduced_motion() {
        return Err("Always reduce did not activate on Design Principles".into());
    }
    // Navigating away from Design Principles must automatically restore system motion.
    r.scene(Page::Detail(Kind::Button), 0)?;
    if r.window.tree().reduced_motion() {
        return Err("Leaving Design Principles left reduced motion stuck on globally".into());
    }
    Ok(())
}

fn clipboard_and_spinner(r: &mut Replay) -> Result<()> {
    r.scene(Page::Detail(Kind::Button), 0)?;
    r.click("Publish revision")?;
    if r.nodes(|s| s == "Revision published")?.is_empty() {
        return Err("Publish did not enqueue a notification".into());
    }
    r.click("Loading")?;
    let target = r.nodes(|s| s == "Publish revision")?[0];
    if !r.window.tree().semantics(target)?.is_some_and(|s| s.busy) {
        return Err("Loading did not set the button busy".into());
    }
    // Verify the loading spinner actively demands frames and rotates across consecutive ticks.
    if !r.window.tree().frame_demand().style_animation {
        return Err("Loading spinner did not publish style_animation demand".into());
    }
    let frame_a = r.paint()?;
    r.time += Duration::from_millis(180);
    let frame_b = r.paint()?;
    if frame_a.scene == frame_b.scene {
        return Err("Loading spinner scene did not advance after 180ms".into());
    }

    expect_copied_snippet(r, Kind::Button.entry().code, "Copied Rust example")?;
    copy_selection(r)?;

    // Check Full example toggle for both Rust and .oxi snippets.
    r.click("Full example")?;
    expect_copied_snippet(r, snippets::full_rust(Kind::Button), "Copied Rust example")?;
    r.click(".oxi")?;
    expect_copied_snippet(r, snippets::full_oxi(Kind::Button), "Copied .oxi example")?;
    r.click("Full example")?;
    expect_copied_snippet(r, Kind::Button.entry().oxi_code, "Copied .oxi example")?;
    r.click("Rust")
}

fn expect_copied_snippet(r: &mut Replay, expected: &str, expected_toast: &str) -> Result<()> {
    r.click("Copy Code")?;
    let mut commands = vec![];
    r.window.flush_platform(&mut commands)?;
    let receipt = commands
        .into_iter()
        .find_map(|c| match c {
            PlatformCommand::Clipboard(ClipboardRequest::Write { id, text })
                if text == expected =>
            {
                Some(id)
            }
            _ => None,
        })
        .ok_or("Copy Code did not send the displayed snippet to the platform")?;
    r.send(WindowEvent::Clipboard {
        id: receipt,
        result: Ok(ClipboardResponse::Written),
    })?;
    r.frame()?;
    if r.nodes(|s| s == expected_toast)?.is_empty() {
        return Err(format!("Clipboard acknowledgement did not produce {expected_toast:?}").into());
    }
    Ok(())
}

fn copy_selection(r: &mut Replay) -> Result<()> {
    use oxiview::desktop::PointerButton;
    let id = r
        .nodes(|s| s == "Rust example")?
        .into_iter()
        .next()
        .ok_or("Missing code paragraph")?;
    let [left, top, _, _] = r.window.tree().bounds(id)?.edges();
    let start = oxiview::Point::new(left + 15., top + 20.);
    let end = oxiview::Point::new(left + 65., top + 20.);
    r.send(WindowEvent::PointerButton {
        button: PointerButton::Primary,
        position: start,
        pressed: true,
        timestamp: r.time + STEP,
    })?;
    r.send(WindowEvent::PointerMoved {
        position: end,
        timestamp: r.time + STEP,
    })?;
    r.send(WindowEvent::PointerButton {
        button: PointerButton::Primary,
        position: end,
        pressed: false,
        timestamp: r.time + STEP,
    })?;
    let selected = r
        .window
        .tree()
        .selected_text(id)?
        .ok_or("The pointer drag did not select any Rust source")?;
    r.key(
        KeyCode::KeyC,
        KeyModifiers {
            meta: cfg!(target_os = "macos"),
            control: !cfg!(target_os = "macos"),
            ..Default::default()
        },
    )?;
    let mut commands = vec![];
    r.window.flush_platform(&mut commands)?;
    if !commands.iter().any(|cmd| {
        matches!(
            cmd,
            PlatformCommand::Clipboard(ClipboardRequest::Write { text, .. }) if text == &selected
        )
    }) {
        return Err("Copy shortcut did not write the selected Rust source".into());
    }
    Ok(())
}

fn editors(r: &mut Replay) -> Result<()> {
    field_modes(r)?;
    textarea_max_chars_undo(r)
}

fn field_modes(r: &mut Replay) -> Result<()> {
    r.scene(Page::Detail(Kind::Field), 0)?;
    let token_id = text_box(r, "API token")?;
    if !r
        .window
        .tree()
        .semantics(token_id)?
        .is_some_and(|s| s.value.is_empty())
    {
        return Err("Secure API token field leaked plaintext in semantics".into());
    }
    r.click("API token")?;
    edit_action(r, EditAction::SelectAll)?;
    edit_action(r, EditAction::Copy)?;
    let mut commands = vec![];
    r.window.flush_platform(&mut commands)?;
    if commands.iter().any(|c| {
        matches!(
            c,
            PlatformCommand::Clipboard(ClipboardRequest::Write { .. })
        )
    }) {
        return Err("Secure field allowed clipboard Copy while masked".into());
    }
    r.click("Reveal")?;
    if !r
        .window
        .tree()
        .semantics(token_id)?
        .is_some_and(|s| s.value == "sk-live-8f42c9")
    {
        return Err("Reveal action did not expose committed token value".into());
    }
    r.click("Hide")?;
    if !r
        .window
        .tree()
        .semantics(token_id)?
        .is_some_and(|s| s.value.is_empty())
    {
        return Err("Hide action did not restore secure masking".into());
    }

    r.click("Read-only")?;
    let name_id = text_box(r, "Workspace name")?;
    if !r
        .window
        .tree()
        .semantics(name_id)?
        .is_some_and(|s| s.read_only)
    {
        return Err("Read-only toggle did not update TextField semantics".into());
    }
    r.click("Workspace name")?;
    edit_action(r, EditAction::SelectAll)?;
    edit_action(r, EditAction::Cut)?;
    commands.clear();
    r.window.flush_platform(&mut commands)?;
    let write_id = commands
        .into_iter()
        .find_map(|c| match c {
            PlatformCommand::Clipboard(ClipboardRequest::Write { id, text })
                if text == "linear-studio" =>
            {
                Some(id)
            }
            _ => None,
        })
        .ok_or("Read-only Cut did not degrade to clipboard Copy")?;
    if !r
        .window
        .tree()
        .semantics(name_id)?
        .is_some_and(|s| s.value == "linear-studio")
    {
        return Err("Read-only Cut mutated the TextField value".into());
    }
    r.send(WindowEvent::Clipboard {
        id: write_id,
        result: Ok(ClipboardResponse::Written),
    })?;
    r.frame()
}

fn textarea_max_chars_undo(r: &mut Replay) -> Result<()> {
    r.scene(Page::Detail(Kind::TextArea), 0)?;
    let notes_id = text_box(r, "Release notes")?;
    r.click("Release notes")?;
    edit_action(r, EditAction::SelectAll)?;
    edit_action(r, EditAction::Paste)?;
    let mut commands = vec![];
    r.window.flush_platform(&mut commands)?;
    let read_id = commands
        .into_iter()
        .find_map(|c| match c {
            PlatformCommand::Clipboard(ClipboardRequest::Read { id }) => Some(id),
            _ => None,
        })
        .ok_or("TextArea Paste did not request clipboard text")?;
    r.send(WindowEvent::Clipboard {
        id: read_id,
        result: Ok(ClipboardResponse::Read(Some("x".repeat(160)))),
    })?;
    r.frame()?;
    require_text(r, "120 / 120")?;
    edit_action(r, EditAction::Undo)?;
    if !r
        .window
        .tree()
        .semantics(notes_id)?
        .is_some_and(|s| s.value.starts_with("Built-in Cmd/Ctrl+C/X/V"))
    {
        return Err(
            "Single Undo after truncated max_chars paste did not restore original note".into(),
        );
    }
    Ok(())
}

fn edit_action(r: &mut Replay, action: EditAction) -> Result<()> {
    r.send(WindowEvent::EditAction {
        action,
        timestamp: r.time + STEP,
    })?;
    r.frame()
}

fn text_box(r: &Replay, label: &str) -> Result<oxiview::NodeId> {
    r.nodes(|s| s == label)?
        .into_iter()
        .find(|id| {
            r.window
                .tree()
                .semantics(*id)
                .ok()
                .flatten()
                .is_some_and(|s| s.role == oxiview::input::SemanticRole::TextBox)
        })
        .ok_or_else(|| format!("Missing TextBox named {label:?}").into())
}

fn form(r: &mut Replay) -> Result<()> {
    r.scene(Page::Pattern(0), 0)?;
    let id = r.nodes(|s| s == "Create workspace")?[0];
    if !r.window.tree().interaction_state(id)?.disabled {
        return Err("Invalid workspace could be submitted".into());
    }
    r.click("Workspace slug")?;
    r.input("review-lab")?;
    let endpoint_id = text_box(r, "Endpoint URL")?;
    if !r
        .window
        .tree()
        .semantics(endpoint_id)?
        .is_some_and(|s| s.read_only && s.value == "https://eu.oxiview.app/review-lab")
    {
        return Err("Form slug edit did not update the read-only Endpoint URL field".into());
    }
    r.click("Create workspace")?;
    if !r.window.tree().semantics(id)?.is_some_and(|s| s.busy) {
        return Err("Valid submission did not enter the busy state".into());
    }
    r.time += Duration::from_secs(1);
    r.frame()?;
    if r.nodes(|s| s.starts_with("Created workspace review-lab in Europe"))?
        .is_empty()
    {
        return Err("Workspace completion did not produce a settings receipt".into());
    }
    Ok(())
}

fn archive(r: &mut Replay) -> Result<()> {
    r.scene(Page::Pattern(2), 0)?;
    r.click("Actions")?;
    r.click("Archive revision")?;
    r.click("Archive revision")?;
    if r.window.host().studio.active_revision.get()? {
        return Err("Confirmed revision was not archived".into());
    }
    r.time += Duration::from_millis(350);
    r.frame()?;
    r.click("Undo")?;
    if !r.window.host().studio.active_revision.get()? {
        return Err("Undo did not restore the archived revision".into());
    }
    Ok(())
}

fn collection(r: &mut Replay) -> Result<()> {
    r.scene(Page::Detail(Kind::Virtual), 0)?;
    for (mode, name) in [("List", "5,000 records"), ("Table", "Asset table")] {
        r.click(mode)?;
        let id = r
            .nodes(|s| s == name)?
            .into_iter()
            .find(|id| {
                r.window
                    .tree()
                    .semantics(*id)
                    .ok()
                    .flatten()
                    .is_some_and(|s| s.role == oxiview::input::SemanticRole::ScrollArea)
            })
            .ok_or("Missing virtual record viewport")?;
        let viewport = r.window.tree().children(id)?[0];
        let [l, t, rr, b] = r.window.tree().bounds(viewport)?.edges();
        r.send(WindowEvent::Wheel {
            position: oxiview::Point::new((l + rr) / 2., (t + b) / 2.),
            delta_x: 0.,
            delta_y: 160_000.,
            timestamp: r.time + STEP,
        })?;
        r.frame()?;
        let state = r.window.tree().scroll_state(viewport)?;
        if state.content.height() < 150_000. || state.offset.y() < 149_000. {
            return Err(format!("{mode} did not reach its last record: {state:?}").into());
        }
    }
    Ok(())
}

fn extensions(r: &mut Replay) -> Result<()> {
    r.click("2D Lab")?;
    r.require_page(Page::Extension(0))?;
    let open = |r: &mut Replay, index| -> Result<()> {
        let route = Page::Extension(index);
        r.click(route.name())?;
        r.require_page(route)
    };
    open(r, 2)?;
    r.click("100,000 pts (LTTB)")?;
    require_text(r, "100000 samples")?;
    r.click("Append Burst")?;
    require_text(r, "100120 samples")?;
    open(r, 4)?;
    for _ in 0..12 {
        r.click("+")?;
    }
    let zoomed = r.paint()?;
    if zoomed.scene.encode(zoomed.root)?.nodes.iter().any(|n| {
        matches!(
            n,
            oxiview::window::EncodedNode::Draw {
                primitive: oxiview::window::Primitive::Image(..),
                transform,
                ..
            } if transform.coefficients()[0].abs() > 4.0
        )
    }) {
        return Err("Zoomed DAG emitted upscaled bitmap glyph images".into());
    }
    r.click("Fit")?;
    r.click("Top to bottom")?;
    r.click("Simulate Failure")?;
    require_text(r, "ERR")?;
    open(r, 5)?;
    for (action, readout) in [
        ("Disconnect last wire", "5 nodes   3 wires"),
        ("Undo", "5 nodes   4 wires"),
        ("Redo", "5 nodes   3 wires"),
    ] {
        r.click(action)?;
        require_text(r, readout)?;
    }
    open(r, 6)?;
    r.click("Split")?;
    r.click("Next Hunk")?;
    require_text(r, "2 / 2")?;
    r.click("Unified")?;
    open(r, 7)?;
    r.click("Search spans")?;
    r.input("render")?;
    require_text(r, "Matched 4.64 ms (57.1%)")
}

pub(super) fn require_text(r: &Replay, expected: &str) -> Result<()> {
    let tree = r.window.tree();
    let mut nodes = vec![tree.root()];
    while let Some(id) = nodes.pop() {
        if tree.text_source(id).is_ok_and(|s| s == expected) {
            return Ok(());
        }
        nodes.extend(tree.children(id)?);
    }
    Err(format!("Expected readout {expected:?}").into())
}
