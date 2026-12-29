//! Canvas submission and asynchronous readback of the same final conversion
//! into a copyable target. All expected pixels come from the native CPU fixture.

use super::{
    WebRenderer,
    events::Scopes,
    fixtures::{self, SIZE},
};
use crate::{Error, device, vector};
use oxiview_scene::{NodeId, Scene};
use serde_json::{Value, json};
use wasm_bindgen_futures::JsFuture;

const ROW: u32 = SIZE.width * 4;
const EMPTY: [u8; 4] = [0; 4];
const BORDER: [u8; 4] = [248, 83, 36, 255];
const FILL: [u8; 4] = [36, 146, 228, 160];

type Sample = (usize, usize, [u8; 4]);

/// Exercises the production SDF and Vello pipelines on the named browser canvas.
/// The caller supplies the OxiviewColorFixture font for the bitmap and color glyphs.
/// Returns a JSON record of canvas submissions and straight sRGB RGBA8 samples.
///
/// # Errors
/// Reports presentation, device and asynchronous validation errors, changed
/// renderer selection, failed bitmap reuse or a difference from the CPU samples.
pub async fn scene_probe(canvas_id: &str, font: &[u8]) -> Result<String, Error> {
    let mut renderer = WebRenderer::new(canvas_id, 1).await?;
    renderer.resize(SIZE)?;
    let bitmap = fixtures::bitmap(font)?;
    let mut samples = Vec::new();
    let mut max_error = 0;
    let mut last_uploads = None;
    for index in 0..4 {
        let (scene, root) = match index {
            0 => fixtures::sdf(0.)?,
            1 => fixtures::sdf(28.)?,
            2 => fixtures::vello(0., &bitmap, font)?,
            _ => fixtures::vello(10., &bitmap, font)?,
        };
        let scopes = Scopes::begin(&renderer.gpu.device);
        let frame = submit(&mut renderer, &scene, root, index >= 2);
        scopes.finish().await?;
        let data = map_pixels(frame?).await?;
        renderer.check()?;
        let bgra = renderer.config.format == wgpu::TextureFormat::Bgra8Unorm;
        let (error, pixels) = compare(index, &data, bgra)?;
        samples.push(pixels);
        max_error = max_error.max(error);
        if index >= 2 {
            let atlas = &renderer
                .gpu
                .vector
                .as_ref()
                .ok_or_else(|| invalid("Vello was not selected"))?
                .atlas;
            if !atlas.contains_bitmap(&bitmap)
                || last_uploads.is_some_and(|prev| atlas.counters.uploads != prev)
            {
                return Err(invalid("embedded bitmap was not reused"));
            }
            last_uploads = Some(atlas.counters.uploads);
        }
    }
    Ok(json!({
        "sdf":true,"vello":true,"frames":4,"atlasReuse":true,
        "maxChannelError":max_error,"samples":samples,"errors":[],
        "format":format!("{:?}",renderer.config.format).to_ascii_lowercase(),
        "width":SIZE.width,"height":SIZE.height,
    })
    .to_string())
}

// The browser surface exposes only RENDER_ATTACHMENT. A second destination
// carries the same unorm format and premultiplied output for copy-to-buffer.
fn submit(
    renderer: &mut WebRenderer,
    scene: &Scene,
    root: NodeId,
    expect_vello: bool,
) -> Result<wgpu::Buffer, Error> {
    if !renderer.draw(scene, root)? {
        return Err(Error::Surface("probe canvas did not submit".into()));
    }
    let gpu = &mut renderer.gpu;
    let encoded = gpu.encode_scene(scene, root)?;
    if vector::needs_vello(&encoded) != expect_vello || gpu.vector.is_some() != expect_vello {
        return Err(invalid("incorrect drawing path"));
    }
    let output = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("oxiview canvas probe"),
        size: device::extent(SIZE),
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: renderer.config.format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    gpu.render_scene(&encoded, SIZE, Some(&output), false)?;
    let readback = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("oxiview probe readback"),
        size: u64::from(ROW * SIZE.height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        output.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(ROW),
                rows_per_image: None,
            },
        },
        device::extent(SIZE),
    );
    gpu.queue.submit([encoder.finish()]);
    Ok(readback)
}

async fn map_pixels(buffer: wgpu::Buffer) -> Result<Vec<u8>, Error> {
    let ready = js_sys::Promise::new(&mut |resolve, reject| {
        buffer.map_async(wgpu::MapMode::Read, .., move |result| {
            let callback = if result.is_ok() { resolve } else { reject };
            let _ = callback.call0(&wasm_bindgen::JsValue::UNDEFINED);
        });
    });
    JsFuture::from(ready)
        .await
        .map_err(|_| invalid("GPU probe mapping failed"))?;
    let pixels = buffer
        .get_mapped_range(..)
        .map_err(|e| invalid(&e.to_string()))?
        .to_vec();
    buffer.unmap();
    Ok(pixels)
}

fn reference(frame: u8) -> Vec<Sample> {
    if frame < 2 {
        return vec![
            (6, 48, EMPTY),
            (13, 17, EMPTY),
            (48, 48, FILL),
            (14, 48, if frame == 0 { BORDER } else { EMPTY }),
            (42, 48, if frame == 0 { FILL } else { BORDER }),
            (88, 48, if frame == 0 { EMPTY } else { FILL }),
        ];
    }
    vec![
        (12, 28, EMPTY),
        (116, 82, EMPTY),
        (30, 28, [252, 182, 38, 255]),
        (41, 28, [188, 152, 174, 255]),
        (42, 48, [33, 189, 163, 255]),
        (42, 69, [27, 214, 109, 174]),
        (82, 32, [190, 73, 32, 255]),
        (81, 60, [240, 40, 180, 255]),
        (
            60,
            28,
            if frame == 2 {
                EMPTY
            } else {
                [42, 112, 235, 255]
            },
        ),
    ]
}

fn compare(frame: u8, data: &[u8], bgra: bool) -> Result<(u8, Value), Error> {
    let mut pixels = Vec::new();
    let mut max_error = 0;
    for (x, y, expected) in reference(frame) {
        let index = 4 * (y * SIZE.width as usize + x);
        let &[r, g, b, a] = data
            .as_chunks::<4>()
            .0
            .get(index / 4)
            .ok_or_else(|| invalid("short GPU readback"))?;
        let [r, b] = if bgra { [b, r] } else { [r, b] };
        let pixel = [
            crate::straight(r, a),
            crate::straight(g, a),
            crate::straight(b, a),
            a,
        ];
        let error = pixel
            .iter()
            .zip(expected)
            .map(|(x, y)| x.abs_diff(y))
            .max()
            .unwrap_or_default();
        if error > 4 || (expected == EMPTY && [r, g, b, a] != EMPTY) {
            return Err(invalid(&format!(
                "frame {frame} sample {x},{y} expected {expected:?}, observed {pixel:?}"
            )));
        }
        max_error = max_error.max(error);
        pixels.push(json!({"x":x,"y":y,"expected":expected,"actual":pixel}));
    }
    Ok((max_error, Value::Array(pixels)))
}

fn invalid(message: &str) -> Error {
    Error::SceneEncoding(message.into())
}
