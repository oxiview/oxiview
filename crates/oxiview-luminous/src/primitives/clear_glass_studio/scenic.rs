//! Static studio images and bounded scanline work for progressively mounted scenes.

use super::StudioState;
use super::backdrop::{ScenicBackdropPreset, ScenicRaster, render_scenic_backdrop};
use super::driver::wake_root;
use super::styles::thumb_card_style;
use oxiview_base::{Affine, PixelSize, Point, Rect, RgbaImage, Size};
use oxiview_core::{AnimationStatus, NodeId, UiError, UiTree};
use oxiview_scene::Primitive;
use std::{cell::RefCell, rc::Rc};

#[derive(Default)]
pub(super) struct ScenicSlot {
    image: Option<Frame>,
    job: Option<Job>,
}

struct Job {
    id: NodeId,
    preset: ScenicBackdropPreset,
    size: PixelSize,
    placement: Rect,
    raster: Option<Box<ScenicRaster>>,
}

#[derive(Clone)]
struct Frame {
    preset: ScenicBackdropPreset,
    size: PixelSize,
    image: RgbaImage,
    placement: Option<Rect>,
}

impl Frame {
    fn install(&mut self, tree: &mut UiTree, id: NodeId, placement: Rect) -> Result<(), UiError> {
        if self.placement != Some(placement) {
            tree.set_content(id, vec![Primitive::Image(placement, self.image.clone())])?;
            self.placement = Some(placement);
        }
        Ok(())
    }
}

impl ScenicSlot {
    pub(super) fn reuse(&mut self, old: &Self) {
        self.image = old.image.clone();
        if let Some(frame) = &mut self.image {
            frame.placement = None;
        }
    }

    pub(super) fn pending(&self) -> bool {
        self.job.is_some()
    }

    fn show(
        &mut self,
        tree: &mut UiTree,
        id: NodeId,
        preset: ScenicBackdropPreset,
        placement: Rect,
        image: RgbaImage,
    ) -> Result<(), UiError> {
        let mut frame = Frame {
            preset,
            size: PixelSize {
                width: image.width(),
                height: image.height(),
            },
            image,
            placement: None,
        };
        frame.install(tree, id, placement)?;
        self.image = Some(frame);
        Ok(())
    }

    fn preview(&mut self, tree: &mut UiTree) -> Result<(), UiError> {
        let Some(job) = &self.job else { return Ok(()) };
        if let Some(frame) = &mut self.image
            && frame.preset == job.preset
        {
            return frame.install(tree, job.id, job.placement);
        }
        let scale = (320. / f64::from(job.size.width.max(job.size.height))).min(0.5);
        let size = PixelSize {
            width: (f64::from(job.size.width) * scale).ceil() as u32,
            height: (f64::from(job.size.height) * scale).ceil() as u32,
        };
        let preview = render_scenic_backdrop(job.preset, size, 0., 0.);
        self.show(tree, job.id, job.preset, job.placement, preview)
    }

    fn advance(&mut self, tree: &mut UiTree, pixel_budget: usize) -> Result<(), UiError> {
        let Some(mut job) = self.job.take() else {
            return Ok(());
        };
        let mut raster = match job.raster.take() {
            Some(started) => started,
            None => Box::new(
                ScenicRaster::new(job.preset, job.size, 0., 0.).ok_or(UiError::InvalidViewport)?,
            ),
        };
        if raster.advance(pixel_budget) {
            self.show(tree, job.id, job.preset, job.placement, raster.finish())?;
        } else {
            job.raster = Some(raster);
            self.job = Some(job);
        }
        Ok(())
    }
}

pub(super) fn advance_scenery(
    tree: &mut UiTree,
    state: &Rc<RefCell<StudioState>>,
    pixel_budget: usize,
) -> Result<AnimationStatus, UiError> {
    let mut state = state.try_borrow_mut().map_err(|_| UiError::HandlerBusy)?;
    // Complete the visible project shot before the much larger wallpaper,
    // most of which sits behind the frosted sidebar.
    let Some(index) = [1, 0, 2, 3, 4, 5]
        .into_iter()
        .find(|&i| state.scenic[i].pending())
    else {
        return Ok(AnimationStatus::Settled);
    };
    // Spare the entrance animation most of the CPU work for a card which
    // has yet to scroll into view. Visible controls receive the full budget.
    let visible = preview_if_visible(tree, &mut state)?;
    let budget = if visible {
        pixel_budget
    } else {
        pixel_budget / 3
    };
    state.scenic[index].advance(tree, budget)?;
    Ok(if state.scenic.iter().any(ScenicSlot::pending) {
        AnimationStatus::Active
    } else {
        AnimationStatus::Settled
    })
}

fn preview_if_visible(tree: &mut UiTree, state: &mut StudioState) -> Result<bool, UiError> {
    if let Some(id) = state.root_node {
        let [_, top, _, bottom] = tree.bounds(id)?.edges();
        if bottom > 0. && top < tree.bounds(tree.root())?.edges()[3] {
            for slot in &mut state.scenic {
                slot.preview(tree)?;
            }
            return Ok(true);
        }
    }
    Ok(false)
}

pub(super) fn paint_scenic_surfaces(
    tree: &mut UiTree,
    state: &Rc<RefCell<StudioState>>,
) -> Result<(), UiError> {
    let mut guard = state.try_borrow_mut().map_err(|_| UiError::HandlerBusy)?;
    let preset = guard.preset;
    let progressive = guard.pixel_budget.is_some();
    let pan = Point::new(guard.pan_x, guard.pan_y);
    if let Some(id) = guard.backdrop_node.filter(|&id| tree.contains(id)) {
        paint_frame(
            tree,
            id,
            preset,
            Some(pan),
            progressive,
            &mut guard.scenic[0],
        )?;
    }
    if let Some(id) = guard.hero_shot_node.filter(|&id| tree.contains(id)) {
        paint_frame(tree, id, preset, None, progressive, &mut guard.scenic[1])?;
    }
    for shot in ScenicBackdropPreset::ALL {
        let idx = shot.index();
        if let Some(id) = guard.thumb_nodes[idx].filter(|&id| tree.contains(id)) {
            tree.set_style(id, thumb_card_style(shot == preset, guard.palette.iris))?;
            paint_frame(
                tree,
                id,
                shot,
                None,
                progressive,
                &mut guard.scenic[idx + 2],
            )?;
        }
    }
    if guard.scenic.iter().any(ScenicSlot::pending) {
        preview_if_visible(tree, &mut guard)?;
        wake_root(tree, guard.backdrop_node)?;
    }
    Ok(())
}

// Pan outside the repaint boundary. The overscan stays in layer space, so
// moving the wallpaper cannot invalidate its pixels or the separate hero shot.
fn paint_frame(
    tree: &mut UiTree,
    id: NodeId,
    preset: ScenicBackdropPreset,
    pan: Option<Point>,
    progressive: bool,
    slot: &mut ScenicSlot,
) -> Result<(), UiError> {
    let bounds = tree.bounds(id)?.size();
    if bounds.width() < 2.0 || bounds.height() < 2.0 {
        return Ok(());
    }
    let placement = if let Some(p) = pan {
        let mx = bounds.width() * 0.14;
        let my = bounds.height() * 0.07;
        let shift = Affine::new([1., 0., 0., 1., -mx * p.x(), -my * p.y()]);
        tree.set_composite(id, shift, 1.)?;
        Rect::from_origin_size(
            Point::new(-mx, -my),
            Size::new(bounds.width() + 2.0 * mx, bounds.height() + 2.0 * my),
        )
    } else {
        Rect::from_origin_size(Point::new(0.0, 0.0), bounds)
    };
    let size = placement.size();
    let scale = (4096.0 / size.width().max(size.height())).min(2.0);
    let raster = PixelSize {
        width: (size.width() * scale).ceil() as u32,
        height: (size.height() * scale).ceil() as u32,
    };
    if let Some(cache) = &mut slot.image
        && cache.size == raster
        && cache.preset == preset
    {
        slot.job = None;
        return cache.install(tree, id, placement);
    }
    if progressive {
        if let Some(job) = &mut slot.job
            && job.size == raster
            && job.preset == preset
        {
            job.placement = placement;
        } else {
            slot.job = Some(Job {
                id,
                preset,
                size: raster,
                placement,
                raster: None,
            });
        }
        return Ok(());
    }
    slot.show(
        tree,
        id,
        preset,
        placement,
        render_scenic_backdrop(preset, raster, 0., 0.),
    )
}
