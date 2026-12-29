//! Isolation, cache filtering and independent encoding of bounded surfaces.

use oxiview_base::{Affine, Color, CornerRadii, Rect};
use oxiview_scene::{
    BlendMode, Brush, Clip, EncodedOperation, EncodedScene, Error, LayerId, NodeKind, Primitive,
    Scene,
};

const RECT: Rect = Rect::new(2., 3., 58., 35.);
const PLACE: Affine = Affine::new([2., 0., 0., 3., 35., 56.]);

fn draw() -> NodeKind {
    NodeKind::Draw(Primitive::Fill(
        RECT,
        CornerRadii::default(),
        Brush::Solid(Color::from_rgba8(3, 4, 5, 255)),
    ))
}

#[test]
fn invalid_surface_geometry_leaves_the_scene_unchanged() -> Result<(), Error> {
    let mut scene = Scene::new();
    let id = LayerId::allocate();
    let root = scene.insert(None, 0, NodeKind::Layer(id))?;
    let rect = Rect::new(0., 0., f64::NAN, 20.);
    assert_eq!(
        scene.replace(root, NodeKind::SurfaceLayer { id, rect }),
        Err(Error::InvalidBackdropMask)
    );
    assert_eq!(scene.content(root)?, &NodeKind::Layer(id));
    Ok(())
}

#[test]
fn surface_keeps_its_mask_on_a_cache_hit_and_owns_all_nested_draws() -> Result<(), Error> {
    let mut scene = Scene::new();
    let root = scene.insert(None, 0, NodeKind::Transform(PLACE))?;
    let clip = scene.insert(Some(root), 0, NodeKind::Clip(Clip::Rect(RECT)))?;
    let id = LayerId::allocate();
    let surface = scene.insert(Some(clip), 0, NodeKind::SurfaceLayer { id, rect: RECT })?;
    let layer = scene.insert(Some(surface), 0, NodeKind::Layer(LayerId::allocate()))?;
    scene.insert(Some(layer), 0, draw())?;
    let other = LayerId::allocate();
    let sibling = scene.insert(Some(clip), 1, NodeKind::Layer(other))?;
    scene.insert(Some(sibling), 0, draw())?;
    for hit in [false, true] {
        let mut visited = Vec::new();
        let frame = scene.encode_with_boundary_filter(root, |b| {
            visited.push(b.id);
            b.id == id && hit
        })?;
        assert_eq!(visited, [id, other]);
        let panel = frame.repaint_boundary_at(0).unwrap();
        assert_eq!(panel.surface, Some(RECT));
        assert_eq!(panel.closing, if hit { 3 } else { 6 });
        let ops: Vec<_> = frame.operations().collect();
        assert!(matches!(ops[0], EncodedOperation::BeginLayer { .. }));
        assert_eq!(
            ops[1],
            EncodedOperation::BeginAlphaMask {
                rect: RECT,
                radii: CornerRadii::default(),
                brush: &Brush::Solid(Color::from_rgba8(255, 255, 255, 255)),
                transform: &PLACE,
                clips: &panel.clips,
            }
        );
        assert!(matches!(&ops[panel.closing - 1..], [
            EncodedOperation::EndLayer, EncodedOperation::EndLayer,
            EncodedOperation::BeginLayer { .. },
            EncodedOperation::Draw { clips: remaining, .. },
            EncodedOperation::EndLayer,
        ] if *remaining == panel.clips));
        assert_eq!(frame.surface_content(1, PLACE), None);
        assert_eq!(frame.surface_content(panel.closing + 1, PLACE), None);
        let content = frame.surface_content(0, PLACE.inverse().unwrap()).unwrap();
        let expected = if hit {
            EncodedScene::default()
        } else {
            scene.encode(layer)?
        };
        assert_eq!(content, expected);
    }
    Ok(())
}

#[test]
fn extracted_reference_matches_direct_encoding_with_nested_filters() -> Result<(), Error> {
    let mut scene = Scene::new();
    let clip = NodeKind::Clip(Clip::Rect(RECT));
    let contents = scene.insert(None, 0, clip.clone())?;
    let blend = scene.insert(
        Some(contents),
        0,
        NodeKind::Composite {
            transform: Affine::new([1., 1., 0., 1., 2., 4.]),
            opacity: 0.75,
            blend_mode: BlendMode::Screen,
        },
    )?;
    let blur = scene.insert(Some(blend), 0, NodeKind::LayerBlur(1.5))?;
    let clipped = scene.insert(Some(blur), 0, clip.clone())?;
    let mask = scene.insert(
        Some(clipped),
        0,
        NodeKind::AlphaMask {
            rect: RECT,
            radii: CornerRadii::uniform(3.),
            brush: Brush::Solid(Color::from_rgba8(0, 0, 0, 127)),
        },
    )?;
    let inside = scene.insert(Some(mask), 0, clip.clone())?;
    let layer = scene.insert(Some(inside), 0, NodeKind::Layer(LayerId::allocate()))?;
    scene.insert(Some(layer), 0, draw())?;
    let surface = NodeKind::SurfaceLayer {
        id: LayerId::allocate(),
        rect: RECT,
    };
    let nested = scene.insert(Some(inside), 1, surface)?;
    scene.insert(
        Some(nested),
        0,
        NodeKind::Draw(Primitive::BackdropBlur {
            rect: RECT,
            radii: CornerRadii::default(),
            sigma: 3.,
        }),
    )?;

    let root = scene.insert(None, 1, NodeKind::Transform(PLACE))?;
    let outside = scene.insert(Some(root), 0, clip.clone())?;
    let filter = scene.insert(Some(outside), 0, NodeKind::LayerBlur(5.))?;
    let inherited = scene.insert(Some(filter), 0, clip)?;
    let id = LayerId::allocate();
    let panel = scene.insert(
        Some(inherited),
        0,
        NodeKind::SurfaceLayer { id, rect: RECT },
    )?;
    scene.insert(
        Some(panel),
        0,
        NodeKind::Reference(contents, Affine::IDENTITY),
    )?;
    let offset = Affine::new([0., 1., -1., 0., -2., 7.]);
    let direct = scene.insert(None, 2, NodeKind::Reference(contents, PLACE.then(offset)))?;
    let frame = scene.encode_with_boundary_filter(root, |b| b.id != id)?;
    let boundary = frame.repaint_boundary_at(1).unwrap();
    assert_eq!((boundary.filter_clip_count, boundary.clips.len()), (1, 2));
    assert!(matches!(
        frame.operations().nth(2),
        Some(EncodedOperation::BeginAlphaMask { clips: [_], .. })
    ));
    let expected = scene.encode(direct)?;
    drop(scene);
    let local = frame.surface_content(1, offset).unwrap();
    drop(frame);
    assert_eq!(local, expected);
    let inner = &local.repaint_boundaries()[1];
    let backdrop = local
        .surface_content(inner.opening, Affine::IDENTITY)
        .unwrap();
    assert!(backdrop.has_blurs());
    assert!(!backdrop.has_blend_modes() && !backdrop.has_repaint_boundaries());
    Ok(())
}
