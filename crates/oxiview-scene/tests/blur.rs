//! Exercises filter scope, validation and device-space kernel resolution.

use oxiview_base::{Affine, Color, CornerRadii, Point, Rect};
use oxiview_scene::{
    Brush, Clip, ColorStop, EncodedOperation, Error, GaussianKernel, NodeKind, Primitive, Scene,
};

fn backdrop(sigma: f64) -> NodeKind {
    NodeKind::Draw(Primitive::BackdropBlur {
        rect: Rect::new(0.0, 0.0, 20.0, 30.0),
        radii: CornerRadii::uniform(4.0),
        sigma,
    })
}

#[test]
fn blur_invalid_sigma_rejects_edits_atomically() -> Result<(), Error> {
    let mut scene = Scene::new();
    let root = scene.insert(None, 0, NodeKind::LayerBlur(1.0))?;
    for sigma in [-0.1, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        for kind in [NodeKind::LayerBlur(sigma), backdrop(sigma)] {
            assert_eq!(
                scene.insert(Some(root), 0, kind.clone()),
                Err(Error::InvalidBlur)
            );
            assert_eq!(scene.replace(root, kind), Err(Error::InvalidBlur));
        }
    }
    assert!(scene.children(Some(root))?.is_empty());
    assert_eq!(scene.content(root)?, &NodeKind::LayerBlur(1.0));
    Ok(())
}

#[test]
fn backdrop_invalid_mask_rejects_the_edit() {
    for (rect, radii) in [
        (Rect::new(f64::NAN, 0.0, 1.0, 1.0), CornerRadii::default()),
        (Rect::default(), CornerRadii::uniform(f64::INFINITY)),
        (Rect::default(), CornerRadii::uniform(-1.0)),
    ] {
        let kind = NodeKind::Draw(Primitive::BackdropBlur {
            rect,
            radii,
            sigma: 1.0,
        });
        assert_eq!(
            Scene::new().insert(None, 0, kind),
            Err(Error::InvalidBackdropMask)
        );
    }
}

#[test]
fn zero_blurs_leave_only_their_child_commands() -> Result<(), Error> {
    let mut scene = Scene::new();
    let layer = scene.insert(None, 0, NodeKind::LayerBlur(0.0))?;
    let panel = scene.insert(Some(layer), 0, backdrop(-0.0))?;
    let child = scene.insert(Some(panel), 0, NodeKind::Opacity(0.5))?;
    let encoded = scene.encode(layer)?;
    assert!(!encoded.has_blurs());
    assert_eq!(encoded, scene.encode(child)?);
    Ok(())
}

#[test]
fn layer_blur_encloses_descendants_and_restores_sibling_clips() -> Result<(), Error> {
    let transform = Affine::new([2.0, 0.0, 0.0, 3.0, 4.0, 5.0]);
    let clip = Clip::Rect(Rect::new(1.0, 2.0, 18.0, 19.0));
    let mut scene = Scene::new();
    let root = scene.insert(None, 0, NodeKind::Transform(transform))?;
    let outer = scene.insert(Some(root), 0, NodeKind::Clip(clip.clone()))?;
    let layer = scene.insert(Some(outer), 0, NodeKind::LayerBlur(2.0))?;
    let inner = scene.insert(Some(layer), 0, NodeKind::LayerBlur(3.0))?;
    scene.insert(Some(inner), 0, backdrop(4.0))?;
    scene.insert(Some(outer), 1, backdrop(5.0))?;
    let encoded = scene.encode(root)?;
    assert!(encoded.has_blurs());
    let ops: Vec<_> = encoded.operations().collect();
    assert!(matches!(ops.as_slice(), [
        EncodedOperation::BeginLayerBlur { sigma: 2.0, transform: resolved, clips: [first] },
        EncodedOperation::BeginLayerBlur { sigma: 3.0, clips: [], .. },
        EncodedOperation::Draw { clips: [], .. },
        EncodedOperation::EndLayer, EncodedOperation::EndLayer,
        EncodedOperation::Draw { clips: [last], .. },
    ] if **resolved == transform && first == last && first.shape == clip && first.transform == transform));
    Ok(())
}

#[test]
fn gaussian_kernel_tracks_device_axes_and_limits_extreme_support() {
    let transform = Affine::new([0.0, 2.0, -3.0, 0.0, 11.0, 7.0]);
    let [x, y] = GaussianKernel::for_transform(2.0, transform);
    assert_eq!((x.radius(), y.radius()), (18, 12));
    assert!((x.weights()[6] / x.weights()[0] - (-0.5_f32).exp()).abs() < 1e-6);
    for kernel in GaussianKernel::for_transform(f64::MAX, transform) {
        assert_eq!(kernel.radius(), GaussianKernel::MAX_RADIUS);
        let weights = kernel.weights();
        assert!((weights[0] + 2.0 * weights[1..].iter().sum::<f32>() - 1.0).abs() < 1e-5);
    }
    for kernel in GaussianKernel::for_transform(0.0, transform) {
        assert_eq!(kernel.weights(), &[1.0]);
    }
}

fn gradient_mask() -> Brush {
    Brush::LinearGradient(
        Point::new(0.0, 0.0),
        Point::new(20.0, 0.0),
        vec![
            ColorStop {
                position: 0.0,
                color: Color::from_rgba8(255, 255, 255, 255),
            },
            ColorStop {
                position: 1.0,
                color: Color::from_rgba8(255, 255, 255, 0),
            },
        ],
    )
}

#[test]
fn masked_backdrop_and_alpha_mask_validate_inputs() -> Result<(), Error> {
    let valid_mask = gradient_mask();
    let invalid_brush = Brush::LinearGradient(
        Point::new(0.0, 0.0),
        Point::new(20.0, 0.0),
        vec![ColorStop {
            position: 0.0,
            color: Color::from_rgba8(255, 255, 255, 255),
        }],
    );
    let rect = Rect::new(0.0, 0.0, 20.0, 30.0);
    let radii = CornerRadii::uniform(4.0);

    assert_eq!(
        Scene::new().insert(
            None,
            0,
            NodeKind::Draw(Primitive::MaskedBackdropBlur {
                rect,
                radii,
                sigma: -1.0,
                mask: valid_mask.clone(),
            }),
        ),
        Err(Error::InvalidBlur)
    );
    assert_eq!(
        Scene::new().insert(
            None,
            0,
            NodeKind::Draw(Primitive::MaskedBackdropBlur {
                rect: Rect::new(f64::NAN, 0.0, 1.0, 1.0),
                radii,
                sigma: 2.0,
                mask: valid_mask.clone(),
            }),
        ),
        Err(Error::InvalidBackdropMask)
    );
    assert_eq!(
        Scene::new().insert(
            None,
            0,
            NodeKind::Draw(Primitive::MaskedBackdropBlur {
                rect,
                radii,
                sigma: 2.0,
                mask: invalid_brush.clone(),
            }),
        ),
        Err(Error::InvalidGradient)
    );
    assert_eq!(
        Scene::new().insert(
            None,
            0,
            NodeKind::AlphaMask {
                rect,
                radii: CornerRadii::uniform(-1.0),
                brush: valid_mask.clone(),
            },
        ),
        Err(Error::InvalidBackdropMask)
    );
    assert_eq!(
        Scene::new().insert(
            None,
            0,
            NodeKind::AlphaMask {
                rect,
                radii,
                brush: invalid_brush,
            },
        ),
        Err(Error::InvalidGradient)
    );

    // Zero sigma masked backdrop blur is elided.
    let mut scene = Scene::new();
    let root = scene.insert(
        None,
        0,
        NodeKind::Draw(Primitive::MaskedBackdropBlur {
            rect,
            radii,
            sigma: 0.0,
            mask: valid_mask,
        }),
    )?;
    assert!(!scene.encode(root)?.has_blurs());
    Ok(())
}

#[test]
fn alpha_mask_encodes_scope_and_restores_sibling_clips() -> Result<(), Error> {
    let valid_mask = gradient_mask();
    let rect = Rect::new(0.0, 0.0, 20.0, 30.0);
    let radii = CornerRadii::uniform(4.0);
    let mut masked = Scene::new();
    let transform = Affine::new([1.0, 0.0, 0.0, 1.0, 5.0, 7.0]);
    let clip = Clip::Rect(Rect::new(0.0, 0.0, 30.0, 30.0));
    let t = masked.insert(None, 0, NodeKind::Transform(transform))?;
    let c = masked.insert(Some(t), 0, NodeKind::Clip(clip.clone()))?;
    let m = masked.insert(
        Some(c),
        0,
        NodeKind::AlphaMask {
            rect,
            radii,
            brush: valid_mask.clone(),
        },
    )?;
    masked.insert(
        Some(m),
        0,
        NodeKind::Draw(Primitive::Fill(
            rect,
            CornerRadii::default(),
            Brush::Solid(Color::from_rgba8(255, 0, 0, 255)),
        )),
    )?;
    masked.insert(Some(c), 1, backdrop(2.0))?;
    let encoded = masked.encode(t)?;
    assert!(encoded.has_blurs());
    let ops: Vec<_> = encoded.operations().collect();
    assert!(matches!(ops.as_slice(), [
        EncodedOperation::BeginAlphaMask {
            rect: r,
            radii: rd,
            brush,
            transform: tr,
            clips: [first],
        },
        EncodedOperation::Draw { clips: [], .. },
        EncodedOperation::EndLayer,
        EncodedOperation::Draw { clips: [last], .. },
    ] if *r == rect && *rd == radii && *brush == &valid_mask && **tr == transform && first == last && first.shape == clip));
    Ok(())
}

#[test]
fn shared_glass_rejects_invalid_panes_and_extends_only_opted_in_kernels() -> Result<(), Error> {
    use oxiview_scene::{BackdropGroup, BlurQuality};
    let mut scene = Scene::new();
    let mut group = BackdropGroup {
        panes: [].into(),
        sigma: 30.,
        quality: BlurQuality::Exact,
    };
    let draw = |g| NodeKind::Draw(Primitive::BackdropGroup(g));
    let root = scene.insert(None, 0, draw(group.clone()))?;
    assert!(!scene.encode(root)?.has_blurs());
    let scale = Affine::new([2., 0., 0., 2., 0., 0.]);
    assert_eq!(group.kernels(scale)[0].radius(), 64);
    group.panes = [
        (Rect::new(4., 1., 25., 28.), CornerRadii::uniform(4.)),
        (Rect::new(3., 3., 19., 31.), CornerRadii::uniform(2.)),
    ]
    .into();
    assert_eq!(group.bounds(), Rect::new(3., 1., 25., 31.));
    group.quality = BlurQuality::Adaptive;
    let kernel = &group.kernels(scale)[0];
    assert_eq!(kernel.radius(), 180);
    assert!((2. * kernel.weights().iter().sum::<f32>() - kernel.weights()[0] - 1.).abs() < 1e-5);
    scene.replace(root, draw(group.clone()))?;
    assert!(scene.encode(root)?.has_blurs());
    group.sigma = 0.;
    scene.replace(root, draw(group.clone()))?;
    assert!(!scene.encode(root)?.has_blurs());
    group.sigma = f64::MAX;
    assert_eq!(group.kernels(scale)[1].radius(), 768);
    group.sigma = f64::NAN;
    assert_eq!(
        scene.replace(root, draw(group.clone())),
        Err(Error::InvalidBlur)
    );
    group.sigma = 10.;
    group.panes = [(Rect::default(), CornerRadii::uniform(-1.))].into();
    assert_eq!(
        scene.replace(root, draw(group)),
        Err(Error::InvalidBackdropMask)
    );
    assert!(!scene.encode(root)?.has_blurs());
    Ok(())
}
