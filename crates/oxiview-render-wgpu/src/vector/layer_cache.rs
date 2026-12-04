//! Device-local residency, placement validation, and painter-order cache substitutions.

use crate::{PixelSize, external::Registry};
use oxiview_scene::{
    EncodedLayerBoundary, EncodedOperation, EncodedScene, ExternalTextureId, LayerId,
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
    entries: HashMap<LayerId, Entry>,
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

struct Entry {
    revision: u64,
    placement: Placement,
    external: Vec<(ExternalTextureId, Option<u64>)>,
    tile: Tile,
    used: u64,
}

#[derive(Clone, Copy)]
pub(super) struct Placement {
    scale: [f64; 2],
    translation: kurbo::Vec2,
}

impl Placement {
    pub(super) fn new(boundary: &EncodedLayerBoundary) -> Option<Self> {
        let [a, b, c, d, x, y] = boundary.transform.coefficients();
        let aligned = |n: f64| n.is_finite() && (n - n.round()).abs() <= 1e-4;
        (a.is_finite()
            && d.is_finite()
            && a > 0.
            && d > 0.
            && b == 0.
            && c == 0.
            && aligned(x)
            && aligned(y))
        .then(|| Self {
            scale: [a, d],
            translation: (x.round(), y.round()).into(),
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
}

impl RasterMode {
    pub(super) fn new(boundary: &EncodedLayerBoundary, effects: bool) -> Self {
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
    fn bytes(&self) -> usize {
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
        let entry = self.entries.get(&boundary.id)?;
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
        self.effects = input.has_blurs();
        self.frame_start = self.clock + 1;
        let mut tiles = Tiles::default();
        for boundary in input.repaint_boundaries() {
            if let Some((entry, placement)) = self.matching(boundary, external, self.effects) {
                let mut tile = entry.tile.clone();
                tile.bounds = tile.bounds + (placement.translation - entry.placement.translation);
                tiles.0.insert(boundary.opening, tile);
                self.clock += 1;
                if let Some(entry) = self.entries.get_mut(&boundary.id) {
                    entry.used = self.clock;
                }
                self.stats.hits += 1;
            }
        }
        tiles
    }

    pub(crate) fn set_budget(&mut self, bytes: usize) {
        self.budget = bytes;
        while self.stats.resident_bytes > bytes || (bytes == 0 && !self.entries.is_empty()) {
            if !self.evict(u64::MAX) {
                break;
            }
        }
    }

    fn evict(&mut self, before: u64) -> bool {
        let Some((&oldest, _)) = self
            .entries
            .iter()
            .filter(|(_, e)| e.used < before)
            .min_by_key(|(_, e)| e.used)
        else {
            return false;
        };
        self.remove(oldest);
        self.stats.evictions += 1;
        true
    }

    fn remove(&mut self, id: LayerId) {
        if let Some(old) = self.entries.remove(&id) {
            self.stats.resident_bytes -= old.tile.bytes();
            self.stats.resident_layers -= 1;
        }
    }

    pub(super) fn reserve(&mut self, id: LayerId, bytes: usize) -> bool {
        if bytes > self.budget || self.budget == 0 {
            return false;
        }
        if self
            .entries
            .get(&id)
            .is_some_and(|entry| entry.used >= self.frame_start)
        {
            return false;
        }
        self.remove(id);
        while self.stats.resident_bytes > self.budget - bytes {
            if !self.evict(self.frame_start) {
                return false;
            }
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
            boundary.id,
            Entry {
                revision: boundary.subtree_revision,
                placement,
                external,
                tile,
                used: self.clock,
            },
        );
    }
}

#[derive(Default)]
pub(super) struct Tiles(pub(super) HashMap<usize, Tile>);

pub(super) enum Item<'a> {
    Operation(EncodedOperation<'a>),
    Cached(&'a Tile, &'a EncodedLayerBoundary),
}

impl Tiles {
    pub(super) fn items<'a>(
        &'a self,
        scene: &'a EncodedScene,
        start: usize,
    ) -> impl Iterator<Item = Item<'a>> {
        let mut ops = scene.operations().enumerate().skip(start);
        std::iter::from_fn(move || {
            let (i, op) = ops.next()?;
            if let Some(tile) = self.0.get(&i)
                && let Some(boundary) = scene.repaint_boundary_at(i)
            {
                ops.nth(boundary.closing - i - 1);
                Some(Item::Cached(tile, boundary))
            } else {
                Some(Item::Operation(op))
            }
        })
    }
}
