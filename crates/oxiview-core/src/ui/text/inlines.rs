//! Mounts inline views on the window thread and bridges their intrinsic layout to paragraph shaping.

use super::{TextNode, rich_text};
use crate::ui::{
    NodeId, UiError, UiTree, View, commands,
    layout::{IntrinsicInlineRoot, TreeLayout},
    node, pointer,
};
use oxiview_base::{Point, Size};
use oxiview_layout::{LayoutBox, TaffyLayout};
use oxiview_style::{Length, Position, Style};
use oxiview_text::{InlineBoxSpec, RichText, TextStyle};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    rc::Rc,
};

/// A retained view inserted immediately before a UTF-8 byte offset in a paragraph.
#[must_use]
pub struct InlineView {
    index: usize,
    view: View,
}

impl InlineView {
    /// Inserts `view` at `index`, including zero or the end of the source.
    pub fn new(index: usize, view: View) -> Self {
        Self { index, view }
    }
}

/// Shapes text and retained child views in one flow. Runs at the same UTF-8 byte
/// offset follow their input order. Each view's measured border box (including
/// outer margins inside its inline reservation) centers optically on the line's cap-height.
///
/// Invalid initial offsets fail the mount. Replacing the paragraph's text preserves
/// insertion offsets and hides runs whose offsets are no longer character boundaries.
///
/// ```
/// use oxiview_core::{InlineView, RichText, TextStyle, rich_text_inlines, text};
///
/// let style = TextStyle::default();
/// let keycap = text("[Space]", style.clone());
/// let paragraph = rich_text_inlines(
///     RichText::plain("Press  to run"),
///     style,
///     vec![InlineView::new("Press ".len(), keycap)],
/// );
/// ```
pub fn rich_text_inlines(source: RichText, style: TextStyle, inlines: Vec<InlineView>) -> View {
    let paragraph = rich_text(source, style);
    if inlines.is_empty() {
        return paragraph;
    }
    // Taffy calls the measurement port only on leaves. A non-interactive flow
    // child supplies the paragraph's intrinsic dimensions alongside the absolute runs.
    let mut flow = Style {
        hit_test: false,
        ..Style::default()
    };
    flow.layout.min_width = Length::Points(0.0);
    flow.layout.flex_grow = 1.0;
    let mut paragraph = paragraph.child(node().style(flow));
    let mut inlines = inlines;
    inlines.sort_by_key(|run| run.index);
    let mut indices = Vec::with_capacity(inlines.len());
    for InlineView { index, view } in inlines {
        let mut shell = Style {
            hit_test: false,
            ..Style::default()
        };
        shell.layout.position = Position::Absolute;
        indices.push(index);
        paragraph = paragraph.child(node().style(shell).child(view));
    }
    paragraph.on_setup(move |tree, id| tree.install_inline_paragraph(id, indices))
}

pub(super) struct MountedParagraph {
    reservations: RefCell<Vec<InlineBoxSpec>>,
    proxy: NodeId,
    runs: Vec<MountedRun>,
}

struct MountedRun {
    // Only the framework owns this shell's visibility. A caller can independently
    // hide its child and keep that state when the paragraph grows again.
    shell: NodeId,
    index: usize,
    engine: RefCell<TaffyLayout<NodeId>>,
}

pub(in crate::ui) struct MeasuredParagraph {
    paragraph: NodeId,
    runs: Vec<MeasuredRun>,
}

struct MeasuredRun {
    shell: NodeId,
    reservation: Option<InlineBoxSpec>,
    subtree: Vec<(NodeId, LayoutBox)>,
}

impl TextNode {
    pub(super) fn cap_half_height(&self) -> Result<f64, UiError> {
        let appearance = self.appearance();
        let style = TextStyle {
            font_size: appearance.font_size,
            weight: appearance.weight,
            ..self.style.clone()
        };
        let probe = self
            .system
            .try_borrow_mut()
            .map_err(|_| UiError::HandlerBusy)?
            .layout("H", &style, None)
            .map_err(|err| UiError::Text(err.to_string()))?;
        Ok(probe
            .first_cap_half_height()
            .unwrap_or(appearance.font_size * 0.36))
    }

    pub(super) fn inline_source(&self, source: &RichText) -> Result<Option<RichText>, UiError> {
        let Some(paragraph) = self.inlines.get() else {
            return Ok(None);
        };
        let measured = paragraph
            .reservations
            .try_borrow()
            .map_err(|_| UiError::HandlerBusy)?;
        if measured.is_empty() {
            return Ok(None);
        }
        let mut boxes = source.inline_boxes().to_vec();
        boxes.extend(measured.iter().copied());
        source
            .clone()
            .with_inline_boxes(boxes)
            .map(Some)
            .map_err(|err| UiError::Text(err.to_string()))
    }
}

impl UiTree {
    fn install_inline_paragraph(&mut self, id: NodeId, indices: Vec<usize>) -> Result<(), UiError> {
        let text = Rc::clone(self.text_node(id)?);
        let source = text.source.try_borrow().map_err(|_| UiError::HandlerBusy)?;
        if indices
            .iter()
            .any(|&index| !source.as_str().is_char_boundary(index))
        {
            return Err(UiError::Text(
                "inline view offset must be a UTF-8 character boundary".into(),
            ));
        }
        let Some((&proxy, shells)) = self.children(id)?.split_first() else {
            return Err(UiError::View(
                "inline paragraph has no measurement node".into(),
            ));
        };
        let runs = shells
            .iter()
            .copied()
            .zip(indices)
            .map(|(shell, index)| MountedRun {
                shell,
                index,
                engine: RefCell::default(),
            })
            .collect();
        self.set_measure(proxy, Rc::clone(&text))?;
        text.inlines
            .set(Box::new(MountedParagraph {
                reservations: RefCell::default(),
                proxy,
                runs,
            }))
            .map_err(|_| UiError::View("inline views already installed on paragraph".into()))?;
        self.inline_paragraphs.insert(id.slot, id);
        Ok(())
    }

    pub(in crate::ui) fn invalidate_inline_measure_proxy(
        &mut self,
        id: NodeId,
    ) -> Result<(), UiError> {
        if !self.inline_paragraphs.is_empty()
            && let Some(paragraph) = self
                .arena
                .texts
                .get(id.slot)
                .and_then(|text| text.inlines.get())
        {
            let proxy = paragraph.proxy;
            if self.parent(proxy) == Ok(Some(id)) {
                self.bump_measure_revision(proxy)?;
            }
        }
        Ok(())
    }

    pub(in crate::ui) fn measure_inline_paragraphs(
        &mut self,
        viewport: Size,
    ) -> Result<Vec<MeasuredParagraph>, UiError> {
        let nodes = &self.arena.nodes;
        self.inline_paragraphs.retain(|_, id| {
            nodes
                .get(id.slot)
                .and_then(Option::as_ref)
                .is_some_and(|n| n.id == *id)
        });
        let mut ordered = self
            .inline_paragraphs
            .values()
            .map(|&id| self.depth(id).map(|depth| (depth, id)))
            .collect::<Result<Vec<_>, _>>()?;
        // Nested paragraphs must publish their shaped intrinsic size before
        // an outer inline subtree is measured. Placement reverses this order.
        ordered.sort_by_key(|&(depth, id)| (std::cmp::Reverse(depth), id.slot));
        let mut measured = Vec::with_capacity(ordered.len());
        for (_, id) in ordered {
            let text = Rc::clone(self.text_node(id)?);
            if let Some(paragraph) = text.inlines.get() {
                measured.push(self.measure_inline_paragraph(id, &text, paragraph, viewport)?);
            }
        }
        Ok(measured)
    }

    fn measure_inline_paragraph(
        &mut self,
        id: NodeId,
        text: &TextNode,
        paragraph: &MountedParagraph,
        viewport: Size,
    ) -> Result<MeasuredParagraph, UiError> {
        let cap_half = text.cap_half_height()?;
        let source = text.source.try_borrow().map_err(|_| UiError::HandlerBusy)?;
        let authored: HashSet<_> = source.inline_boxes().iter().map(|b| b.id).collect();
        let mut available_ids = (0..=u64::MAX).filter(|candidate| !authored.contains(candidate));
        let mut runs = Vec::with_capacity(paragraph.runs.len());
        let mut reservations = Vec::with_capacity(paragraph.runs.len());
        for run in &paragraph.runs {
            if self.parent(run.shell) != Ok(Some(id)) {
                continue;
            }
            let mut subtree = Vec::new();
            let reservation = if source.as_str().is_char_boundary(run.index) {
                let mut adapter = TreeLayout {
                    tree: self,
                    output: &mut subtree,
                    viewport: IntrinsicInlineRoot(run.shell),
                };
                run.engine
                    .try_borrow_mut()
                    .map_err(|_| UiError::HandlerBusy)?
                    .compute(&mut adapter, run.shell, viewport)
                    .map_err(|err| UiError::Layout(err.to_string()))?;
                let size = subtree
                    .iter()
                    .find(|(node, _)| *node == run.shell)
                    .ok_or(UiError::StaleNode)?
                    .1
                    .size;
                let spec = InlineBoxSpec {
                    id: available_ids.next().ok_or(UiError::IdentityExhausted)?,
                    index: run.index,
                    width: size.width(),
                    height: size.height(),
                    baseline: Some((size.height() * 0.5 + cap_half).max(0.0)),
                };
                reservations.push(spec);
                Some(spec)
            } else {
                None
            };
            runs.push(MeasuredRun {
                shell: run.shell,
                reservation,
                subtree,
            });
        }
        drop(source);
        let mut previous = paragraph
            .reservations
            .try_borrow_mut()
            .map_err(|_| UiError::HandlerBusy)?;
        if *previous != reservations {
            *previous = reservations;
            self.invalidate_measure(id)?;
        }
        Ok(MeasuredParagraph {
            paragraph: id,
            runs,
        })
    }

    pub(in crate::ui) fn place_inline_paragraphs(
        &mut self,
        paragraphs: Vec<MeasuredParagraph>,
        handler: &mut pointer::Handler<'_>,
        work: &mut commands::Work,
    ) -> Result<(), UiError> {
        if paragraphs.is_empty() {
            return Ok(());
        }
        for paragraph in paragraphs.into_iter().rev() {
            let geometry = self.node(paragraph.paragraph)?.layout;
            let left = geometry.border.left + geometry.padding.left;
            let top = geometry.border.top + geometry.padding.top;
            let width =
                (geometry.size.width() - left - geometry.border.right - geometry.padding.right)
                    .max(0.0);
            let layout = self
                .text_node(paragraph.paragraph)?
                .paragraph(Some(width))?;
            let positions: HashMap<_, _> = layout
                .inline_boxes()
                .iter()
                .map(|b| (b.id, b.rect.origin()))
                .collect();
            for run in paragraph.runs {
                let visible = run.reservation.and_then(|spec| positions.get(&spec.id));
                if self.node(run.shell)?.hidden == visible.is_some() {
                    self.apply(
                        commands::Command::Visible(run.shell, visible.is_some()),
                        handler,
                        work,
                    )?;
                }
                let Some(position) = visible else { continue };
                for (id, mut geometry) in run.subtree {
                    if self.is_overlay_node(id) {
                        continue;
                    }
                    if id == run.shell {
                        geometry.location = Point::new(left + position.x(), top + position.y());
                    }
                    self.commit_scroll_layout(id, geometry)?;
                }
            }
        }
        self.reposition_active_overlays()
    }
}
