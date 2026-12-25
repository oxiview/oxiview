//! Exercises Scene edits, validation and painter-order encoding.

use super::*;
use oxiview_base::{Color, Point};

fn draw(value: u8) -> NodeKind {
    NodeKind::Draw(Primitive::Fill(
        Rect::new(0.0, 0.0, 10.0, 20.0),
        CornerRadii::uniform(2.0),
        Brush::Solid(Color::from_rgba8(value, 0, 0, 255)),
    ))
}
fn group() -> NodeKind {
    NodeKind::Transform(Affine::IDENTITY)
}

#[test]
fn referenced_boundary_preserves_each_placement_and_its_enclosing_filter_clips() -> Result<(), Error>
{
    let mut scene = Scene::new();
    let shape = Clip::RoundedRect(Rect::new(0.0, 0.0, 40.0, 28.0), CornerRadii::uniform(4.0));
    let root = scene.insert(None, 0, NodeKind::Clip(shape.clone()))?;
    let filter = scene.insert(Some(root), 0, NodeKind::LayerBlur(2.0))?;
    let id = LayerId::allocate();
    let layer = scene.insert(None, 1, NodeKind::Layer(id))?;
    for (index, x) in [3.0, 9.0].into_iter().enumerate() {
        scene.insert(
            Some(filter),
            index,
            NodeKind::Reference(layer, Affine::new([1.0, 0.0, 0.0, 1.0, x, 4.0])),
        )?;
    }
    let frame = scene.encode(root)?;
    assert!(frame.has_repaint_boundaries());
    assert_eq!(frame.repaint_boundaries().len(), 2);
    for (index, x) in [3.0, 9.0].into_iter().enumerate() {
        let opening = 1 + index * 2;
        let boundary = frame.repaint_boundary_at(opening).unwrap();
        assert_eq!(boundary.id, id);
        assert_eq!(
            boundary.transform.transform_point(Point::default()),
            Point::new(x, 4.0)
        );
        assert_eq!(boundary.closing, opening + 1);
        assert_eq!(
            boundary.clips,
            [ResolvedClip {
                shape: shape.clone(),
                transform: Affine::IDENTITY
            }]
        );
        assert_eq!(frame.repaint_boundary_at(boundary.closing), None);
    }
    Ok(())
}

#[test]
fn stroke_style_builders_preserve_independent_geometry_settings() {
    assert_eq!(
        StrokeStyle::default(),
        StrokeStyle {
            width: 1.0,
            cap: StrokeCap::Butt,
            join: StrokeJoin::Miter,
            miter_limit: 4.0,
            dash: None,
            trim_start: 0.0,
            trim_end: 1.0,
            trim_offset: 0.0,
        }
    );
    assert_eq!(
        StrokeStyle::round(3.0),
        StrokeStyle::new(3.0)
            .with_cap(StrokeCap::Round)
            .with_join(StrokeJoin::Round)
    );
    assert_eq!(
        StrokeStyle::round(3.0)
            .with_cap(StrokeCap::Square)
            .with_join(StrokeJoin::Bevel)
            .with_miter_limit(1.5)
            .dashed(2.0, 3.0)
            .with_trim(0.25, 0.75)
            .with_trim_offset(0.125),
        StrokeStyle {
            width: 3.0,
            cap: StrokeCap::Square,
            join: StrokeJoin::Bevel,
            miter_limit: 1.5,
            dash: Some(StrokeDash::binary(2.0, 3.0)),
            trim_start: 0.25,
            trim_end: 0.75,
            trim_offset: 0.125,
        }
    );
}

#[test]
fn stroke_trim_accepts_ordered_unit_fractions_and_rejects_invalid_ranges() {
    let style = StrokeStyle::new(2.0);
    for (start, end) in [(0.0, 0.0), (0.2, 0.2), (1.0, 1.0), (0.25, 1.0)] {
        assert_eq!(style.with_trim(start, end).validate(), Ok(()));
    }
    for value in [-0.1, 1.1, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(
            style.with_trim(value, 1.0).validate(),
            Err(Error::InvalidStrokeTrim)
        );
        assert_eq!(
            style.with_trim(0.0, value).validate(),
            Err(Error::InvalidStrokeTrim)
        );
    }
    assert_eq!(
        style.with_trim(0.9, 0.1).validate(),
        Err(Error::InvalidStrokeTrim)
    );
}

#[test]
fn stroke_dash_accepts_zero_lengths_and_validates_only_active_intervals() {
    let style = StrokeStyle::new(2.0);
    let pair = StrokeDash {
        len: 2,
        ..StrokeDash::quad([0.0, 3.0, f64::NAN, -1.0])
    };
    let quad = StrokeDash::quad([4.0, 0.0, 3.0, 0.0]).with_offset(-17.0);
    assert_eq!(pair.intervals(), [0.0, 3.0]);
    assert_eq!(quad.intervals(), [4.0, 0.0, 3.0, 0.0]);
    assert_eq!(quad.offset, -17.0);
    assert_eq!(style.with_dash(pair).validate(), Ok(()));
    assert_eq!(style.with_dash(quad).validate(), Ok(()));
}

#[test]
fn stroke_dash_rejects_invalid_counts_lengths_periods_and_offsets() {
    let style = StrokeStyle::new(2.0);
    let pair = StrokeDash::binary(2.0, 3.0);
    for len in [0, 1, 3, 5, u8::MAX] {
        let dash = StrokeDash { len, ..pair };
        assert!(dash.intervals().is_empty());
        assert_eq!(
            style.with_dash(dash).validate(),
            Err(Error::InvalidDashPattern)
        );
    }
    for dash in [
        StrokeDash::binary(0.0, 0.0),
        StrokeDash::binary(4.0, -1.0),
        StrokeDash::quad([1.0, 2.0, 3.0, f64::NAN]),
        StrokeDash::binary(f64::INFINITY, 1.0),
        StrokeDash::binary(f64::MAX, f64::MAX),
        pair.with_offset(f64::NAN),
        pair.with_offset(f64::INFINITY),
        pair.with_offset(f64::NEG_INFINITY),
    ] {
        assert_eq!(
            style.with_dash(dash).validate(),
            Err(Error::InvalidDashPattern)
        );
    }
}

#[test]
fn stroke_path_edits_validate_style_and_brush_atomically() -> Result<(), Box<dyn std::error::Error>>
{
    let mut scene = Scene::new();
    let path = BezierPath::new(vec![])?;
    let stroke = |style, brush| NodeKind::Draw(Primitive::StrokePath(path.clone(), style, brush));
    let solid = Brush::Solid(Color::from_rgba8(10, 20, 30, 255));
    let root = scene.insert(
        None,
        0,
        stroke(StrokeStyle::new(0.0).with_miter_limit(1.0), solid.clone()),
    )?;
    let before = scene.clone();
    let widths = [-0.01, f64::NAN, f64::INFINITY, f64::NEG_INFINITY]
        .map(|width| (StrokeStyle::new(width), Error::InvalidStrokeWidth));
    let limits = [
        1.0_f64.next_down(),
        f64::NAN,
        f64::INFINITY,
        f64::NEG_INFINITY,
    ]
    .map(|limit| {
        (
            StrokeStyle::new(0.0).with_miter_limit(limit),
            Error::InvalidMiterLimit,
        )
    });
    for (style, error) in widths.into_iter().chain(limits) {
        let invalid = stroke(style, solid.clone());
        assert_eq!(scene.insert(None, 1, invalid.clone()), Err(error.clone()));
        assert_eq!(scene.replace(root, invalid), Err(error));
    }
    let point = Point::new(0.0, 0.0);
    let invalid = stroke(
        StrokeStyle::default(),
        Brush::LinearGradient(point, point, vec![]),
    );
    assert_eq!(scene.replace(root, invalid), Err(Error::InvalidGradient));
    assert_eq!(scene, before);
    Ok(())
}

#[test]
fn bezier_paths_validate_contours_and_share_storage_through_encoding()
-> Result<(), Box<dyn std::error::Error>> {
    use PathCommand::{Close, CubicTo, LineTo, MoveTo, QuadTo};

    let start = Point::new(2.125, 3.5);
    let end = Point::new(8.75, 13.0);
    for invalid in [
        vec![LineTo(end)],
        vec![MoveTo(start), Close, QuadTo(start, end)],
        vec![Close],
        vec![MoveTo(start), QuadTo(Point::new(1.0, f64::NAN), end)],
        vec![
            MoveTo(start),
            CubicTo(start, Point::new(f64::INFINITY, 0.0), end),
        ],
    ] {
        assert_eq!(
            BezierPath::new(invalid),
            Err(oxiview_base::Error::InvalidPath)
        );
    }
    assert!(BezierPath::new(Vec::new())?.commands().is_empty());
    let path = BezierPath::new(vec![
        MoveTo(start),
        QuadTo(start, end),
        CubicTo(start, end, start),
        Close,
    ])?;
    let mut scene = Scene::new();
    let draw = scene.insert(
        None,
        0,
        NodeKind::Draw(Primitive::FillPath(
            path.clone(),
            FillRule::EvenOdd,
            Brush::Solid(Color::from_rgba8(1, 2, 3, 255)),
        )),
    )?;
    let before = scene.clone();
    assert_eq!(
        scene.replace(
            draw,
            NodeKind::Draw(Primitive::FillPath(
                path.clone(),
                FillRule::NonZero,
                Brush::LinearGradient(start, end, Vec::new()),
            ))
        ),
        Err(Error::InvalidGradient)
    );
    assert_eq!(scene, before);

    let placement = Affine::new([1.0, -0.5, 0.0, 2.0, 20.25, 1.5]);
    let root = scene.insert(None, 1, NodeKind::Reference(draw, placement))?;
    let encoded = scene.encode(root)?;
    drop(scene);
    assert!(matches!(encoded.nodes.as_slice(), [EncodedNode::Draw {
        primitive: Primitive::FillPath(encoded, FillRule::EvenOdd, _), transform, ..
    }] if *transform == placement && std::ptr::eq(encoded.commands(), path.commands())));
    Ok(())
}

#[test]
fn glyph_encoding_preserves_local_coordinates_and_owned_font() -> Result<(), Error> {
    let mut scene = Scene::new();
    let parent_transform = Affine::new([2.0, 0.0, 0.0, 2.0, 11.0, 15.0]);
    let child_transform = Affine::new([0.0, 1.0, -1.0, 0.0, 21.0, 0.0]);
    let root = scene.insert(None, 0, NodeKind::Transform(parent_transform))?;
    let child = scene.insert(Some(root), 0, NodeKind::Transform(child_transform))?;
    let glyph = Glyph {
        font: oxiview_base::GlyphFont::new(Arc::from([1, 2, 3])),
        face_index: 1,
        glyph_id: 6,
        size: 16.0,
        origin: Point::new(2.0, 3.0),
        color: Color::from_rgba8(10, 20, 30, 255),
        variations: Arc::from([8192, -1234]),
        kind: oxiview_base::GlyphKind::Color,
    };
    let draw = scene.insert(
        Some(child),
        0,
        NodeKind::Draw(Primitive::Glyph(glyph.clone())),
    )?;
    let mut invalid = glyph.clone();
    invalid.size = f32::NAN;
    assert_eq!(
        scene.replace(draw, NodeKind::Draw(Primitive::Glyph(invalid))),
        Err(Error::InvalidGlyph),
    );
    let encoded = scene.encode(root)?;
    drop(scene);
    assert_eq!(
        encoded.nodes.as_slice(),
        [EncodedNode::Draw {
            primitive: Primitive::Glyph(glyph),
            transform: child_transform.then(parent_transform),
            clips: Vec::new(),
        }]
    );
    Ok(())
}

#[test]
fn cycles_indices_and_removal_are_atomic() -> Result<(), Error> {
    let mut scene = Scene::new();
    let root = scene.insert(None, 0, group())?;
    let child = scene.insert(Some(root), 0, draw(1))?;
    let reference = scene.insert(None, 1, NodeKind::Reference(child, Affine::IDENTITY))?;
    let before = scene.clone();
    assert_eq!(scene.reparent(root, Some(child), 0), Err(Error::Cycle));
    assert_eq!(scene.reparent(reference, Some(child), 0), Err(Error::Cycle));
    assert_eq!(
        scene.replace(child, NodeKind::Reference(reference, Affine::IDENTITY)),
        Err(Error::Cycle)
    );
    assert_eq!(
        scene.insert(Some(child), 0, NodeKind::Reference(root, Affine::IDENTITY)),
        Err(Error::Cycle)
    );
    assert_eq!(scene.remove(root), Err(Error::SubtreeReferenced(child)));
    assert!(matches!(
        scene.reparent(child, None, 4),
        Err(Error::ChildIndex { .. })
    ));
    assert!(matches!(
        scene.insert(None, 4, group()),
        Err(Error::ChildIndex { .. })
    ));
    assert_eq!(scene, before);
    scene.remove(reference)?;
    scene.remove(root)?;
    assert_eq!(scene.content(child), Err(Error::MissingNode(child)));
    let new = scene.insert(None, 0, group())?;
    assert!(new > reference);
    assert_eq!(
        scene.insert(None, 1, NodeKind::Reference(child, Affine::IDENTITY)),
        Err(Error::MissingNode(child))
    );
    Ok(())
}

#[test]
fn validates_paint_and_opacity() -> Result<(), Error> {
    let mut scene = Scene::new();
    for opacity in [f64::NAN, f64::INFINITY, -0.1, 1.1] {
        assert_eq!(
            scene.insert(None, 0, NodeKind::Opacity(opacity)),
            Err(Error::InvalidOpacity)
        );
    }
    for positions in [
        vec![],
        vec![0.0],
        vec![0.0, f64::NAN],
        vec![-0.1, 1.0],
        vec![1.0, 0.0],
        vec![0.0, 1.1],
    ] {
        let brush = Brush::LinearGradient(
            Point::default(),
            Point::new(10.0, 0.0),
            positions
                .into_iter()
                .map(|position| ColorStop {
                    position,
                    color: Color::from_rgba8(0, 0, 0, 255),
                })
                .collect(),
        );
        assert_eq!(
            scene.insert(
                None,
                0,
                NodeKind::Draw(Primitive::Fill(
                    Rect::default(),
                    CornerRadii::default(),
                    brush
                ))
            ),
            Err(Error::InvalidGradient)
        );
    }
    let root = scene.insert(None, 0, NodeKind::Opacity(0.0))?;
    scene.replace(root, NodeKind::Opacity(1.0))?;
    let brush = Brush::LinearGradient(
        Point::default(),
        Point::new(10.0, 0.0),
        [0.0, 0.5, 0.5, 1.0]
            .map(|position| ColorStop {
                position,
                color: Color::from_rgba8(255, 0, 0, 255),
            })
            .to_vec(),
    );
    scene.insert(
        Some(root),
        0,
        NodeKind::Draw(Primitive::Stroke(
            Rect::default(),
            CornerRadii::default(),
            2.0,
            brush,
        )),
    )?;
    assert_eq!(scene.encode(root)?.nodes.len(), 3);
    Ok(())
}

#[test]
fn instances_resolve_transforms_clips_and_group_boundaries() -> Result<(), Error> {
    let mut scene = Scene::new();
    let scale = Affine::new([2.0, 0.0, 0.0, 3.0, 0.0, 0.0]);
    let shift = Affine::new([1.0, 0.0, 0.0, 1.0, 7.0, 11.0]);
    let definition = scene.insert(None, 0, NodeKind::Transform(scale))?;
    let clip = Clip::RoundedRect(Rect::new(0.0, 0.0, 5.0, 5.0), CornerRadii::uniform(1.0));
    let clipped = scene.insert(Some(definition), 0, NodeKind::Clip(clip.clone()))?;
    let opacity = scene.insert(Some(clipped), 0, NodeKind::Opacity(0.5))?;
    scene.insert(Some(opacity), 0, draw(1))?;
    scene.insert(Some(opacity), 1, draw(2))?;
    let outer_clip = Clip::Rect(Rect::new(-10.0, -10.0, 100.0, 100.0));
    let root = scene.insert(None, 1, NodeKind::Clip(outer_clip.clone()))?;
    scene.insert(Some(root), 0, NodeKind::Reference(definition, shift))?;
    scene.insert(
        Some(root),
        1,
        NodeKind::Reference(definition, Affine::IDENTITY),
    )?;
    let encoded = scene.encode(root)?;
    let mut expected = Vec::new();
    for transform in [scale.then(shift), scale] {
        expected.push(EncodedNode::BeginOpacity(0.5));
        for value in [1, 2] {
            if let NodeKind::Draw(primitive) = draw(value) {
                expected.push(EncodedNode::Draw {
                    primitive,
                    transform,
                    clips: vec![
                        ResolvedClip {
                            shape: outer_clip.clone(),
                            transform: Affine::IDENTITY,
                        },
                        ResolvedClip {
                            shape: clip.clone(),
                            transform,
                        },
                    ],
                });
            }
        }
        expected.push(EncodedNode::EndOpacity);
    }
    assert_eq!(encoded.nodes.as_slice(), expected);
    assert_eq!(
        scale.then(shift).transform_point(Point::new(1.0, 1.0)),
        Point::new(9.0, 14.0)
    );
    Ok(())
}

#[test]
fn reorder_and_replace_preserve_identity_and_children() -> Result<(), Error> {
    let mut scene = Scene::new();
    let root = scene.insert(None, 0, group())?;
    let a = scene.insert(Some(root), 0, draw(1))?;
    let b = scene.insert(Some(root), 1, draw(2))?;
    let child = scene.insert(Some(a), 0, draw(3))?;
    scene.replace(a, NodeKind::Opacity(0.5))?;
    assert_eq!(scene.children(Some(a))?, &[child]);
    scene.reparent(a, Some(root), 1)?;
    assert_eq!(scene.children(Some(root))?, &[b, a]);
    scene.remove(a)?;
    assert_eq!(scene.children(Some(root))?, &[b]);
    assert_eq!(scene.content(child), Err(Error::MissingNode(child)));
    Ok(())
}

#[test]
fn reference_updates_and_scope_restoration() -> Result<(), Error> {
    let mut scene = Scene::new();
    let definition = scene.insert(None, 0, draw(1))?;
    let root = scene.insert(None, 1, group())?;
    let scoped = scene.insert(Some(root), 0, NodeKind::Opacity(0.25))?;
    let transformed = scene.insert(
        Some(scoped),
        0,
        NodeKind::Transform(Affine::new([1.0, 0.0, 0.5, 1.0, 10.0, 0.0])),
    )?;
    let clipped = scene.insert(
        Some(transformed),
        0,
        NodeKind::Clip(Clip::Rect(Rect::default())),
    )?;
    let placement = Affine::new([1.0, 0.0, 0.0, 1.0, 2.0, 3.0]);
    let instance = scene.insert(Some(clipped), 0, NodeKind::Reference(definition, placement))?;
    scene.insert(Some(instance), 0, draw(8))?;
    scene.insert(
        Some(root),
        1,
        NodeKind::Reference(definition, Affine::IDENTITY),
    )?;
    scene.replace(definition, draw(7))?;
    let encoded = scene.encode(root)?;
    assert_eq!(encoded.nodes.len(), 5);
    assert_eq!(encoded.nodes[0], EncodedNode::BeginOpacity(0.25));
    let transform = Affine::new([1.0, 0.0, 0.5, 1.0, 10.0, 0.0]);
    for (index, value) in [(1, 7), (2, 8)] {
        if let NodeKind::Draw(primitive) = draw(value) {
            assert_eq!(
                encoded.nodes[index],
                EncodedNode::Draw {
                    primitive,
                    transform: placement.then(transform),
                    clips: vec![ResolvedClip {
                        shape: Clip::Rect(Rect::default()),
                        transform,
                    }],
                }
            );
        }
    }
    assert_eq!(encoded.nodes[3], EncodedNode::EndOpacity);
    if let NodeKind::Draw(primitive) = draw(7) {
        assert_eq!(
            encoded.nodes[4],
            EncodedNode::Draw {
                primitive,
                transform: Affine::IDENTITY,
                clips: vec![]
            }
        );
    }
    // Internal references disappear with their ownership subtree and do not
    // prevent removing it. The external definition survives.
    scene.remove(root)?;
    assert_eq!(scene.roots(), &[definition]);
    Ok(())
}

#[test]
fn equality_preserves_reference_topology() -> Result<(), Error> {
    let mut first = Scene::new();
    let a = first.insert(None, 0, draw(1))?;
    let b = first.insert(None, 1, draw(1))?;
    let reference = first.insert(None, 2, NodeKind::Reference(a, Affine::IDENTITY))?;
    let mut second = first.clone();
    second.replace(reference, NodeKind::Reference(b, Affine::IDENTITY))?;
    assert_ne!(first, second);
    assert_eq!(first.encode(reference)?, second.encode(reference)?);
    Ok(())
}

#[test]
fn builds_five_thousand_nodes_under_half_a_second() -> Result<(), Error> {
    let started = std::time::Instant::now();
    let mut scene = Scene::new();
    let root = scene.insert(None, 0, group())?;
    for index in 0..5_000 {
        scene.insert(Some(root), index, draw(1))?;
    }
    let elapsed = started.elapsed();
    assert!(
        elapsed < std::time::Duration::from_millis(500),
        "building 5,000 nodes took {elapsed:?}; expected less than 500 ms"
    );
    assert_eq!(scene.children(Some(root))?.len(), 5_000);
    Ok(())
}

#[test]
fn rgba_image_validates_length_and_clears_transparent_rgb() -> Result<(), oxiview_base::Error> {
    let size = PixelSize {
        width: 2,
        height: 1,
    };
    let image = RgbaImage::new(size, vec![1, 2, 3, 0, 4, 5, 6, 7])?;
    assert_eq!(image.pixels(), &[0, 0, 0, 0, 4, 5, 6, 7]);
    assert_eq!((image.width(), image.height()), (2, 1));
    assert!(RgbaImage::new(size, vec![0; 7]).is_err());
    assert!(
        RgbaImage::new(
            PixelSize {
                width: u32::MAX,
                height: u32::MAX
            },
            vec![]
        )
        .is_err()
    );
    Ok(())
}
#[test]
fn published_snapshots_share_storage_until_an_edit() -> Result<(), Error> {
    let mut scene = Scene::new();
    let root = scene.insert(None, 0, NodeKind::Opacity(1.0))?;
    let child = scene.insert(Some(root), 0, NodeKind::Transform(Affine::IDENTITY))?;
    scene.insert(Some(root), 1, NodeKind::Opacity(0.25))?;
    let unrelated = scene.insert(None, 1, NodeKind::Opacity(0.75))?;
    let mut snapshot = scene.clone();
    assert!(std::ptr::eq(scene.content(root)?, snapshot.content(root)?));
    scene.replace(root, NodeKind::Opacity(0.5))?;
    assert_eq!(snapshot.content(root)?, &NodeKind::Opacity(1.0));
    assert!(std::ptr::eq(
        scene.content(child)?,
        snapshot.content(child)?
    ));
    assert!(std::ptr::eq(
        scene.content(unrelated)?,
        snapshot.content(unrelated)?
    ));
    assert!(std::ptr::eq(
        scene.children(Some(root))?,
        snapshot.children(Some(root))?
    ));
    snapshot.remove(root)?;
    assert_eq!(scene.content(root)?, &NodeKind::Opacity(0.5));
    assert_eq!(snapshot.content(child), Err(Error::MissingNode(child)));
    Ok(())
}

#[test]
fn retained_composite_replacement_and_child_order_preserve_the_snapshot() -> Result<(), Error> {
    let mut scene = Scene::new();
    let root = scene.insert(
        None,
        0,
        NodeKind::Composite {
            transform: Affine::IDENTITY,
            opacity: 1.0,
            blend_mode: BlendMode::Normal,
        },
    )?;
    let a = scene.insert(Some(root), 0, NodeKind::Transform(Affine::IDENTITY))?;
    let b = scene.insert(Some(root), 1, NodeKind::Transform(Affine::IDENTITY))?;
    let snapshot = scene.clone();
    assert!(snapshot.encode(root)?.nodes.is_empty());

    assert_eq!(
        scene.reorder_children(Some(root), vec![b, b]),
        Err(Error::InvalidChildOrder)
    );
    assert_eq!(
        scene.replace(
            root,
            NodeKind::Composite {
                transform: Affine::new([1.0, 0.0, 0.0, 1.0, f64::INFINITY, 0.0]),
                opacity: 1.0,
                blend_mode: BlendMode::Normal,
            }
        ),
        Err(Error::InvalidTransform)
    );
    assert_eq!(scene, snapshot);
    scene.reorder_children(Some(root), vec![b, a])?;
    scene.replace(
        root,
        NodeKind::Composite {
            transform: Affine::IDENTITY,
            opacity: 0.5,
            blend_mode: BlendMode::Normal,
        },
    )?;
    assert_eq!(
        scene.encode(root)?.nodes.as_slice(),
        [EncodedNode::BeginOpacity(0.5), EncodedNode::EndOpacity]
    );
    assert_eq!(scene.children(Some(root))?, &[b, a]);
    assert_eq!(snapshot.children(Some(root))?, &[a, b]);
    Ok(())
}

#[test]
fn boundary_filter_tracks_reference_edits_and_diverging_snapshots() -> Result<(), Error> {
    let mut scene = Scene::new();
    let root = scene.insert(None, 0, NodeKind::Layer(LayerId::allocate()))?;
    let target = scene.insert(None, 1, NodeKind::Transform(Affine::IDENTITY))?;
    scene.insert(Some(root), 0, NodeKind::Reference(target, Affine::IDENTITY))?;
    let a = scene.insert(Some(target), 0, NodeKind::Opacity(0.5))?;
    let b = scene.insert(Some(target), 1, NodeKind::Opacity(0.75))?;
    let revision = |scene: &Scene| -> Result<u64, Error> {
        let skipped = scene.encode_with_boundary_filter(root, |_| true)?;
        assert_eq!(skipped.nodes.len(), 2);
        Ok(skipped.repaint_boundaries()[0].subtree_revision)
    };
    let snapshot = scene.clone();
    let mut last = revision(&snapshot)?;
    for action in 0..5 {
        match action {
            0 => scene.replace(a, NodeKind::Opacity(0.25))?,
            1 => scene.reorder_children(Some(target), vec![b, a])?,
            2 => scene.reparent(a, Some(root), 1)?,
            3 => scene.remove(b)?,
            _ => {
                scene.insert(Some(target), 0, NodeKind::Opacity(1.))?;
            }
        }
        let updated = revision(&scene)?;
        assert!(updated > last);
        last = updated;
    }
    let mut branch = snapshot.clone();
    branch.replace(a, NodeKind::Opacity(0.1))?;
    assert_ne!(revision(&branch)?, revision(&scene)?);
    assert_ne!(revision(&branch)?, revision(&snapshot)?);
    Ok(())
}
