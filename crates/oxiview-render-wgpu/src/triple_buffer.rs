//! Cross-thread publication with one writable, one ready, and one pinned front texture.

use crate::{
    GpuContext, GpuError, GpuTexture, PixelSize,
    external::{FrameSource, Sample, register},
};
use oxiview_base::{ExternalTextureId, RgbaImage, TextureEncoding};
use oxiview_scene::ExternalTexture;
use std::sync::{Arc, Mutex, Weak};

/// Creates a single-writer stream of premultiplied GPU frames.
pub struct TextureTripleBuffer;

/// Exclusive writer. Submit GPU writes on the shared queue before publishing.
/// Access to the back texture ends at publication. Never submit later writes
/// through a retained raw handle to a published slot.
pub struct TextureProducer {
    back: Sample,
    consumer: TextureConsumer,
}

/// Cloneable subscription to the latest complete frame of a texture stream.
#[derive(Clone)]
pub struct TextureConsumer {
    id: ExternalTextureId,
    encoding: TextureEncoding,
    stream: Arc<Mutex<Stream>>,
}

type Notify = dyn Fn() + Send + Sync;

/// Keeps one window's publication notification active until dropped.
#[must_use]
pub struct TextureSubscription {
    _notify: Arc<Notify>,
}

enum Publication {
    Empty,
    Ready,
    Front,
}

pub(crate) struct Stream {
    ready: Sample,
    front: Sample,
    publication: Publication,
    sequence: u64,
    revision: u64,
    fallback: Option<RgbaImage>,
    listeners: Arc<[Weak<Notify>]>,
}

impl TextureTripleBuffer {
    /// Allocates three physical-pixel textures on the held generation. sRGB uses
    /// RGBA8 sRGB and linear uses RGBA16 float. Both carry premultiplied alpha.
    ///
    /// # Errors
    /// Returns a device, extent or texture allocation error.
    pub fn create(
        ctx: &GpuContext,
        size: PixelSize,
        encoding: TextureEncoding,
    ) -> Result<(TextureProducer, TextureConsumer), GpuError> {
        let [back, ready, front] = slots(ctx, size, encoding)?;
        let stream = Arc::new(Mutex::new(Stream {
            ready,
            front,
            publication: Publication::Empty,
            sequence: 0,
            revision: crate::external::next_revision(),
            fallback: None,
            listeners: Arc::default(),
        }));
        let id = ExternalTextureId::allocate();
        register(ctx, id, FrameSource::Stream(Arc::downgrade(&stream)))?;
        let consumer = TextureConsumer {
            id,
            encoding,
            stream,
        };
        Ok((
            TextureProducer {
                back,
                consumer: consumer.clone(),
            },
            consumer,
        ))
    }
}

impl TextureProducer {
    /// Borrows the writable texture in physical pixels until the next publish.
    ///
    /// # Errors
    /// Returns a device loss or stale-generation error for obsolete storage.
    pub fn back_texture(&self, ctx: &GpuContext) -> Result<&GpuTexture, GpuError> {
        if !ctx.is_current() {
            return Err(GpuError::DeviceLost);
        }
        let texture = &self.back.texture;
        if texture.generation() != ctx.generation() {
            return Err(GpuError::StaleGeneration {
                texture_generation: texture.generation(),
                current_generation: ctx.generation(),
            });
        }
        Ok(texture)
    }

    /// Publishes the back slot and preserves the last supplied CPU fallback.
    ///
    /// # Errors
    /// Returns a device loss or generation error if the slot is obsolete.
    pub fn publish(&mut self, ctx: &GpuContext) -> Result<(), GpuError> {
        self.complete(ctx, None)
    }

    /// Publishes GPU content and its matching straight-sRGB CPU fallback together.
    ///
    /// # Errors
    /// Returns a device loss, invalid fallback size or generation error.
    pub fn publish_with_fallback(
        &mut self,
        ctx: &GpuContext,
        fallback: RgbaImage,
    ) -> Result<(), GpuError> {
        if fallback.width() == 0 || fallback.height() == 0 {
            return Err(GpuError::InvalidTextureSize(PixelSize {
                width: fallback.width(),
                height: fallback.height(),
            }));
        }
        self.complete(ctx, Some(fallback))
    }

    fn complete(&mut self, ctx: &GpuContext, fallback: Option<RgbaImage>) -> Result<(), GpuError> {
        self.back_texture(ctx)?;
        let listeners = {
            let mut stream = self
                .consumer
                .stream
                .lock()
                .map_err(|_| GpuError::DeviceLost)?;
            std::mem::swap(&mut self.back, &mut stream.ready);
            stream.publication = Publication::Ready;
            stream.sequence = stream.sequence.wrapping_add(1);
            stream.revision = crate::external::next_revision();
            if fallback.is_some() {
                stream.fallback = fallback;
            }
            Arc::clone(&stream.listeners)
        };
        for notify in listeners.iter().filter_map(Weak::upgrade) {
            notify();
        }
        Ok(())
    }

    /// Replaces all slots after device loss. The last CPU fallback remains
    /// available until the first complete frame of the replacement generation.
    ///
    /// # Errors
    /// Returns a device or allocation error before publishing replacement storage.
    pub fn recreate(&mut self, ctx: &GpuContext) -> Result<(), GpuError> {
        let [back, ready, front] = slots(ctx, self.back.texture.size(), self.consumer.encoding)?;
        register(
            ctx,
            self.consumer.id,
            FrameSource::Stream(Arc::downgrade(&self.consumer.stream)),
        )?;
        let mut stream = self
            .consumer
            .stream
            .lock()
            .map_err(|_| GpuError::DeviceLost)?;
        stream.ready = ready;
        stream.front = front;
        stream.publication = Publication::Empty;
        stream.revision = crate::external::next_revision();
        self.back = back;
        Ok(())
    }
}

impl TextureConsumer {
    /// Returns the publication sequence and Scene description with the latest CPU fallback.
    pub fn latest(&self) -> (u64, ExternalTexture) {
        let stream = self.stream.lock().unwrap_or_else(|e| e.into_inner());
        (
            stream.sequence,
            ExternalTexture {
                id: self.id,
                encoding: self.encoding,
                fallback: stream.fallback.clone(),
            },
        )
    }

    /// Registers a short, nonblocking wake callback invoked on the producer thread.
    pub fn on_publish(&self, notify: impl Fn() + Send + Sync + 'static) -> TextureSubscription {
        let notify: Arc<Notify> = Arc::new(notify);
        let mut stream = self.stream.lock().unwrap_or_else(|e| e.into_inner());
        stream.listeners = stream
            .listeners
            .iter()
            .filter(|weak| weak.strong_count() != 0)
            .cloned()
            .chain([Arc::downgrade(&notify)])
            .collect();
        TextureSubscription { _notify: notify }
    }
}

impl Stream {
    pub(crate) fn promote(&mut self) -> crate::external::Publication {
        let sample = match self.publication {
            Publication::Empty => None,
            Publication::Ready => {
                std::mem::swap(&mut self.front, &mut self.ready);
                self.publication = Publication::Front;
                Some(self.front.clone())
            }
            Publication::Front => Some(self.front.clone()),
        };
        crate::external::Publication {
            revision: self.revision,
            sample,
        }
    }
}

fn slots(
    ctx: &GpuContext,
    size: PixelSize,
    encoding: TextureEncoding,
) -> Result<[Sample; 3], GpuError> {
    let allocate = || Sample::allocate(ctx, size, encoding);
    Ok([allocate()?, allocate()?, allocate()?])
}
