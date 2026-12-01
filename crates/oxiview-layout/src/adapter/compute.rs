//! Executes the solver’s layout algorithms and resolves intrinsic measurements and grid baselines.

use super::{Adapter, GridBaseline, GridBaselinePass, translation::available_space, valid_extent};
use crate::*;
use std::{collections::HashMap, rc::Rc};
use taffy::{NodeId, TraversePartialTree, prelude::TaffyMinContent, util::ResolveOrZero};

impl<T: LayoutTree> Adapter<'_, T> {
    pub(super) fn compute_node(
        &mut self,
        id: NodeId,
        inputs: taffy::LayoutInput,
    ) -> taffy::LayoutOutput {
        if self.error.is_some() {
            return taffy::LayoutOutput::HIDDEN;
        }
        if self.depth >= MAX_LAYOUT_DEPTH {
            self.error = Some(LayoutError::ExcessiveDepth);
            return taffy::LayoutOutput::HIDDEN;
        }
        let Some(node) = self.node(id).filter(|&node| self.tree.contains_node(node)) else {
            self.error = Some(LayoutError::InvalidTree);
            return taffy::LayoutOutput::HIDDEN;
        };
        self.depth += 1;
        let display = self.style(id).display;
        let output = if inputs.run_mode == taffy::RunMode::PerformHiddenLayout
            || display == taffy::Display::None
        {
            self.hide(id)
        } else {
            taffy::compute_cached_layout(self, id, inputs, |tree, id, inputs| {
                tree.stats.computed_nodes += 1;
                let mut output = if tree.child_count(id) == 0 {
                    tree.compute_leaf(id, node, inputs)
                } else {
                    match display {
                        taffy::Display::Flex => tree.compute_flex(id, inputs),
                        taffy::Display::Grid => tree.compute_grid(id, inputs),
                        taffy::Display::Block | taffy::Display::FlowRoot => {
                            taffy::compute_block_layout(tree, id, inputs, None)
                        }
                        taffy::Display::None => taffy::LayoutOutput::HIDDEN,
                    }
                };
                if inputs.run_mode == taffy::RunMode::PerformLayout {
                    taffy::compute_oof_layout(tree, id, &mut output);
                }
                output
            })
        };
        self.depth -= 1;
        output
    }

    pub(super) fn participates_in_baseline(
        &self,
        id: NodeId,
        align_items: taffy::AlignItems,
    ) -> bool {
        let style = self.style(id);
        style.display != taffy::Display::None
            && !style.position.is_out_of_flow()
            && style.align_self.unwrap_or(align_items) == taffy::AlignItems::BASELINE
            && !style.margin.top.is_auto()
            && !style.margin.bottom.is_auto()
    }

    fn baseline_group(&self, id: NodeId) -> Option<taffy::AlignItems> {
        let align_items = self.style(id).align_items;
        self.child_ids(id)
            .filter(|&child| self.participates_in_baseline(child, align_items))
            .nth(1)
            .map(|_| align_items)
    }

    fn speculatively<R>(&mut self, compute: impl FnOnce(&mut Self) -> R) -> R {
        if self.speculative_cache.is_some() {
            return compute(self);
        }
        self.speculative_cache = Some(HashMap::new());
        let output = compute(self);
        self.speculative_cache = None;
        output
    }

    fn compute_flex(&mut self, id: NodeId, inputs: taffy::LayoutInput) -> taffy::LayoutOutput {
        if inputs.run_mode == taffy::RunMode::ComputeSize
            && matches!(
                self.style(id).flex_direction,
                taffy::FlexDirection::Row | taffy::FlexDirection::RowReverse
            )
            && self.baseline_group(id).is_some()
        {
            // Taffy performs child layouts during a size-only baseline probe.
            // Discard their geometry and keep their cache out of the final pass.
            return self.speculatively(|tree| taffy::compute_flexbox_layout(tree, id, inputs));
        }
        taffy::compute_flexbox_layout(self, id, inputs)
    }

    fn compute_grid(&mut self, id: NodeId, inputs: taffy::LayoutInput) -> taffy::LayoutOutput {
        let Some(align_items) = self.baseline_group(id) else {
            return taffy::compute_grid_layout(self, id, inputs);
        };
        if inputs.run_mode == taffy::RunMode::ComputeSize {
            if inputs.axis == taffy::RequestedAxis::Horizontal
                || inputs.known_dimensions.height.is_some()
            {
                return self.speculatively(|tree| taffy::compute_grid_layout(tree, id, inputs));
            }
            // Row height depends on the same shims as final placement. Use the
            // resolved grid areas during this measurement without publishing them.
            let layout = taffy::LayoutInput {
                run_mode: taffy::RunMode::PerformLayout,
                ..inputs
            };
            return self.speculatively(|tree| tree.grid_with_baselines(id, layout, align_items));
        }
        self.grid_with_baselines(id, inputs, align_items)
    }

    fn grid_with_baselines(
        &mut self,
        id: NodeId,
        inputs: taffy::LayoutInput,
        align_items: taffy::AlignItems,
    ) -> taffy::LayoutOutput {
        let outer = self.grid_baselines.replace(GridBaselinePass {
            depth: self.depth,
            align_items,
            probes: HashMap::new(),
            placed: HashMap::new(),
        });
        let mut output = taffy::compute_grid_layout(self, id, inputs);
        // Taffy 0.15.1 uses min-content probes before it knows the grid areas.
        // If first-line runs or box insets differ at placement, feed the measured
        // baseline back into row sizing and alignment. Bound iteration for layouts
        // where a baseline shim feeds back into an item's width.
        for _ in 0..3 {
            let Some(pass) = self.grid_baselines.as_mut() else {
                break;
            };
            if self.error.is_some()
                || pass
                    .probes
                    .iter()
                    .all(|(id, value)| pass.placed.get(id) == Some(value))
            {
                break;
            }
            // Keep only items the upstream algorithm actually probed together.
            // The same output is used for both intrinsic height and positioning.
            pass.placed
                .retain(|child, _| pass.probes.contains_key(child));
            pass.probes = std::mem::take(&mut pass.placed);
            output = taffy::compute_grid_layout(self, id, inputs);
        }
        self.grid_baselines = outer;
        output
    }

    pub(super) fn grid_baseline_child(
        &mut self,
        id: NodeId,
        inputs: taffy::LayoutInput,
    ) -> taffy::LayoutOutput {
        let is_probe = inputs.known_dimensions == taffy::Size::NONE
            && inputs.available_space == taffy::Size::MIN_CONTENT;
        let margin_top = self
            .style(id)
            .margin
            .top
            .resolve_or_zero(inputs.parent_size.width, |_, _| 0.0);
        if is_probe {
            if let Some(baseline) = self
                .grid_baselines
                .as_ref()
                .and_then(|pass| pass.probes.get(&id))
            {
                let offset = baseline.offset + (baseline.margin_top - margin_top);
                return taffy::LayoutOutput::from_sizes_and_baselines(
                    taffy::Size {
                        width: 0.0,
                        height: offset.max(0.0),
                    },
                    taffy::Rect::ZERO,
                    taffy::tree::Baselines::from_first(Some(offset)),
                );
            }
            let output = self.speculatively(|tree| tree.compute_node(id, inputs));
            let baseline = self.grid_baseline(id, &output, margin_top);
            if let Some(pass) = self.grid_baselines.as_mut() {
                pass.probes.insert(id, baseline);
            }
            return output;
        }
        let output = self.compute_node(id, inputs);
        let baseline = self.grid_baseline(id, &output, margin_top);
        if let Some(pass) = self.grid_baselines.as_mut() {
            pass.placed.insert(id, baseline);
        }
        output
    }

    fn grid_baseline(
        &self,
        id: NodeId,
        output: &taffy::LayoutOutput,
        margin_top: f32,
    ) -> GridBaseline {
        let offset = output.baselines.first.unwrap_or(output.size.height);
        let offset = if self.style(id).overflow.y.is_scroll_container() {
            offset.min(output.size.height).max(0.0)
        } else {
            offset
        };
        GridBaseline { offset, margin_top }
    }

    fn hide(&mut self, id: NodeId) -> taffy::LayoutOutput {
        if self.speculative_cache.is_some() {
            return taffy::LayoutOutput::HIDDEN;
        }
        let completed = self
            .updates
            .geometry
            .get(&id)
            .is_some_and(|geometry| geometry.hidden);
        let reused = !self.updates.dirty.contains(&id)
            && self
                .retained
                .nodes
                .get(&id)
                .is_some_and(|node| node.geometry.hidden);
        if completed || reused {
            if let Some(geometry) = self.updates.geometry.get_mut(&id) {
                geometry.hidden = true;
            }
            return taffy::LayoutOutput::HIDDEN;
        }
        self.stats.computed_nodes += 1;
        let output = taffy::compute_hidden_layout(self, id);
        if let Some(geometry) = self.updates.geometry.get_mut(&id) {
            geometry.hidden = true;
        }
        output
    }

    fn compute_leaf(
        &mut self,
        id: NodeId,
        node: T::NodeId,
        inputs: taffy::LayoutInput,
    ) -> taffy::LayoutOutput {
        let style = self.converted_style(id).cloned();
        let style = style.as_ref().map_or(&self.default_style, Rc::as_ref);
        let mut output = taffy::compute_leaf_layout(
            inputs,
            style,
            |_, _| 0.0,
            |known, available| {
                if [
                    known.width,
                    known.height,
                    available.width.into_option(),
                    available.height.into_option(),
                ]
                .into_iter()
                .flatten()
                .any(|axis| !axis.is_finite())
                {
                    self.error = Some(LayoutError::InvalidGeometry);
                    return taffy::Size::ZERO;
                }
                self.stats.measured_nodes += 1;
                let measured = self.tree.measure(
                    node,
                    Dimensions {
                        width: known.width.map(f64::from),
                        height: known.height.map(f64::from),
                    },
                    Dimensions {
                        width: available_space(available.width),
                        height: available_space(available.height),
                    },
                );
                if ![measured.width, measured.height]
                    .into_iter()
                    .all(valid_extent)
                {
                    self.error = Some(LayoutError::InvalidGeometry);
                    return taffy::Size::ZERO;
                }
                taffy::Size {
                    width: measured.width as f32,
                    height: measured.height as f32,
                }
            },
        );
        if inputs.run_mode == taffy::RunMode::PerformLayout && self.error.is_none() {
            let padding = style
                .padding
                .resolve_or_zero(inputs.parent_size.width, |_, _| 0.0);
            let border = style
                .border
                .resolve_or_zero(inputs.parent_size.width, |_, _| 0.0);
            let width = (f64::from(output.size.width)
                - (f64::from(border.left) + f64::from(padding.left))
                - f64::from(border.right)
                - f64::from(padding.right))
            .max(0.0);
            if let Some(first_baseline) = self.tree.first_baseline(node, width) {
                let baseline =
                    (first_baseline + f64::from(padding.top) + f64::from(border.top)) as f32;
                if baseline.is_finite() {
                    output.baselines = taffy::tree::Baselines::from_first(Some(baseline));
                } else {
                    self.error = Some(LayoutError::InvalidGeometry);
                }
            }
        }
        output
    }
}
