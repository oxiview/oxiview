//! Packs small images in a device-owned atlas and retains large standalone textures.

use crate::{Error, PixelSize, RgbaImage};
use guillotiere::{AllocId, AtlasAllocator, size2};
use half::f16;
use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
    sync::OnceLock,
};
use vello_gpu::{ImageSource, RectU16, TextureBindings, TextureId, TextureRegion};

const SIDE: u16 = 1024;
const MAX_ENTRIES: usize = 4096;
const ATLAS_ID: TextureId = TextureId(0);
const LARGE_IMAGE_BUDGET: usize = 64 << 20;
const MAX_LARGE_IMAGES: usize = 64;

/// Device-local activity for immutable images that exceed the atlas dimensions
/// or available space. Shared by all windows and offscreen targets. Resets on device replacement.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct LargeImageCacheStats {
    /// Standalone uploads, including those that exceeded the residency budget.
    pub uploads: u64,
    /// Bindings served from retained textures, counted once per encoding batch.
    pub hits: u64,
    /// Textures retired to free capacity or moved into the atlas.
    pub evictions: u64,
    /// Currently retained standalone textures, at most 64.
    pub resident_images: usize,
    /// Resident sRGB RGBA8 and linear RGBA16F texel bytes, at most 64 MiB.
    pub resident_bytes: usize,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) enum Key {
    Image(usize, u32, u32),
    Solid([u32; 4]),
}

pub(crate) enum Source<'a> {
    Image(&'a RgbaImage),
    Solid([f32; 4]),
}

impl Source<'_> {
    pub(crate) fn key(&self) -> Key {
        match self {
            Self::Image(image) => Key::Image(
                image.pixels().as_ptr().addr(),
                image.width(),
                image.height(),
            ),
            Self::Solid(color) => Key::Solid(color.map(f32::to_bits)),
        }
    }

    fn size(&self) -> PixelSize {
        match self {
            Self::Image(image) => PixelSize {
                width: image.width(),
                height: image.height(),
            },
            Self::Solid(_) => PixelSize {
                width: 1,
                height: 1,
            },
        }
    }

    fn standalone(&self) -> (wgpu::TextureFormat, Cow<'_, [u8]>) {
        if let Self::Image(image) = self
            && image.is_opaque()
        {
            // The sampler decodes sRGB before interpolation. Only opaque
            // sources already have the required premultiplied RGB channels.
            return (
                wgpu::TextureFormat::Rgba8UnormSrgb,
                Cow::Borrowed(image.pixels()),
            );
        }
        (wgpu::TextureFormat::Rgba16Float, Cow::Owned(self.pixels()))
    }

    fn pixels(&self) -> Vec<u8> {
        let premul = |[r, g, b, a]: [f32; 4]| {
            [r * a, g * a, b * a, a].map(|value| f16::from_f32(value).to_le_bytes())
        };
        match self {
            Self::Image(image) => {
                let (pixels, _) = image.pixels().as_chunks::<4>();
                let linear = srgb_to_linear();
                // Opaque photos can use pre-rounded channels. A translucent
                // pixel must be premultiplied at full precision before packing.
                static OPAQUE: OnceLock<[[u8; 2]; 256]> = OnceLock::new();
                let opaque = OPAQUE.get_or_init(|| linear.map(|v| f16::from_f32(v).to_le_bytes()));
                let texels: Vec<_> = pixels
                    .iter()
                    .map(|&[r, g, b, a]| {
                        if a == u8::MAX {
                            let [r, g, b] = [r, g, b].map(|channel| opaque[usize::from(channel)]);
                            [r, g, b, f16::ONE.to_le_bytes()]
                        } else {
                            let [r, g, b] = [r, g, b].map(|channel| linear[usize::from(channel)]);
                            premul([r, g, b, f32::from(a) / 255.0])
                        }
                    })
                    .collect();
                texels.into_flattened().into_flattened()
            }
            Self::Solid(rgba) => premul(*rgba).into_iter().flatten().collect(),
        }
    }
}

fn srgb_to_linear() -> &'static [f32; 256] {
    static CHANNELS: OnceLock<[f32; 256]> = OnceLock::new();
    CHANNELS.get_or_init(|| {
        std::array::from_fn(|channel| {
            let encoded = channel as f32 / 255.0;
            oxiview_base::Color::from_srgb([encoded, 0.0, 0.0, 1.0]).to_linear()[0]
        })
    })
}

struct Entry {
    alloc: AllocId,
    region: RectU16,
    last_used: u64,
    // A live allocation keeps the pixel pointer in Key::Image unique.
    _image: Option<RgbaImage>,
}

#[derive(Default, Debug, Clone, Copy)]
pub(crate) struct Counters {
    pub(crate) hits: u64,
    pub(crate) uploads: u64,
    pub(crate) evictions: u64,
    pub(crate) overflow_uploads: u64,
}

/// Each generation owns its own textures. Small images that cannot be packed
/// alongside pinned entries share the standalone cache with oversized images.
pub(crate) struct Atlas {
    texture: wgpu::Texture,
    allocator: AtlasAllocator,
    entries: HashMap<Key, Entry>,
    large: LargeImages,
    clock: u64,
    pub(crate) counters: Counters,
}

pub(crate) struct Frame {
    pub(crate) bindings: TextureBindings,
    overflow: HashMap<Key, TextureId>,
    #[cfg(not(target_arch = "wasm32"))]
    external: HashMap<oxiview_base::ExternalTextureId, Option<BoundTexture>>,
    next_id: u64,
    required: HashSet<Key>,
    victims: Option<Vec<Key>>,
}

#[cfg(not(target_arch = "wasm32"))]
struct BoundTexture {
    id: TextureId,
    size: PixelSize,
    encoding: oxiview_base::TextureEncoding,
}

impl Frame {
    pub(crate) fn bind_view(&mut self, view: wgpu::TextureView) -> TextureId {
        bind(&mut self.bindings, &mut self.next_id, view)
    }

    fn bind_standalone(&mut self, key: Key, view: wgpu::TextureView) -> ImageSource {
        let id = self.bind_view(view);
        self.overflow.insert(key, id);
        ImageSource::external_texture(id, TextureRegion::Full, true)
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) fn external(
        &mut self,
        registry: &crate::external::Registry,
        external: &oxiview_scene::ExternalTexture,
    ) -> Option<(TextureId, PixelSize)> {
        let (view, size) = registry.binding(external)?;
        Some((self.bind_view(view), size))
    }

    /// Resolve once across all painter-order batches. Promoting twice could
    /// recycle a still-referenced front slot before this submission is queued.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn external(
        &mut self,
        registry: &crate::external::Registry,
        external: &oxiview_scene::ExternalTexture,
    ) -> Option<(TextureId, PixelSize)> {
        let binding = self
            .external
            .entry(external.id)
            .or_insert_with(|| {
                let sample = registry.promote(external.id)?;
                let id = bind(&mut self.bindings, &mut self.next_id, sample.view);
                Some(BoundTexture {
                    id,
                    size: sample.texture.size(),
                    encoding: sample.encoding,
                })
            })
            .as_ref()?;
        (binding.encoding == external.encoding).then_some((binding.id, binding.size))
    }
}

fn bind(bindings: &mut TextureBindings, next_id: &mut u64, view: wgpu::TextureView) -> TextureId {
    let id = TextureId(*next_id);
    *next_id += 1;
    bindings.insert(id, view);
    id
}

impl Atlas {
    pub(crate) fn new(device: &wgpu::Device) -> Self {
        let edge = i32::from(SIDE);
        Self {
            texture: texture(
                device,
                u32::from(SIDE),
                u32::from(SIDE),
                "oxiview glyph and image atlas",
                wgpu::TextureFormat::Rgba16Float,
            ),
            allocator: AtlasAllocator::new(size2(edge, edge)),
            entries: HashMap::new(),
            large: LargeImages::new(LARGE_IMAGE_BUDGET),
            clock: 0,
            counters: Counters::default(),
        }
    }

    pub(crate) fn frame(&self, required: HashSet<Key>) -> Frame {
        let mut bindings = TextureBindings::new();
        bindings.insert(ATLAS_ID, self.texture.create_view(&Default::default()));
        Frame {
            bindings,
            overflow: HashMap::new(),
            next_id: 1,
            #[cfg(not(target_arch = "wasm32"))]
            external: HashMap::new(),
            required,
            victims: None,
        }
    }

    pub(crate) fn resident_count(&self) -> usize {
        self.entries.len()
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) fn contains_bitmap(&self, image: &RgbaImage) -> bool {
        self.entries.contains_key(&Source::Image(image).key())
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) fn texture_bytes(&self) -> usize {
        usize::from(SIDE) * usize::from(SIDE) * 8
    }

    pub(crate) fn large_image_cache_stats(&self) -> LargeImageCacheStats {
        self.large.stats
    }

    fn allocate(
        &mut self,
        key: Key,
        size: PixelSize,
        frame: &mut Frame,
    ) -> Option<guillotiere::Allocation> {
        if size.width > u32::from(SIDE) || size.height > u32::from(SIDE) {
            return None;
        }
        let dimensions = size2(size.width as i32, size.height as i32);
        if self.entries.len() < MAX_ENTRIES
            && let Some(allocation) = self.allocator.allocate(dimensions)
        {
            return Some(allocation);
        }
        // One fragmented page used to trigger a full map scan for *every*
        // glyph displaced by a thumbnail. Rank cold entries once per batch.
        let victims = frame.victims.get_or_insert_with(|| {
            let mut cold: Vec<_> = self
                .entries
                .iter()
                .filter(|(k, _)| !frame.required.contains(k))
                .map(|(&k, entry)| (entry.last_used, k))
                .collect();
            cold.sort_unstable_by_key(|(clock, _)| std::cmp::Reverse(*clock));
            cold.into_iter().map(|(_, k)| k).collect()
        });
        // A standalone texture already available for this draw is preferable
        // to repeatedly displacing glyphs from a partially pinned page.
        if self.large.entries.contains_key(&key) && victims.len() < self.entries.len() {
            return None;
        }
        // Stop before one image can empty a fragmented glyph page. Standalone
        // residency handles requests that still do not fit after a short search.
        for _ in 0..8 {
            let victim = loop {
                let k = victims.pop()?;
                if !frame.required.contains(&k) {
                    break k;
                }
            };
            let entry = self.entries.remove(&victim)?;
            self.allocator.deallocate(entry.alloc);
            self.counters.evictions += 1;
            if let Some(allocation) = self.allocator.allocate(dimensions) {
                return Some(allocation);
            }
        }
        None
    }

    pub(crate) fn image(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        frame: &mut Frame,
        source: Source<'_>,
    ) -> Result<ImageSource, Error> {
        self.clock = self.clock.saturating_add(1);
        let key = source.key();
        frame.required.insert(key);
        if let Some(entry) = self.entries.get_mut(&key) {
            entry.last_used = self.clock;
            self.counters.hits += 1;
            return Ok(atlas_region(entry.region));
        }
        if let Some(id) = frame.overflow.get(&key) {
            return Ok(ImageSource::external_texture(
                *id,
                TextureRegion::Full,
                true,
            ));
        }
        let size = source.size();
        if size.width == 0 || size.height == 0 {
            return Err(Error::SceneEncoding("empty image source".into()));
        }
        if let Some(allocation) = self.allocate(key, size, frame) {
            let bounds = allocation.rectangle;
            let region = RectU16::new(
                bounds.min.x as u16,
                bounds.min.y as u16,
                bounds.max.x as u16,
                bounds.max.y as u16,
            );
            upload(
                queue,
                &self.texture,
                u32::from(region.x0),
                u32::from(region.y0),
                size,
                &source.pixels(),
            );
            let image = match source {
                Source::Image(image) => {
                    self.large.remove(key);
                    Some(image.clone())
                }
                Source::Solid(_) => None,
            };
            self.entries.insert(
                key,
                Entry {
                    alloc: allocation.id,
                    region,
                    last_used: self.clock,
                    _image: image,
                },
            );
            self.counters.uploads += 1;
            return Ok(atlas_region(region));
        }
        if let Some(view) = self.large.lookup(key, self.clock) {
            return Ok(frame.bind_standalone(key, view));
        }
        let limit = device
            .limits()
            .max_texture_dimension_2d
            .min(u32::from(u16::MAX));
        if size.width > limit || size.height > limit {
            return Err(Error::InvalidSize(size));
        }
        let (format, bytes) = source.standalone();
        let texture = texture(
            device,
            size.width,
            size.height,
            "oxiview standalone image",
            format,
        );
        upload(queue, &texture, 0, 0, size, &bytes);
        let view = texture.create_view(&Default::default());
        self.counters.overflow_uploads += 1;
        if let Source::Image(image) = source {
            self.large
                .store(key, image, &view, self.clock, &frame.required);
        }
        Ok(frame.bind_standalone(key, view))
    }
}

struct LargeImage {
    // Hold the immutable backing allocation for as long as its pointer is a key.
    image: RgbaImage,
    view: wgpu::TextureView,
    last_used: u64,
}

struct LargeImages {
    budget: usize,
    entries: HashMap<Key, LargeImage>,
    stats: LargeImageCacheStats,
}

impl LargeImages {
    fn new(budget: usize) -> Self {
        Self {
            budget,
            entries: HashMap::new(),
            stats: LargeImageCacheStats::default(),
        }
    }

    fn lookup(&mut self, key: Key, clock: u64) -> Option<wgpu::TextureView> {
        let entry = self.entries.get_mut(&key)?;
        entry.last_used = clock;
        self.stats.hits += 1;
        Some(entry.view.clone())
    }

    fn remove(&mut self, key: Key) {
        if let Some(entry) = self.entries.remove(&key) {
            self.stats.resident_bytes -= standalone_bytes(&entry.image);
            self.stats.resident_images -= 1;
            self.stats.evictions += 1;
        }
    }

    fn store(
        &mut self,
        key: Key,
        image: &RgbaImage,
        view: &wgpu::TextureView,
        clock: u64,
        required: &HashSet<Key>,
    ) {
        self.stats.uploads += 1;
        let bytes = standalone_bytes(image);
        if bytes > self.budget {
            return;
        }
        while self.entries.len() >= MAX_LARGE_IMAGES
            || self.stats.resident_bytes > self.budget - bytes
        {
            let victim = self
                .entries
                .iter()
                .filter(|(key, _)| !required.contains(key))
                .min_by_key(|(_, entry)| entry.last_used)
                .map(|(&key, _)| key);
            let Some(key) = victim else {
                return;
            };
            self.remove(key);
        }
        self.entries.insert(
            key,
            LargeImage {
                image: image.clone(),
                view: view.clone(),
                last_used: clock,
            },
        );
        self.stats.resident_images += 1;
        self.stats.resident_bytes += bytes;
    }
}

fn standalone_bytes(image: &RgbaImage) -> usize {
    image
        .pixels()
        .len()
        .saturating_mul(if image.is_opaque() { 1 } else { 2 })
}

fn atlas_region(region: RectU16) -> ImageSource {
    ImageSource::external_texture(ATLAS_ID, TextureRegion::Rect(region), true)
}

fn texture(
    device: &wgpu::Device,
    width: u32,
    height: u32,
    label: &'static str,
    format: wgpu::TextureFormat,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    })
}

fn upload(
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
    x: u32,
    y: u32,
    size: PixelSize,
    data: &[u8],
) {
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d { x, y, z: 0 },
            aspect: wgpu::TextureAspect::All,
        },
        data,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(
                size.width
                    * if texture.format() == wgpu::TextureFormat::Rgba8UnormSrgb {
                        4
                    } else {
                        8
                    },
            ),
            rows_per_image: None,
        },
        wgpu::Extent3d {
            width: size.width,
            height: size.height,
            depth_or_array_layers: 1,
        },
    );
}

#[cfg(test)]
mod tests;
