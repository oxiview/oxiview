//! Resolves image destinations and rounded content-box clips in node-local logical points.

use super::ImageFit;
use oxiview_base::{CornerRadii, Point, Rect, RgbaImage, Size};
use oxiview_layout::LayoutBox;
use oxiview_scene::Clip;

pub(super) struct ImagePlacement {
    pub(super) target: Rect,
    pub(super) clip: Option<Clip>,
}

pub(super) fn intrinsic_size(source: &RgbaImage, scale: f64) -> Size {
    Size::new(
        f64::from(source.width()) / scale,
        f64::from(source.height()) / scale,
    )
}

pub(super) fn placement(
    layout: LayoutBox,
    radii: CornerRadii,
    fit: ImageFit,
    intrinsic: Size,
) -> Option<ImagePlacement> {
    let left = layout.border.left + layout.padding.left;
    let top = layout.border.top + layout.padding.top;
    let right = layout.border.right + layout.padding.right;
    let bottom = layout.border.bottom + layout.padding.bottom;
    let content = Rect::new(
        left,
        top,
        layout.size.width() - right,
        layout.size.height() - bottom,
    );
    let size = content.size();
    if size.width() <= 0.0
        || size.height() <= 0.0
        || intrinsic.width() <= 0.0
        || intrinsic.height() <= 0.0
    {
        return None;
    }
    let target = fitted_rect(content, intrinsic, fit);
    let clip = (fit == ImageFit::Cover || radii != CornerRadii::default()).then(|| {
        let [tl, tr, br, bl] = normalized_radii(layout.size, radii).values();
        let inner = CornerRadii::new(
            (tl - left.max(top)).max(0.0),
            (tr - right.max(top)).max(0.0),
            (br - right.max(bottom)).max(0.0),
            (bl - left.max(bottom)).max(0.0),
        );
        Clip::RoundedRect(content, normalized_radii(size, inner))
    });
    Some(ImagePlacement { target, clip })
}

fn fitted_rect(content: Rect, intrinsic: Size, fit: ImageFit) -> Rect {
    if fit == ImageFit::Fill {
        return content;
    }
    let size = content.size();
    let aspect = intrinsic.width() / intrinsic.height();
    let width_limits_contain = size.width() <= size.height() * aspect;
    let fitted = if fit == ImageFit::ScaleDown
        && intrinsic.width() <= size.width()
        && intrinsic.height() <= size.height()
    {
        intrinsic
    } else if width_limits_contain != (fit == ImageFit::Cover) {
        Size::new(size.width(), size.width() / aspect)
    } else {
        Size::new(size.height() * aspect, size.height())
    };
    let x = content.origin().x() + (size.width() - fitted.width()) / 2.0;
    let y = content.origin().y() + (size.height() - fitted.height()) / 2.0;
    Rect::from_origin_size(Point::new(x, y), fitted)
}

fn normalized_radii(size: Size, radii: CornerRadii) -> CornerRadii {
    let [a, b, c, d] = radii.values();
    let mut factor: f64 = 1.0;
    for (length, sum) in [
        (size.width(), a + b),
        (size.height(), b + c),
        (size.width(), c + d),
        (size.height(), d + a),
    ] {
        if sum > 0.0 {
            factor = factor.min(length / sum);
        }
    }
    CornerRadii::new(a * factor, b * factor, c * factor, d * factor)
}
