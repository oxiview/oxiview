//! Open each transient surface in its own window so modal focus and clipping are genuine.
use super::canvas::{Canvas, Result, different_pixels};
use oxiview::{
    Button, CommandItem, CommandPalette, ContextMenu, Dialog, DropdownMenu, IconName, MenuEntry,
    NodeId, Point, Select, SelectOption, Signal, ToastHost, ToastQueue, ToastSpec, ToastTone,
    Tooltip, View,
    desktop::{KeyCode, PointerButton},
    image, node, signal,
};
use oxiview_testing::assert_region_min_contrast;

#[derive(Clone, Copy, Debug)]
enum Surface {
    Select,
    DropdownMenu,
    ContextMenu,
    Tooltip,
    Dialog,
    CommandPalette,
    ToastHost,
    Alert,
}

const WIDTH: u32 = 290;
const HEIGHT: u32 = 184;

pub(super) fn mount(sheet: &mut Canvas) -> Result {
    let surfaces = [
        Surface::Select,
        Surface::DropdownMenu,
        Surface::ContextMenu,
        Surface::Tooltip,
        Surface::Dialog,
        Surface::CommandPalette,
        Surface::ToastHost,
        Surface::Alert,
    ];
    for (i, surface) in surfaces.into_iter().enumerate() {
        let mut c = Canvas::new(sheet.mode, WIDTH, HEIGHT)?;
        let open = signal(false)?;
        let queue = ToastQueue::new()?;
        let (view, expected) = build(surface, open, queue)?;
        let id = c.place(16, 24, 154, 36, view)?;
        let closed = c.render()?;
        assert!(c.tree.active_overlays().is_empty());
        match surface {
            Surface::Select | Surface::DropdownMenu => {
                c.tree.focus(id)?;
                c.key(KeyCode::Enter)?;
            }
            Surface::ContextMenu => c.press(Point::new(44., 40.), PointerButton::Secondary)?,
            Surface::Tooltip => c.hover(Point::new(44., 40.))?,
            Surface::Dialog | Surface::CommandPalette => open.set(true)?,
            Surface::ToastHost => {
                queue.push(
                    ToastSpec::new(expected)
                        .tone(ToastTone::Success)
                        .action("Undo", || {}),
                )?;
            }
            Surface::Alert => {
                queue.push(
                    ToastSpec::new(expected)
                        .tone(ToastTone::Error)
                        .action("Retry", || {}),
                )?;
            }
        }
        let opened = c.render()?;
        let overlays = c.tree.active_overlays();
        let [panel] = overlays.as_slice() else {
            return Err(format!("{surface:?}: expected an open overlay, got {overlays:?}").into());
        };
        let row = labeled(&c, *panel, expected)?;
        let rect = c.tree.bounds(row)?;
        let [x, y, r, b] = rect.edges();
        assert!(
            x >= 0. && y >= 0. && r <= WIDTH.into() && b <= HEIGHT.into(),
            "{surface:?} clipped {rect:?}"
        );
        assert_region_min_contrast(&opened, rect, 3.)?;
        assert!(
            different_pixels(
                &closed,
                &opened,
                x.ceil() as u32..r.floor() as u32,
                y.ceil() as u32..b.floor() as u32
            ) >= 20,
            "{surface:?} did not paint its open content"
        );
        let i = u32::try_from(i)?;
        let x = 28 + (i % 4) * 310;
        let y = 612 + (i / 4) * 224;
        sheet.caption(x, y, WIDTH, &format!("{surface:?}"))?;
        sheet.place(x, y + 26, WIDTH, HEIGHT, image(opened).build())?;
    }
    Ok(())
}

fn build(surface: Surface, open: Signal<bool>, queue: ToastQueue) -> Result<(View, &'static str)> {
    Ok(match surface {
        Surface::Select => (
            Select::new(
                signal(0)?,
                vec![
                    SelectOption::new(0, "All files"),
                    SelectOption::new(1, "Favorites").icon(IconName::Folder),
                ],
            )
            .view(),
            "Favorites",
        ),
        Surface::DropdownMenu => (
            DropdownMenu::new(trigger("Actions"), entries()).view(),
            "Duplicate",
        ),
        Surface::ContextMenu => (
            ContextMenu::new(trigger("Document"), entries()).view(),
            "Duplicate",
        ),
        Surface::Tooltip => (
            Tooltip::new(trigger("Search"), "Find files")
                .shortcut("⌘K")
                .view(),
            "Find files",
        ),
        Surface::Dialog => (
            Dialog::new(open, "Archive project?", node())
                .description("Files will move to the archive.")
                .footer(trigger("Archive"))
                .view(),
            "Archive",
        ),
        Surface::CommandPalette => (
            CommandPalette::new(
                open,
                vec![
                    CommandItem::new("open", "Open folder", || {}).icon(IconName::Folder),
                    CommandItem::new("copy", "Copy path", || {}).icon(IconName::Copy),
                ],
            )
            .view(),
            "Open folder",
        ),
        Surface::ToastHost => (ToastHost::new(queue).view(), "Changes saved"),
        Surface::Alert => (ToastHost::new(queue).view(), "Sync failed"),
    })
}

fn trigger(label: &str) -> View {
    Button::default().view(label, Default::default(), || {})
}

fn entries() -> Vec<MenuEntry> {
    vec![
        MenuEntry::item("Duplicate", || {}).icon(IconName::Copy),
        MenuEntry::separator(),
        MenuEntry::item("Archive", || {}),
    ]
}

fn labeled(c: &Canvas, root: NodeId, label: &str) -> Result<NodeId> {
    let mut pending = vec![root];
    while let Some(id) = pending.pop() {
        if c.tree.semantics(id)?.is_some_and(|s| s.label == label) {
            return Ok(id);
        }
        pending.extend(c.tree.children(id)?);
    }
    Err(format!("open panel is missing {label:?}").into())
}
