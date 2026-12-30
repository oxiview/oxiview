//! Shared glass workload for Metal presentation and synchronous GPU probes.
//! Each pane filters the previous panes and the track field on one isolated surface.
use super::{Brush, CornerRadii, Primitive, Rect, Size, color, tracks};
use oxiview_scene::{BackdropGroup, BlurQuality};
use std::time::Duration;

#[derive(Clone, Copy, Debug, clap::ValueEnum, PartialEq, Eq)]
#[cfg_attr(
    target_os = "macos",
    derive(serde::Serialize),
    serde(rename_all = "kebab-case")
)]
pub(crate) enum Quality {
    Exact,
    Adaptive,
    DualKawase,
}

impl Quality {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Exact => "exact",
            Self::Adaptive => "adaptive",
            Self::DualKawase => "dual-kawase",
        }
    }

    fn pane(self, rect: Rect, radii: CornerRadii, sigma: f64) -> Primitive {
        let quality = match self {
            Self::Exact => return Primitive::BackdropBlur { rect, radii, sigma },
            Self::Adaptive => BlurQuality::Adaptive,
            Self::DualKawase => BlurQuality::DualKawase,
        };
        // Preserve per-pane sampling. A single group for the entire stack
        // would change the result at overlapping pixels and hide the cost.
        Primitive::BackdropGroup(BackdropGroup {
            panes: [(rect, radii)].into(),
            quality,
            sigma,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(target_os = "macos", derive(serde::Serialize))]
pub(crate) struct Glass {
    pub(crate) quality: Quality,
    pub(crate) layers: u8,
    pub(crate) moving: bool,
    pub(crate) sigma_pt: u8,
}

impl Glass {
    pub(super) fn content(self, size: Size, phase: Duration, objects: u16) -> Vec<Primitive> {
        let phase = if self.moving { phase } else { Duration::ZERO };
        let mut out = tracks(size, phase, objects);
        let radii = CornerRadii::uniform(18.);
        for i in 0..self.layers {
            let offset = f64::from(i) - (f64::from(self.layers) - 1.) * 0.5;
            let x = size.width() / 2. + 6. * offset;
            let y = size.height() / 2. + 4. * offset;
            let rect = Rect::new(x - 240., y - 120., x + 240., y + 120.);
            out.push(self.quality.pane(rect, radii, f64::from(self.sigma_pt)));
            out.push(Primitive::Fill(
                rect,
                radii,
                Brush::Solid(color([152, 194, 241], 12)),
            ));
            out.push(Primitive::Stroke(
                rect,
                radii,
                1.,
                Brush::Solid(color([232, 243, 255], 114)),
            ));
        }
        out
    }
}

#[cfg(any(target_os = "macos", test))]
pub(crate) fn sweep(quality: Quality) -> Vec<Glass> {
    let cases: Vec<_> = [0, 1, 2, 4, 8, 16]
        .into_iter()
        .flat_map(|layers| {
            [false, true].map(|moving| Glass {
                quality,
                layers,
                moving,
                sigma_pt: 16,
            })
        })
        .collect();
    // Reverse and rotate the repeats to spread out high-load cases.
    let mut all = cases.clone();
    all.extend(cases.iter().rev());
    all.extend(cases.iter().cycle().skip(5).take(cases.len()));
    all
}

#[cfg(test)]
mod tests;
