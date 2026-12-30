//! Device-local residency, placement validation, and painter-order cache substitutions.

use super::surface_cache::SavedBackdrop;
use crate::{PixelSize, external::Registry};
use oxiview_scene::{
    Brush, EncodedLayerBoundary, EncodedNode, EncodedOperation, EncodedScene, ExternalTextureId,
    LayerId, Primitive,
};
use std::collections::HashMap;
use vello_gpu::kurbo;

/// Repaint-boundary cache activity on the current GPU generation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LayerCacheStats {
    /// Placements composited from a previously rasterized boundary.
    pub hits: u64,
    /// Eligible placements newly rasterized (including empty boundaries).
    pub misses: u64,
    /// Surface misses that restored a filtered backdrop and repainted only foreground draws.
    pub foreground_repaints: u64,
    /// Surface misses repaired by refiltering a bounded background change.
    pub background_repaints: u64,
    /// Placements drawn directly.
    pub bypasses: u64,
    /// Entries released to meet the byte budget.
    pub evictions: u64,
    /// Number of retained boundaries.
    pub resident_layers: usize,
    /// Bytes occupied by resident RGBA16F texels.
    pub resident_bytes: usize,
}

pub(crate) struct LayerCache {
    pub(crate) enabled: bool,
    pub(super) budget: usize,
    pub(crate) stats: LayerCacheStats,
    entries: HashMap<RasterKey, Entry>,
    clock: u64,
    frame_start: u64,
    pub(crate) effects: bool,
}

impl Default for LayerCache {
    fn default() -> Self {
        Self {
            enabled: true,
            budget: 64 << 20,
            stats: LayerCacheStats::default(),
            entries: HashMap::new(),
            clock: 0,
            frame_start: 0,
            effects: false,
        }
    }
}

// A panel captured between device pixels may move by a whole number of
// pixels without changing its coverage. Other phases require their own raster.
type RasterKey = (LayerId, [u64; 2]);

struct Entry {
    revision: u64,
    placement: Placement,
    external: Vec<(ExternalTextureId, Option<u64>)>,
    tile: Tile,
    backdrop: Option<SavedBackdrop>,
    used: u64,
}

#[derive(Clone, Copy)]
pub(super) struct Placement {
    scale: [f64; 2],
    translation: kurbo::Vec2,
    phase: [u64; 2],
}

impl Placement {
    pub(super) fn new(boundary: &EncodedLayerBoundary) -> Option<Self> {
        let [a, b, c, d, x, y] = boundary.transform.coefficients();
        let aligned = |n: f64| n.is_finite() && (n - n.round()).abs() <= 1e-4;
        if ![a, b, c, d, x, y].into_iter().all(f64::is_finite)
            || a <= 0.
            || d <= 0.
            || b != 0.
            || c != 0.
        {
            return None;
        }
        let (translation, phase) = if boundary.surface.is_some() {
            let base = [x.floor(), y.floor()];
            (base, [(x - base[0]).to_bits(), (y - base[1]).to_bits()])
        } else if aligned(x) && aligned(y) {
            ([x.round(), y.round()], [0, 0])
        } else {
            return None;
        };
        Some(Self {
            scale: [a, d],
            translation: (translation[0], translation[1]).into(),
            phase,
        })
    }
}

/// Vello's vector group uses an intermediate UNORM attachment. Preserve that
/// rounding at the same stage as direct rendering. Filter passes use RGBA16F.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum RasterMode {
    Isolated,
    Clipped,
    Filtered,
    FilteredClipped,
    Surface,
}

impl RasterMode {
    pub(super) fn new(boundary: &EncodedLayerBoundary, effects: bool) -> Self {
        if boundary.surface.is_some() {
            return Self::Surface;
        }
        if effects {
            return if soft_clips(boundary) {
                Self::FilteredClipped
            } else {
                Self::Filtered
            };
        }
        if soft_clips(boundary) {
            Self::Clipped
        } else {
            Self::Isolated
        }
    }
}

pub(super) fn soft_clips(boundary: &EncodedLayerBoundary) -> bool {
    boundary.clips[boundary.filter_clip_count..]
        .iter()
        .any(|clip| {
            let rect = match clip.shape {
                oxiview_scene::Clip::Rect(rect) => rect,
                oxiview_scene::Clip::RoundedRect(rect, radii) if radii == Default::default() => {
                    rect
                }
                _ => return true,
            };
            !super::pixel_aligned(rect, kurbo::Affine::new(clip.transform.coefficients()))
        })
}

#[derive(Clone)]
pub(super) struct Tile {
    pub(super) mode: RasterMode,
    pub(super) view: Option<wgpu::TextureView>,
    pub(super) bounds: kurbo::Rect,
}

impl Tile {
    pub(super) fn bytes(&self) -> usize {
        self.bounds.width() as usize * self.bounds.height() as usize * 8
    }

    pub(super) fn size(&self) -> PixelSize {
        PixelSize {
            width: self.bounds.width() as u32,
            height: self.bounds.height() as u32,
        }
    }
}

impl LayerCache {
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn inherit_settings(&mut self, previous: &Self) {
        self.budget = previous.budget;
        self.enabled = previous.enabled;
    }
    fn matching(
        &self,
        boundary: &EncodedLayerBoundary,
        external: &Registry,
        effects: bool,
    ) -> Option<(&Entry, Placement)> {
        if !self.enabled || self.budget == 0 {
            return None;
        }
        let placement = Placement::new(boundary)?;
        let entry = self.entries.get(&(boundary.id, placement.phase))?;
        (entry.revision == boundary.subtree_revision
            && entry.placement.scale == placement.scale
            && entry.tile.mode == RasterMode::new(boundary, effects)
            && entry
                .external
                .iter()
                .all(|&(id, rev)| external.revision(id) == rev))
        .then_some((entry, placement))
    }

    pub(crate) fn can_skip(
        &self,
        boundary: &EncodedLayerBoundary,
        external: &Registry,
        effects: bool,
    ) -> bool {
        self.matching(boundary, external, effects).is_some()
    }

    pub(super) fn hits(&mut self, input: &EncodedScene, external: &Registry) -> Tiles {
        self.effects = super::needs_effects(input);
        self.frame_start = self.clock + 1;
        let mut tiles = Tiles::default();
        for boundary in input.repaint_boundaries() {
            if let Some((entry, placement)) = self.matching(boundary, external, self.effects) {
                let mut tile = entry.tile.clone();
                tile.bounds = tile.bounds + (placement.translation - entry.placement.translation);
                tiles.0.insert(boundary.opening, tile);
                self.clock += 1;
                if let Some(entry) = self.entries.get_mut(&(boundary.id, placement.phase)) {
                    entry.used = self.clock;
                }
                self.stats.hits += 1;
            }
        }
        tiles
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn set_budget(&mut self, bytes: usize) {
        self.budget = bytes;
        while self.stats.resident_bytes > bytes || (bytes == 0 && !self.entries.is_empty()) {
            if self.evict(u64::MAX).is_none() {
                break;
            }
        }
    }

    fn evict(&mut self, before: u64) -> Option<Tile> {
        let (&oldest, _) = self
            .entries
            .iter()
            .filter(|(_, e)| e.used < before)
            .min_by_key(|(_, e)| e.used)?;
        self.stats.evictions += 1;
        self.remove(oldest)
    }

    fn remove(&mut self, id: RasterKey) -> Option<Tile> {
        let old = self.entries.remove(&id)?;
        self.stats.resident_bytes -= old.tile.bytes();
        if let Some(backdrop) = old.backdrop {
            self.stats.resident_bytes -= backdrop.bytes();
        }
        self.stats.resident_layers -= 1;
        Some(old.tile)
    }

    // A changed surface may recycle its previous pixels only when reserve()
    // is going to return this exact canvas, never another eviction victim.
    pub(super) fn take_backdrop(
        &mut self,
        id: LayerId,
        placement: Placement,
        tile: &Tile,
    ) -> Option<SavedBackdrop> {
        let entry = self.entries.get_mut(&(id, placement.phase))?;
        if entry.used >= self.frame_start
            || entry.tile.size() != tile.size()
            || entry.tile.view.is_none()
            || entry.placement.scale != placement.scale
        {
            return None;
        }
        let saved = entry.backdrop.take()?;
        self.stats.resident_bytes -= saved.bytes();
        Some(saved)
    }

    pub(super) fn keep_backdrop(
        &mut self,
        id: LayerId,
        placement: Placement,
        saved: SavedBackdrop,
    ) {
        if let Some(entry) = self.entries.get_mut(&(id, placement.phase)) {
            self.stats.resident_bytes += saved.bytes();
            entry.backdrop = Some(saved);
        }
    }

    pub(super) fn reserve(&mut self, id: LayerId, placement: Placement, tile: &mut Tile) -> bool {
        let key = (id, placement.phase);
        let bytes = tile.bytes();
        if bytes > self.budget || self.budget == 0 {
            return false;
        }
        if self
            .entries
            .get(&key)
            .is_some_and(|entry| entry.used >= self.frame_start)
        {
            return false;
        }
        // Previously submitted commands execute in queue order. Reuse storage,
        // never its old pixels, and never overwrite a tile pinned by this frame.
        let surface = tile.mode == RasterMode::Surface;
        let mut recycle = |old: Tile| {
            if tile.view.is_none() && old.size() == tile.size() {
                tile.view = old.view;
            }
        };
        if let Some(old) = self.remove(key) {
            recycle(old);
        } else if surface {
            // Keep repeated half- and quarter-pixel steps hot without retaining
            // an unbounded number of phases for tiny panels moving freely.
            let phases = self.entries.iter().filter(|((layer, _), _)| *layer == id);
            if phases.clone().count() >= 4 {
                let Some((&oldest, _)) = phases
                    .filter(|(_, e)| e.used < self.frame_start)
                    .min_by_key(|(_, e)| e.used)
                else {
                    return false;
                };
                if let Some(old) = self.remove(oldest) {
                    recycle(old);
                    self.stats.evictions += 1;
                }
            }
        }
        while self.stats.resident_bytes > self.budget - bytes {
            let Some(old) = self.evict(self.frame_start) else {
                return false;
            };
            recycle(old);
        }
        true
    }

    pub(super) fn store(
        &mut self,
        boundary: &EncodedLayerBoundary,
        placement: Placement,
        tile: Tile,
        external: Vec<(ExternalTextureId, Option<u64>)>,
    ) {
        self.clock += 1;
        self.stats.resident_bytes += tile.bytes();
        self.stats.resident_layers += 1;
        self.stats.misses += 1;
        self.entries.insert(
            (boundary.id, placement.phase),
            Entry {
                revision: boundary.subtree_revision,
                placement,
                external,
                tile,
                backdrop: None,
                used: self.clock,
            },
        );
    }
}

#[derive(Default)]
pub(super) struct Tiles(
    pub(super) HashMap<usize, Tile>,
    Option<std::ops::Range<usize>>,
);

pub(super) enum Item<'a> {
    Operation(EncodedOperation<'a>),
    Cached(&'a Tile, &'a EncodedLayerBoundary),
}

impl Tiles {
    // Split only flat, local surface draws at a filter boundary. The second
    // segment loads the existing attachment instead of clearing it.
    pub(super) fn surface_draws(range: std::ops::Range<usize>) -> Self {
        Self(HashMap::new(), Some(range))
    }

    pub(super) fn first_draw(&self) -> usize {
        self.1.as_ref().map_or(0, |range| range.start)
    }

    pub(super) fn items<'a>(
        &'a self,
        scene: &'a EncodedScene,
        start: usize,
    ) -> impl Iterator<Item = Item<'a>> {
        let end = self.1.as_ref().map_or(scene.nodes.len(), |range| range.end);
        let mut ops = scene.operations().take(end).enumerate().skip(start);
        std::iter::from_fn(move || {
            let (i, op) = ops.next()?;
            if matches!(op, EncodedOperation::BeginLayer { .. })
                && let Some(boundary) = scene.repaint_boundary_at(i)
            {
                if let Some(tile) = self.0.get(&i) {
                    ops.nth(boundary.closing - i - 1);
                    return Some(Item::Cached(tile, boundary));
                }
                // A lone image in a source-over group already carries its
                // exact transform and clips. Sample the original directly if
                // fractional placement or the cache budget prevents reuse.
                if scene.has_blurs()
                    && let Some(offset) = single_image(scene, boundary)
                {
                    let (_, draw) = ops.nth(offset)?;
                    ops.nth(boundary.closing - i - offset - 2);
                    return Some(Item::Operation(draw));
                }
            }
            Some(Item::Operation(op))
        })
    }
}

fn single_image(scene: &EncodedScene, boundary: &EncodedLayerBoundary) -> Option<usize> {
    let mut image = None;
    for (offset, node) in scene.nodes[boundary.opening + 1..boundary.closing]
        .iter()
        .enumerate()
    {
        match node {
            EncodedNode::Draw {
                primitive: Primitive::Image(..),
                ..
            } if image.is_none() => image = Some(offset),
            EncodedNode::Draw {
                primitive: Primitive::Fill(_, _, Brush::Solid(color)),
                ..
            } if color.to_srgb()[3] == 0. => {}
            _ => return None,
        }
    }
    image
}
