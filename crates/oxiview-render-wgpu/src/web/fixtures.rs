//! The fixed W2 fixtures use logical coordinates at one physical pixel per point.
use crate::{Error, PixelSize, RgbaImage};
use oxiview_base::{
    Affine, BezierPath, Color, CornerRadii, Glyph, GlyphFont, GlyphKind, PathCommand, Point, Rect,
};
use oxiview_scene::{Brush, Clip, ColorStop, FillRule, NodeId, NodeKind, Primitive, Scene};
use skrifa::{FontRef, MetadataProvider, bitmap::BitmapData, instance::Size};
use std::{io::Cursor, sync::Arc};

pub(super) const SIZE: PixelSize = PixelSize {
    width: 128,
    height: 96,
};
const FONT: &[u8] = include_bytes!("../../../oxiview-text/tests/fonts/OxiviewColorFixture.ttf");

fn invalid(e: impl std::fmt::Display) -> Error {
    Error::SceneEncoding(e.to_string())
}

fn add(scene: &mut Scene, parent: Option<NodeId>, kind: NodeKind) -> Result<NodeId, Error> {
    let index = scene.children(parent).map_err(invalid)?.len();
    scene.insert(parent, index, kind).map_err(invalid)
}

pub(super) fn sdf(shift: f64) -> Result<(Scene, NodeId), Error> {
    let mut scene = Scene::new();
    let root = add(
        &mut scene,
        None,
        NodeKind::Transform(Affine::new([1., 0., 0., 1., shift, 0.])),
    )?;
    add(
        &mut scene,
        Some(root),
        NodeKind::Draw(Primitive::Fill(
            Rect::new(12., 16., 84., 80.),
            CornerRadii::uniform(12.),
            Brush::Solid(Color::from_rgba8(36, 146, 228, 160)),
        )),
    )?;
    add(
        &mut scene,
        Some(root),
        NodeKind::Draw(Primitive::Stroke(
            Rect::new(14., 18., 82., 78.),
            CornerRadii::uniform(10.),
            4.,
            Brush::Solid(Color::from_rgba8(248, 83, 36, 255)),
        )),
    )?;
    Ok((scene, root))
}

pub(super) fn bitmap() -> Result<RgbaImage, Error> {
    let face = FontRef::new(FONT).map_err(invalid)?;
    let glyph = face
        .charmap()
        .map('B')
        .ok_or_else(|| invalid("missing B"))?;
    let strike = face
        .bitmap_strikes()
        .glyph_for_size(Size::new(16.), glyph)
        .ok_or_else(|| invalid("missing sbix strike"))?;
    let BitmapData::Png(data) = strike.data else {
        return Err(invalid("expected sbix PNG"));
    };
    let mut reader = png::Decoder::new(Cursor::new(data))
        .read_info()
        .map_err(invalid)?;
    let mut pixels = vec![0; 4 * 4 * 4];
    let info = reader.next_frame(&mut pixels).map_err(invalid)?;
    RgbaImage::new(
        PixelSize {
            width: info.width,
            height: info.height,
        },
        pixels,
    )
    .map_err(invalid)
}

pub(super) fn vello(shift: f64, bitmap: &RgbaImage) -> Result<(Scene, NodeId), Error> {
    let mut scene = Scene::new();
    let root = add(&mut scene, None, NodeKind::Transform(Affine::IDENTITY))?;
    let clip = add(
        &mut scene,
        Some(root),
        NodeKind::Clip(Clip::Rect(Rect::new(14., 12., 68., 64.))),
    )?;
    let path = BezierPath::new(vec![
        PathCommand::MoveTo(Point::new(5. + shift, 6.)),
        PathCommand::LineTo(Point::new(53. + shift, 6.)),
        PathCommand::LineTo(Point::new(53. + shift, 56.)),
        PathCommand::LineTo(Point::new(5. + shift, 56.)),
        PathCommand::Close,
    ])
    .map_err(invalid)?;
    let brush = Brush::RadialGradient {
        start_center: Point::new(30.5, 28.5),
        start_radius: 0.,
        end_center: Point::new(30.5, 28.5),
        end_radius: 22.,
        stops: vec![
            ColorStop {
                position: 0.,
                color: Color::from_rgba8(252, 182, 38, 255),
            },
            ColorStop {
                position: 1.,
                color: Color::from_rgba8(42, 112, 235, 255),
            },
        ],
    };
    add(
        &mut scene,
        Some(clip),
        NodeKind::Draw(Primitive::FillPath(path, FillRule::NonZero, brush)),
    )?;
    add(
        &mut scene,
        Some(root),
        NodeKind::Draw(Primitive::Fill(
            Rect::new(32., 38., 66., 76.),
            CornerRadii::default(),
            Brush::Solid(Color::from_rgba8(27, 214, 109, 174)),
        )),
    )?;
    let face = FontRef::new(FONT).map_err(invalid)?;
    let glyph = Glyph {
        font: GlyphFont::new(Arc::from(FONT)),
        face_index: 0,
        glyph_id: face
            .charmap()
            .map('O')
            .ok_or_else(|| invalid("missing O"))?
            .to_u32() as u16,
        size: 48.,
        origin: Point::new(76., 44.),
        color: Color::from_rgba8(190, 73, 32, 255),
        variations: Arc::default(),
        kind: GlyphKind::Outline,
    };
    add(
        &mut scene,
        Some(root),
        NodeKind::Draw(Primitive::Glyph(glyph)),
    )?;
    add(
        &mut scene,
        Some(root),
        NodeKind::Draw(Primitive::Image(
            Rect::new(76., 52., 100., 76.),
            bitmap.clone(),
        )),
    )?;
    Ok((scene, root))
}
