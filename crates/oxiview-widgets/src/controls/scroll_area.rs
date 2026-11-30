//! Self-managed scroll viewports and scroll areas with zero-lag scrollbar synchronization.

use super::scrollbar::{Scrollbar, ScrollbarAxis, TRACK_THICKNESS};
use super::theme::ensure_theme;
use super::{Handle, px};
use oxiview_base::Size;
use oxiview_core::{NodeId, NodeSemantics, ScrollAxes, SemanticRole, UiError, UiTree, View, node};
use oxiview_style::{
    Display, FlexDirection, LayoutPatch, Overflow, Position, StylePatch, linear::LinearMetrics,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

/// Lightweight handle identifying a scroll viewport for pairing with one or more [Scrollbar]s.
#[derive(Clone, Default)]
pub struct ScrollViewport {
    node: Rc<Cell<Option<NodeId>>>,
    scrollbars: Rc<RefCell<Vec<(ScrollbarAxis, Scrollbar)>>>,
}

impl ScrollViewport {
    /// Returns the mounted scroll viewport node identity, if mounted.
    pub fn node(&self) -> Option<NodeId> {
        self.node.get()
    }

    /// Mounts `view` with automatic child-extent measurement on `axes` and attaches bound scrollbars.
    pub fn mount_auto(&self, axes: ScrollAxes, view: View) -> View {
        self.attach(view.auto_scroll(axes))
    }

    /// Mounts `view` as a virtualized scroll viewport and attaches bound scrollbars.
    pub fn mount_virtual(&self, view: View) -> View {
        self.attach(view)
    }

    pub(super) fn register_scrollbar(
        &self,
        tree: &UiTree,
        axis: ScrollbarAxis,
        scrollbar: &Scrollbar,
    ) -> Result<Option<NodeId>, UiError> {
        let mut scrollbars = self
            .scrollbars
            .try_borrow_mut()
            .map_err(|_| UiError::HandlerBusy)?;
        let exists = scrollbars.iter().any(|(existing_axis, existing)| {
            *existing_axis == axis && existing.same_handle(scrollbar)
        });
        if !exists {
            scrollbars.push((axis, scrollbar.clone()));
        }
        Ok(self.node.get().filter(|&vp_id| tree.contains(vp_id)))
    }

    fn attach(&self, view: View) -> View {
        let viewport = self.clone();
        view.on_setup(move |tree, id| {
            if tree.scroll_state(id).is_err() {
                tree.set_scroll_content_extent(id, Size::default())?;
            }
            viewport.node.set(Some(id));
            let bound = {
                let mut scrollbars = viewport
                    .scrollbars
                    .try_borrow_mut()
                    .map_err(|_| UiError::HandlerBusy)?;
                scrollbars.retain(|(_, bar)| bar.node().is_none_or(|track| tree.contains(track)));
                scrollbars.clone()
            };
            for (axis, bar) in bound {
                if bar.node().is_some_and(|track| tree.contains(track)) {
                    bar.bind_viewport(tree, axis, id)?;
                }
            }
            Ok(())
        })
    }
}

/// Self-managed scroll area combining a clipped viewport with synchronized scrollbars.
#[derive(Clone, Default)]
pub struct ScrollArea {
    root: Handle,
    viewport: ScrollViewport,
    vertical: Scrollbar,
    horizontal: Scrollbar,
}

impl ScrollArea {
    /// Returns the mounted outer scroll-area container identity.
    pub fn node(&self) -> Option<NodeId> {
        self.root.node()
    }

    /// Returns the handle for the inner scroll viewport.
    pub fn viewport(&self) -> &ScrollViewport {
        &self.viewport
    }

    /// Returns the mounted inner scroll viewport identity.
    pub fn viewport_node(&self) -> Option<NodeId> {
        self.viewport.node()
    }

    /// Returns the vertical scrollbar handle.
    pub fn vertical_scrollbar(&self) -> &Scrollbar {
        &self.vertical
    }

    /// Returns the horizontal scrollbar handle.
    pub fn horizontal_scrollbar(&self) -> &Scrollbar {
        &self.horizontal
    }

    /// Builds a vertically scrollable area measuring `content`'s vertical extent automatically.
    pub fn vertical(&self, name: &str, content: View) -> Result<View, UiError> {
        let viewport = self
            .viewport
            .mount_auto(ScrollAxes::VERTICAL, content_viewport(content));
        let scrollbar = self
            .vertical
            .bound_view(ScrollbarAxis::Vertical, name, &self.viewport)?;
        Ok(self.mount_row_root(name, viewport, scrollbar))
    }

    /// Builds a horizontally scrollable area measuring `content`'s horizontal extent automatically.
    pub fn horizontal(&self, name: &str, content: View) -> Result<View, UiError> {
        let viewport = self
            .viewport
            .mount_auto(ScrollAxes::HORIZONTAL, content_viewport(content));
        let scrollbar =
            self.horizontal
                .bound_view(ScrollbarAxis::Horizontal, name, &self.viewport)?;
        let container = node()
            .semantics(NodeSemantics::new(SemanticRole::ScrollArea, name))
            .style_patch(StylePatch {
                layout: LayoutPatch {
                    flex_direction: Some(FlexDirection::Column),
                    flex_grow: Some(1.),
                    min_width: Some(px(0.)),
                    min_height: Some(px(0.)),
                    row_gap: Some(px(LinearMetrics::SPACE_1)),
                    ..Default::default()
                },
                ..Default::default()
            })
            .child(viewport)
            .child(scrollbar);
        Ok(ensure_theme(self.root.mount(container)))
    }

    /// Builds a two-axis scrollable area measuring `content` on both axes automatically.
    pub fn both(&self, name: &str, content: View) -> Result<View, UiError> {
        let viewport = self
            .viewport
            .mount_auto(ScrollAxes::BOTH, content_viewport(content));
        let vbar = self
            .vertical
            .bound_view(ScrollbarAxis::Vertical, name, &self.viewport)?;
        let hbar = self
            .horizontal
            .bound_view(ScrollbarAxis::Horizontal, name, &self.viewport)?
            .style_patch(StylePatch {
                layout: LayoutPatch {
                    flex_grow: Some(1.),
                    min_width: Some(px(0.)),
                    ..Default::default()
                },
                ..Default::default()
            });
        let top_row = node()
            .style_patch(StylePatch {
                layout: LayoutPatch {
                    flex_direction: Some(FlexDirection::Row),
                    flex_grow: Some(1.),
                    min_width: Some(px(0.)),
                    min_height: Some(px(0.)),
                    column_gap: Some(px(LinearMetrics::SPACE_1)),
                    ..Default::default()
                },
                ..Default::default()
            })
            .child(viewport)
            .child(vbar);
        let corner = node().style_patch(StylePatch {
            hit_test: Some(false),
            layout: LayoutPatch {
                width: Some(px(TRACK_THICKNESS)),
                height: Some(px(TRACK_THICKNESS)),
                flex_shrink: Some(0.),
                ..Default::default()
            },
            ..Default::default()
        });
        let bottom_row = node()
            .style_patch(StylePatch {
                layout: LayoutPatch {
                    flex_direction: Some(FlexDirection::Row),
                    flex_shrink: Some(0.),
                    min_width: Some(px(0.)),
                    column_gap: Some(px(LinearMetrics::SPACE_1)),
                    ..Default::default()
                },
                ..Default::default()
            })
            .child(hbar)
            .child(corner);
        let container = node()
            .semantics(NodeSemantics::new(SemanticRole::ScrollArea, name))
            .style_patch(StylePatch {
                layout: LayoutPatch {
                    flex_direction: Some(FlexDirection::Column),
                    flex_grow: Some(1.),
                    min_width: Some(px(0.)),
                    min_height: Some(px(0.)),
                    row_gap: Some(px(LinearMetrics::SPACE_1)),
                    ..Default::default()
                },
                ..Default::default()
            })
            .child(top_row)
            .child(bottom_row);
        Ok(ensure_theme(self.root.mount(container)))
    }

    /// Builds a vertically scrollable virtualized area whose caller manages row reconciliation and content extent.
    pub fn virtual_vertical(&self, name: &str, viewport_view: View) -> Result<View, UiError> {
        let viewport = self
            .viewport
            .mount_virtual(viewport_view.style_patch(StylePatch {
                overflow: Some(Overflow::Clip),
                layout: LayoutPatch {
                    position: Some(Position::Relative),
                    flex_grow: Some(1.),
                    min_width: Some(px(0.)),
                    min_height: Some(px(0.)),
                    ..Default::default()
                },
                ..Default::default()
            }));
        let scrollbar = self
            .vertical
            .bound_view(ScrollbarAxis::Vertical, name, &self.viewport)?;
        Ok(self.mount_row_root(name, viewport, scrollbar))
    }

    fn mount_row_root(&self, name: &str, viewport: View, scrollbar: View) -> View {
        let container = node()
            .semantics(NodeSemantics::new(SemanticRole::ScrollArea, name))
            .style_patch(StylePatch {
                layout: LayoutPatch {
                    flex_direction: Some(FlexDirection::Row),
                    flex_grow: Some(1.),
                    min_width: Some(px(0.)),
                    min_height: Some(px(0.)),
                    column_gap: Some(px(LinearMetrics::SPACE_1)),
                    ..Default::default()
                },
                ..Default::default()
            })
            .child(viewport)
            .child(scrollbar);
        ensure_theme(self.root.mount(container))
    }
}

fn content_viewport(content: View) -> View {
    node()
        .style_patch(StylePatch {
            overflow: Some(Overflow::Clip),
            layout: LayoutPatch {
                display: Some(Display::Block),
                position: Some(Position::Relative),
                flex_grow: Some(1.),
                min_width: Some(px(0.)),
                min_height: Some(px(0.)),
                ..Default::default()
            },
            ..Default::default()
        })
        .child(content)
}
