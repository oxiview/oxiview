//! Retained text editing controls and their window-thread input operations.

mod clipboard;
mod input;
mod keys;
mod painting;
mod placeholder;
mod projection;
mod state;

pub(super) use clipboard::ClipboardRouter;
pub(super) use painting::EditorDraws;
pub use state::EditorWindowState;

use super::{
    FocusPolicy, NodeId, PointerEventKind, UiCommands, UiError, UiPointerEvent, UiTree, View,
    commands::Command, node,
};
use keys::EditorAction;
use oxiview_base::{Color, Point, Rect, Size};
use oxiview_layout::{AvailableSpace, Dimensions};
use oxiview_platform::PointerButton;
use oxiview_style::linear::LinearPalette;
use oxiview_text::{
    Caret, EditError, EditLayout, EditMode, Editor, MaskedText, Selection, TextShaping, TextStyle,
    TextSystem,
};
use std::{
    cell::{Cell, Ref, RefCell, RefMut},
    ops::Range,
    rc::Rc,
    sync::atomic::AtomicU64,
    time::Duration,
};

use state::EditorCommitHandler;

static NEXT_EDITOR_SESSION: AtomicU64 = AtomicU64::new(1);
const BLINK_INTERVAL: Duration = Duration::from_millis(500);

/// Cloneable window-thread control shared by application logic and one retained editor.
#[derive(Clone)]
pub struct Editable(Rc<EditableInner>);

struct EditableInner {
    model: Rc<RefCell<Editor>>,
    node: Cell<Option<NodeId>>,
    read_only: Cell<bool>,
    secure: Cell<bool>,
}

impl Editable {
    /// Creates an editable control with a new model.
    #[must_use]
    pub fn new(source: impl Into<String>, mode: EditMode) -> Self {
        Self::from_editor(Rc::new(RefCell::new(Editor::new(source, mode))))
    }

    /// Binds a control to an existing window-thread model.
    #[must_use]
    pub fn from_editor(editor: Rc<RefCell<Editor>>) -> Self {
        Self(Rc::new(EditableInner {
            model: editor,
            node: Cell::new(None),
            read_only: Cell::new(false),
            secure: Cell::new(false),
        }))
    }

    /// Configures whether the editor starts in read-only mode (focusable, selectable, copyable, non-mutating).
    #[must_use]
    pub fn read_only(self, read_only: bool) -> Self {
        self.0.read_only.set(read_only);
        self
    }

    /// Configures whether the editor masks rendered text and blocks clipboard copy/cut and plaintext leaks.
    #[must_use]
    pub fn secure(self, secure: bool) -> Self {
        self.0.secure.set(secure);
        self
    }

    /// Configures the optional Unicode scalar limit enforced before committed edits are recorded.
    #[must_use]
    pub fn max_chars(self, limit: Option<usize>) -> Self {
        if let Ok(mut model) = self.0.model.try_borrow_mut() {
            let _ = model.set_max_chars(limit);
        }
        self
    }

    /// Returns whether this editor currently rejects content mutations.
    #[must_use]
    pub fn is_read_only(&self) -> bool {
        self.0.read_only.get()
    }

    /// Returns whether this editor currently masks displayed text and blocks copy/cut.
    #[must_use]
    pub fn is_secure(&self) -> bool {
        self.0.secure.get()
    }

    /// Shares the model used by the retained view and the native input bridge.
    pub fn editor(&self) -> Rc<RefCell<Editor>> {
        self.0.model.clone()
    }

    /// Returns the mounted node's identity while it is retained.
    pub fn node(&self) -> Option<NodeId> {
        self.0.node.get()
    }

    fn model(&self) -> Result<Ref<'_, Editor>, UiError> {
        self.0.model.try_borrow().map_err(|_| UiError::HandlerBusy)
    }

    fn model_mut(&self) -> Result<RefMut<'_, Editor>, UiError> {
        self.0
            .model
            .try_borrow_mut()
            .map_err(|_| UiError::HandlerBusy)
    }
}

/// An error while applying input to the focused retained editor.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum EditorInputError {
    /// The model rejected a stale or invalid edit.
    #[error(transparent)]
    Edit(#[from] EditError),
    /// Retained UI or geometry preparation failed.
    #[error(transparent)]
    Ui(#[from] UiError),
}

struct CachedLayout {
    layout: EditLayout,
    masked: Option<MaskedText>,
    revision: u64,
    width: Option<f64>,
    secure: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct EditorDecorations {
    selection: Color,
    inactive_selection: Color,
    ime_underline: Color,
}

impl EditorDecorations {
    pub(super) fn linear(palette: LinearPalette) -> Self {
        Self {
            selection: palette.accent_container,
            inactive_selection: palette.container_high,
            ime_underline: palette.accent,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct EditorAppearance {
    pub(super) color: Color,
    weight: u16,
    decorations: Option<EditorDecorations>,
}

#[derive(Clone, Copy)]
struct Blink {
    visible: bool,
    deadline: Option<Duration>,
}

impl Default for Blink {
    fn default() -> Self {
        Self {
            visible: true,
            deadline: None,
        }
    }
}

pub(super) struct EditorNode {
    control: Editable,
    system: Rc<RefCell<TextSystem>>,
    style: TextStyle,
    base_weight: u16,
    placeholder: Option<Rc<str>>,
    appearance: EditorAppearance,
    layout: RefCell<Option<CachedLayout>>,
    scroll: Cell<Point>,
    viewport: Cell<Size>,
    reveal: Cell<bool>,
    blink: Cell<Blink>,
    last_edit: Cell<u64>,
    committed_revision: Cell<u64>,
    staged_external: RefCell<Option<String>>,
    commit_handler: Option<Rc<RefCell<Box<EditorCommitHandler>>>>,
    desired_x: Cell<Option<f64>>,
    drag_anchor: Cell<Option<Caret>>,
}

impl Drop for EditorNode {
    fn drop(&mut self) {
        self.control.0.node.set(None);
        if let Ok(mut model) = self.control.model_mut()
            && let Some(session) = model.session()
        {
            let _ = model.end_session(session);
        }
    }
}

struct PreparedGeometry {
    layout: EditLayout,
    masked: Option<MaskedText>,
    origin: Point,
    viewport: Rect,
}

impl PreparedGeometry {
    fn local(&self, point: Point) -> Point {
        relative(point, self.origin)
    }

    fn display_caret(&self, caret: Caret) -> Caret {
        display_caret(self.masked.as_ref(), caret)
    }

    fn display_range(&self, range: Range<usize>) -> Range<usize> {
        display_range(self.masked.as_ref(), range)
    }

    fn display_selection(&self, selection: Selection) -> Selection {
        display_selection(self.masked.as_ref(), selection)
    }
}

/// Builds a focusable retained editor using either line policy.
///
/// Apply an ordinary View style to size the viewport. The field participates in
/// Tab traversal, handles its default editing Keymap, and accepts platform text
/// through [UiTree::apply_text_input_event]. [View::editor_placeholder] sets
/// a single-line hint using the window's muted text color.
///
/// ```
/// use oxiview_core::{EditMode, Editable, Selection, TextStyle, UiTree, editable_text};
///
/// let editor = Editable::new("# Notes", EditMode::MultiLine);
/// editor.editor().borrow_mut().set_selection(Selection::caret(7))?;
/// let mut tree = UiTree::new()?;
/// let field = tree.mount(tree.root(), editable_text(editor, TextStyle::default()))?;
/// tree.focus(field)?;
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn editable_text(control: Editable, style: TextStyle) -> View {
    let line_height = style.font_size * style.line_height;
    let preferred_width = style.font_size * 10.0;
    let mut view = node()
        .focusable(FocusPolicy::Tab)
        .measure(
            move |known: Dimensions<Option<f64>>, available: Dimensions<AvailableSpace>| {
                let width = known.width.unwrap_or(match available.width {
                    AvailableSpace::Definite(width) => preferred_width.min(width),
                    AvailableSpace::MaxContent => preferred_width,
                    AvailableSpace::MinContent => 0.0,
                });
                Dimensions {
                    width,
                    height: known.height.unwrap_or(line_height),
                }
            },
        )
        .on_pointer(handle_pointer);
    view.setup.push(Box::new(move |tree, id, _| {
        if control.node().is_some()
            || tree
                .interaction
                .editors
                .iter()
                .any(|(_, node)| Rc::ptr_eq(&control.0.model, &node.control.0.model))
        {
            return Err(UiError::View("editable control is already mounted".into()));
        }
        let read_only = control.is_read_only();
        let secure = control.is_secure();
        let (mode, revision, committed_revision, initial_source) = {
            let model = control.model()?;
            (
                model.mode(),
                model.presentation().revision,
                model.committed_revision(),
                model.source().to_owned(),
            )
        };
        keys::install(tree, id, mode)?;
        control.0.node.set(Some(id));
        tree.node(id)?;
        let system = tree.effective_text_system();
        tree.interaction.editors.insert(
            id.slot,
            EditorNode {
                control,
                system,
                appearance: EditorAppearance {
                    color: style.color,
                    weight: style.weight,
                    decorations: None,
                },
                base_weight: style.weight,
                placeholder: None,
                style,
                layout: RefCell::new(None),
                scroll: Cell::default(),
                viewport: Cell::default(),
                reveal: Cell::new(true),
                blink: Cell::default(),
                last_edit: Cell::new(revision),
                committed_revision: Cell::new(committed_revision),
                staged_external: RefCell::new(None),
                commit_handler: None,
                desired_x: Cell::new(None),
                drag_anchor: Cell::new(None),
            },
        );
        if let Some(sem) = tree.arena.semantics.get_mut(id.slot)
            && matches!(
                sem.role,
                super::SemanticRole::TextBox | super::SemanticRole::SearchBox
            )
        {
            sem.read_only = read_only;
            if secure {
                sem.value.clear();
            } else if sem.value.is_empty() {
                sem.value = initial_source;
            }
        }
        tree.install_editor_style(id)
    }));
    view
}

fn handle_pointer(event: &UiPointerEvent, tree: &UiTree, commands: &mut UiCommands) {
    let id = event.current_target;
    let primary = event.button == Some(PointerButton::Primary);
    let dragging = tree.capture_holder() == Some(id);
    if tree.focused_node() != Some(id) && event.kind != PointerEventKind::Cancel {
        return;
    }
    match event.kind {
        PointerEventKind::Down if primary => {
            commands.editor_pointer(*event);
            commands.capture(id);
            commands.stop_propagation();
        }
        PointerEventKind::Move if dragging && event.buttons & 1 != 0 => {
            commands.editor_pointer(*event);
            commands.stop_propagation();
        }
        PointerEventKind::Up if primary && dragging => {
            commands.editor_pointer(*event);
            commands.release_capture(id);
            commands.stop_propagation();
        }
        PointerEventKind::Cancel => commands.editor_pointer(*event),
        _ => {}
    }
}

impl UiCommands {
    /// Queues an editor refresh after a direct change through its shared model.
    pub fn refresh_editor(&mut self, id: NodeId) {
        self.push(Command::Mutation(
            id,
            Box::new(move |tree, _, _| tree.refresh_editor(id).map(|_| ())),
        ));
    }

    fn editor_pointer(&mut self, event: UiPointerEvent) {
        self.push(Command::Mutation(
            event.current_target,
            Box::new(move |tree, _, _| tree.editor_pointer(event)),
        ));
    }
}

impl EditorNode {
    pub(super) fn appearance(&self) -> EditorAppearance {
        self.appearance
    }

    pub(super) fn resolve_appearance(
        &self,
        color: Option<Color>,
        weight: Option<u16>,
        decorations: Option<EditorDecorations>,
    ) -> EditorAppearance {
        EditorAppearance {
            color: color.unwrap_or(self.style.color),
            weight: weight.unwrap_or(self.base_weight),
            decorations,
        }
    }

    pub(super) fn set_appearance(&mut self, appearance: EditorAppearance) -> bool {
        if self.style.weight != appearance.weight {
            self.style.weight = appearance.weight;
            *self.layout.get_mut() = None;
            self.reveal.set(true);
        }
        std::mem::replace(&mut self.appearance, appearance) != appearance
    }

    fn note_edit(&self, reset_column: bool) -> Result<bool, UiError> {
        let revision = self.control.model()?.presentation().revision;
        if self.last_edit.replace(revision) == revision {
            return Ok(false);
        }
        if reset_column {
            self.desired_x.set(None);
        }
        self.reveal.set(true);
        self.blink.set(Blink::default());
        Ok(true)
    }

    fn layout_for(
        &self,
        model: &Editor,
        viewport: Rect,
    ) -> Result<(EditLayout, Option<MaskedText>), UiError> {
        let width = (model.mode() == EditMode::MultiLine).then_some(viewport.size().width());
        let presented = model.presentation();
        let secure = self.control.is_secure();
        let mut cache = self
            .layout
            .try_borrow_mut()
            .map_err(|_| UiError::HandlerBusy)?;
        if let Some(cached) = cache.as_ref()
            && cached.revision == presented.text_revision
            && cached.width == width
            && cached.secure == secure
        {
            return Ok((cached.layout.clone(), cached.masked.clone()));
        }
        let masked = secure.then(|| MaskedText::new(presented.text));
        let shaped_source = masked.as_ref().map_or(presented.text, MaskedText::text);
        let mut fonts = self
            .system
            .try_borrow_mut()
            .map_err(|_| UiError::HandlerBusy)?;
        let layout = fonts
            .layout_editable_with_shaping(
                cache.as_ref().map(|cached| &cached.layout),
                shaped_source,
                &self.style,
                TextShaping::default(),
                width,
            )
            .map_err(ui_layout_error)?;
        *cache = Some(CachedLayout {
            layout: layout.clone(),
            masked: masked.clone(),
            revision: presented.text_revision,
            width,
            secure,
        });
        Ok((layout, masked))
    }

    fn committed_geometry(
        &self,
        geometry: &PreparedGeometry,
    ) -> Result<(EditLayout, Option<MaskedText>), UiError> {
        let model = self.control.model()?;
        if model.presentation().marked.is_none() {
            return Ok((geometry.layout.clone(), geometry.masked.clone()));
        }
        let masked = self
            .control
            .is_secure()
            .then(|| MaskedText::new(model.source()));
        let source = masked.as_ref().map_or(model.source(), MaskedText::text);
        let width =
            (model.mode() == EditMode::MultiLine).then_some(geometry.viewport.size().width());
        let layout = self
            .system
            .try_borrow_mut()
            .map_err(|_| UiError::HandlerBusy)?
            .update_editable_layout(&geometry.layout, source, &self.style, width)
            .map_err(ui_layout_error)?;
        Ok((layout, masked))
    }

    fn prepare_geometry(&self, viewport: Rect) -> Result<PreparedGeometry, UiError> {
        let model = self.control.model()?;
        let (layout, masked) = self.layout_for(&model, viewport)?;
        let size = viewport.size();
        let resized = self.viewport.replace(size) != size;
        let mut scroll = self.scroll.get();
        let active_display = display_caret(masked.as_ref(), model.presentation().selection.active);
        if (self.reveal.replace(false) || (resized && model.session().is_some()))
            && let Some(caret) = layout.caret_rect(active_display)
        {
            scroll = reveal_caret(scroll, size, caret);
        }
        scroll = clamp_scroll(scroll, layout.bounds(), size);
        self.scroll.set(scroll);
        let at = viewport.origin();
        let origin = Point::new(at.x() - scroll.x(), at.y() - scroll.y());
        Ok(PreparedGeometry {
            layout,
            masked,
            origin,
            viewport,
        })
    }
}

fn display_caret(masked: Option<&MaskedText>, caret: Caret) -> Caret {
    masked.map_or(caret, |mask| mask.real_to_masked_caret(caret))
}

fn real_caret(masked: Option<&MaskedText>, caret: Caret) -> Caret {
    masked.map_or(caret, |mask| mask.masked_to_real_caret(caret))
}

fn display_range(masked: Option<&MaskedText>, range: Range<usize>) -> Range<usize> {
    match masked {
        Some(mask) => mask.real_to_masked_range(range),
        None => range,
    }
}

fn display_selection(masked: Option<&MaskedText>, selection: Selection) -> Selection {
    masked.map_or(selection, |mask| mask.real_to_masked_selection(selection))
}

fn clamp_scroll(scroll: Point, bounds: Rect, viewport: Size) -> Point {
    let [left, top, right, bottom] = bounds.edges();
    let lo_x = left.min(0.0);
    let hi_x = (right - viewport.width()).max(0.0).max(lo_x);
    let lo_y = top.min(0.0);
    let hi_y = (bottom - viewport.height()).max(0.0).max(lo_y);
    Point::new(scroll.x().clamp(lo_x, hi_x), scroll.y().clamp(lo_y, hi_y))
}

fn reveal_caret(scroll: Point, viewport: Size, rect: Rect) -> Point {
    fn reveal_axis(scroll: f64, size: f64, low: f64, high: f64) -> f64 {
        let hi = 4.0_f64.max(0.0);
        let margin = ((size - (high - low)) / 2.0).clamp(0.0, hi);
        if low - margin < scroll || high - low > size {
            low - margin
        } else if high + margin > scroll + size {
            high + margin - size
        } else {
            scroll
        }
    }
    let [left, top, right, bottom] = rect.edges();
    Point::new(
        reveal_axis(scroll.x(), viewport.width(), left, right),
        reveal_axis(scroll.y(), viewport.height(), top, bottom),
    )
}

fn caret_for_geometry(geometry: &PreparedGeometry, caret: Caret) -> Result<Rect, UiError> {
    geometry
        .layout
        .caret_rect(caret)
        .map(|rect| translate_rect(rect, geometry.origin))
        .ok_or_else(|| UiError::Text("editing caret lies outside displayed text".into()))
}

fn translate_rect(rect: Rect, delta: Point) -> Rect {
    let [left, top, right, bottom] = rect.edges();
    Rect::new(
        left + delta.x(),
        top + delta.y(),
        right + delta.x(),
        bottom + delta.y(),
    )
}

fn relative(point: Point, origin: Point) -> Point {
    Point::new(point.x() - origin.x(), point.y() - origin.y())
}

fn intersect(left: Rect, right: Rect) -> Rect {
    let [ax0, ay0, ax1, ay1] = left.edges();
    let [bx0, by0, bx1, by1] = right.edges();
    let x = ax0.max(bx0);
    let y = ay0.max(by0);
    Rect::new(x, y, ax1.min(bx1).max(x), ay1.min(by1).max(y))
}

fn nonempty(rect: Rect) -> bool {
    let size = rect.size();
    size.width() > 0.0 && size.height() > 0.0
}

fn ui_edit_error(error: EditError) -> UiError {
    UiError::Text(error.to_string())
}

fn ui_layout_error(error: oxiview_text::Error) -> UiError {
    UiError::Text(error.to_string())
}

#[cfg(test)]
mod tests;
