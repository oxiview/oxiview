//! Shared-cursor `2x2` pitch-dark obsidian Bento grid with simultaneous cross-seam rim lighting
//! and `0.0 FPS` idle discipline.

use crate::LuminousLanguage;
use crate::oklch::with_alpha;
use crate::palette::{LuminousAppearance, LuminousPalette, LuminousTypeRole, luminous_text_style};
use oxiview_base::{Color, CornerRadii, Point};
use oxiview_core::{NodeId, NodeSemantics, PointerEventKind, SemanticRole, View, node, text};
use oxiview_style::{
    BackgroundGradient, Edges, FlexDirection, GradientStop, LayoutStyle, Length, Overflow, Style,
};
use std::{cell::RefCell, rc::Rc};

const SEAM_GAP: f64 = 6.0;
const TILE_RADIUS: f64 = 12.0;
const BORDER_GLOW_RADIUS: f64 = 135.0;
const INTERIOR_TINT_RADIUS: f64 = 72.0;

/// Content descriptor for a single tile inside [`CursorGlowingGrid`].
#[derive(Clone, Debug, PartialEq, Eq)]
#[must_use]
pub struct GlowingGridTile {
    /// Monospace index and domain tag (for example `"01 · GPU PASS"`).
    pub tag: String,
    /// Primary tile title (for example `"Vello Compute"`).
    pub title: String,
    /// Secondary technical caption.
    pub subtitle: String,
}

impl GlowingGridTile {
    /// Creates a new tile descriptor.
    pub fn new(
        tag: impl Into<String>,
        title: impl Into<String>,
        subtitle: impl Into<String>,
    ) -> Self {
        Self {
            tag: tag.into(),
            title: title.into(),
            subtitle: subtitle.into(),
        }
    }

    /// Returns the default 4-tile obsidian Bento cluster.
    pub fn defaults() -> [Self; 4] {
        Self::localized_defaults(LuminousLanguage::default())
    }

    fn localized_defaults(lang: LuminousLanguage) -> [Self; 4] {
        [
            Self::new(
                lang.text("01 · GPU PASS", "01 · GPU 通道"),
                lang.text("Vello Compute", "Vello 计算"),
                lang.text("Fine raster + prefix sum", "精细光栅化与前缀和"),
            ),
            Self::new(
                lang.text("02 · TEXT", "02 · 文本"),
                lang.text("Parley Glyph Atlas", "Parley 字形图集"),
                lang.text("HarfBuzz + Swash cache", "HarfBuzz 与 Swash 缓存"),
            ),
            Self::new(
                lang.text("03 · MOTION", "03 · 动效"),
                lang.text("Interruptible Spring", "可中断弹簧动画"),
                lang.text("Velocity-preserving retarget", "切换目标时保持速度"),
            ),
            Self::new(
                lang.text("04 · COLOR", "04 · 色彩"),
                lang.text("OKLCH Optical LUT", "OKLCH 光学查找表"),
                lang.text("Perceptually uniform ramps", "感知均匀的色阶"),
            ),
        ]
    }
}

/// Tight `6pt`-gap `2x2` obsidian Bento cluster whose enclosing container projects pointer
/// coordinates into all four child tiles simultaneously so moving across the seam illuminates
/// adjacent corners in unison with `0.0 FPS` idle cost.
#[derive(Clone)]
#[must_use]
pub struct CursorGlowingGrid {
    palette: LuminousPalette,
    tiles: Option<[GlowingGridTile; 4]>,
    lang: LuminousLanguage,
    container_node: Rc<RefCell<Option<NodeId>>>,
    tile_nodes: Rc<RefCell<[Option<NodeId>; 4]>>,
}

impl CursorGlowingGrid {
    /// Creates a `2x2` cursor-glowing grid populated with the default four optical tiles.
    pub fn new(palette: LuminousPalette) -> Self {
        Self {
            palette,
            tiles: None,
            lang: LuminousLanguage::default(),
            container_node: Rc::new(RefCell::new(None)),
            tile_nodes: Rc::new(RefCell::new([None; 4])),
        }
    }

    /// Creates a `2x2` cursor-glowing grid with custom tile descriptors.
    pub fn with_tiles(palette: LuminousPalette, tiles: [GlowingGridTile; 4]) -> Self {
        Self {
            tiles: Some(tiles),
            ..Self::new(palette)
        }
    }

    /// Sets the language of the default tiles and region label. Custom tiles keep their text.
    pub fn language(mut self, lang: LuminousLanguage) -> Self {
        self.lang = lang;
        self
    }

    /// Returns the mounted enclosing container node identity, if mounted.
    #[must_use]
    pub fn container_node(&self) -> Option<NodeId> {
        *self.container_node.borrow()
    }

    /// Returns the mounted node identities of the four tiles in row-major order.
    #[must_use]
    pub fn tile_nodes(&self) -> [Option<NodeId>; 4] {
        *self.tile_nodes.borrow()
    }

    /// Builds the retained [`View`].
    pub fn view(self) -> View {
        let palette = self.palette;
        let lang = self.lang;
        let container_ref = Rc::clone(&self.container_node);
        let pointer_tiles = Rc::clone(&self.tile_nodes);

        let tile_views: Vec<View> = self
            .tiles
            .unwrap_or_else(|| GlowingGridTile::localized_defaults(lang))
            .into_iter()
            .enumerate()
            .map(|(idx, tile)| {
                let nodes_ref = Rc::clone(&self.tile_nodes);
                node()
                    .style(resting_tile_style(palette))
                    .on_mount(move |id| {
                        if let Ok(mut guard) = nodes_ref.try_borrow_mut() {
                            guard[idx] = Some(id);
                        }
                    })
                    .child(text(
                        tile.tag,
                        luminous_text_style(
                            LuminousTypeRole::MonoMeta,
                            [palette.cyan, palette.iris, palette.emerald, palette.amber][idx],
                        ),
                    ))
                    .child(text(
                        tile.title,
                        luminous_text_style(LuminousTypeRole::CardTitle, palette.text_primary),
                    ))
                    .child(text(
                        tile.subtitle,
                        luminous_text_style(LuminousTypeRole::Body, palette.text_secondary),
                    ))
            })
            .collect();

        let mut iter = tile_views.into_iter();
        let top_row = grid_row(iter.next(), iter.next());
        let bottom_row = grid_row(iter.next(), iter.next());

        node()
            .style(grid_container_style())
            .semantics(NodeSemantics::new(
                SemanticRole::Region,
                lang.text("Cursor Glowing Grid", "光标辉光网格"),
            ))
            .on_mount(move |id| {
                if let Ok(mut guard) = container_ref.try_borrow_mut() {
                    *guard = Some(id);
                }
            })
            .on_pointer(move |event, tree, commands| {
                let Ok(tiles) = pointer_tiles.try_borrow() else {
                    return;
                };
                match event.kind {
                    PointerEventKind::Enter | PointerEventKind::Move => {
                        let global = event.position;
                        for tile_id in tiles.iter().flatten().copied() {
                            if let Ok(bounds) = tree.bounds(tile_id) {
                                let [tx0, ty0, _, _] = bounds.edges();
                                let local = Point::new(global.x() - tx0, global.y() - ty0);
                                crate::pointer::set_style(
                                    tree,
                                    commands,
                                    tile_id,
                                    lit_tile_style(palette, local),
                                );
                            }
                        }
                    }
                    PointerEventKind::Leave | PointerEventKind::Cancel => {
                        let resting = resting_tile_style(palette);
                        for tile_id in tiles.iter().flatten().copied() {
                            crate::pointer::set_style(tree, commands, tile_id, resting.clone());
                        }
                    }
                    PointerEventKind::Down | PointerEventKind::Up => {}
                }
            })
            .child(top_row)
            .child(bottom_row)
    }
}

fn grid_row(left: Option<View>, right: Option<View>) -> View {
    let mut row = node().style(Style {
        border_color: Color::from_rgba8(0, 0, 0, 0),
        layout: LayoutStyle {
            flex_direction: FlexDirection::Row,
            column_gap: Length::Points(SEAM_GAP),
            flex_grow: 1.0,
            ..LayoutStyle::default()
        },
        ..Style::default()
    });
    if let Some(l) = left {
        row = row.child(l);
    }
    if let Some(r) = right {
        row = row.child(r);
    }
    row
}

fn grid_container_style() -> Style {
    Style {
        border_color: Color::from_rgba8(0, 0, 0, 0),
        layout: LayoutStyle {
            flex_direction: FlexDirection::Column,
            row_gap: Length::Points(SEAM_GAP),
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

fn tile_surface_color(palette: LuminousPalette) -> Color {
    match palette.appearance {
        LuminousAppearance::ObsidianDark => Color::from_rgba8(0x0A, 0x0C, 0x11, 0xFF),
        LuminousAppearance::PorcelainLight => palette.obsidian_core,
    }
}

fn resting_tile_style(palette: LuminousPalette) -> Style {
    Style {
        background: tile_surface_color(palette),
        border_color: palette.border_hairline,
        border_radii: CornerRadii::uniform(TILE_RADIUS),
        overflow: Overflow::Clip,
        layout: LayoutStyle {
            flex_direction: FlexDirection::Column,
            flex_grow: 1.0,
            flex_basis: Length::Points(0.0),
            min_height: Length::Points(96.0),
            row_gap: Length::Points(4.0),
            border_width: Edges::all(1.0),
            padding: Edges::all(Length::Points(16.0)),
            ..LayoutStyle::default()
        },
        ..Style::default()
    }
}

fn lit_tile_style(palette: LuminousPalette, local: Point) -> Style {
    let mut style = resting_tile_style(palette);
    style.border_gradient = Some(BackgroundGradient::Radial {
        start_center: local,
        start_radius: 0.0,
        end_center: local,
        end_radius: BORDER_GLOW_RADIUS,
        stops: vec![
            GradientStop {
                position: 0.0,
                color: Color::from_rgba8(0xFF, 0xFF, 0xFF, 0xFF),
            },
            GradientStop {
                position: 0.28,
                color: palette.cyan,
            },
            GradientStop {
                position: 0.58,
                color: palette.iris,
            },
            GradientStop {
                position: 0.82,
                color: with_alpha(palette.iris, 0.0),
            },
        ],
    });
    style.background_gradient = Some(BackgroundGradient::Radial {
        start_center: local,
        start_radius: 0.0,
        end_center: local,
        end_radius: INTERIOR_TINT_RADIUS,
        stops: vec![
            GradientStop {
                position: 0.0,
                color: with_alpha(palette.cyan, 0.10),
            },
            GradientStop {
                position: 0.55,
                color: with_alpha(palette.iris, 0.04),
            },
            GradientStop {
                position: 1.0,
                color: with_alpha(palette.iris, 0.0),
            },
        ],
    });
    style
}
