//! Interactive retained-tree preview. Bitmap captions are example diagnostics,
//! not a framework text API or a replacement for the M4 text milestone.

use oxiview_base::{Color, CornerRadii, Point, Rect, Size};
use oxiview_core::{
    Action as UiAction, FocusPolicy, NodeId, NodeSemantics, PointerEventKind, SemanticRole,
    TextAlign, UiCommands, UiError, UiPointerEvent, UiTree, linear_text_style, node, text,
};
use oxiview_platform::{
    PhysicalSize, PointerButton, SystemPreferences, WindowAttributes, WindowEvent, WindowWaker,
};
use oxiview_render_cpu::{CpuRenderer, Renderer};
use oxiview_scene::{Brush, Clip, NodeKind, Primitive};
use oxiview_style::{
    Alignment, ContentAlignment, Display, Edges, FlexDirection, FlexWrap, LayoutStyle, Length,
    Overflow, Position, Style, StylePatch, Theme, TrackSize,
    linear::{LinearMetrics as M, TypeRole},
};
use oxiview_window::{Application, FrameTiming, LatencyRecord, PaintedScene, Scheduler};
use std::{
    cell::RefCell,
    collections::HashMap,
    error::Error,
    fs::File,
    io::BufWriter,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

const WIDTH: u32 = 1120;
const HEIGHT: u32 = 800;
const DIAGRAM_INK: [u8; 3] = [32, 45, 55];
const ORANGE: [u8; 3] = [238, 150, 91];

fn color([r, g, b]: [u8; 3]) -> Color {
    Color::from_rgba8(r, g, b, 255)
}
fn px(value: f64) -> Length {
    Length::Points(value)
}
fn palette(index: usize) -> [u8; 3] {
    match index % 6 {
        0 => [174, 209, 208],
        1 => [237, 191, 160],
        2 => [204, 197, 229],
        3 => [213, 220, 174],
        4 => [173, 199, 225],
        _ => [232, 181, 185],
    }
}
fn column() -> LayoutStyle {
    LayoutStyle {
        flex_direction: FlexDirection::Column,
        min_width: px(0.0),
        min_height: px(0.0),
        ..Default::default()
    }
}
fn row(height: f64) -> LayoutStyle {
    LayoutStyle {
        height: px(height),
        flex_shrink: 0.0,
        column_gap: px(10.0),
        align_items: Alignment::Center,
        min_width: px(0.0),
        ..Default::default()
    }
}
fn surface(layout: LayoutStyle, background: [u8; 3]) -> Style {
    Style {
        layout,
        background: color(background),
        hit_test: false,
        ..Default::default()
    }
}
fn layout_only(layout: LayoutStyle) -> Style {
    Style {
        layout,
        hit_test: false,
        ..Default::default()
    }
}
fn chrome(
    tree: &mut UiTree,
    parent: NodeId,
    theme: &str,
    layout: LayoutStyle,
) -> Result<NodeId, UiError> {
    tree.mount(
        parent,
        node().theme_type(theme).style_patch(StylePatch {
            layout: layout.into(),
            hit_test: Some(false),
            ..Default::default()
        }),
    )
}
fn panel(tree: &mut UiTree, parent: NodeId, height: Length, grow: f64) -> Result<NodeId, UiError> {
    chrome(
        tree,
        parent,
        "panel",
        LayoutStyle {
            height,
            flex_grow: grow,
            padding: Edges::all(px(18.0)),
            border_width: Edges::all(M::BORDER_WIDTH),
            row_gap: px(M::SPACE_3),
            ..column()
        },
    )
}
fn tile_style(index: usize) -> Style {
    let mut style = surface(
        LayoutStyle {
            width: px(106.0),
            height: px(70.0),
            flex_shrink: 0.0,
            ..Default::default()
        },
        palette(index),
    );
    style.hit_test = true;
    style.border_radii = CornerRadii::uniform(12.0);
    style
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Action {
    Add,
    Remove,
    Wrap,
    Size,
    Layer,
    Reset,
}
#[derive(Clone, Copy)]
enum Role {
    Tile(usize),
    Grid(usize),
    Drag,
}
#[derive(Clone, Copy)]
enum CaptionInk {
    Primary,
    Secondary,
    Diagram,
}
struct Label {
    node: NodeId,
    text: String,
    x: f64,
    y: f64,
    pixel: f64,
    ink: CaptionInk,
}
impl Label {
    fn new(node: NodeId, text: impl Into<String>, pixel: f64, ink: CaptionInk) -> Self {
        Self {
            node,
            text: text.into(),
            x: 0.0,
            y: 0.0,
            pixel,
            ink,
        }
    }
    fn inset(mut self, x: f64, y: f64) -> Self {
        self.x = x;
        self.y = y;
        self
    }
}
struct Drag {
    grab: Point,
}
struct LayoutToggles {
    wrapped: bool,
    wide: bool,
    front: bool,
}

impl Default for LayoutToggles {
    fn default() -> Self {
        Self {
            wrapped: true,
            wide: false,
            front: false,
        }
    }
}

struct DemoState {
    flow: NodeId,
    stage: NodeId,
    draggable: NodeId,
    footer: NodeId,
    tiles: Vec<NodeId>,
    grid_tiles: Vec<NodeId>,
    controls: HashMap<Action, NodeId>,
    roles: HashMap<NodeId, Role>,
    labels: Vec<Label>,
    drag: Option<Drag>,
    pressed: Option<NodeId>,
    toggles: LayoutToggles,
    next_tile: usize,
    last_action: &'static str,
    errors: Vec<String>,
    label_dirty: bool,
}

fn edit(tree: &UiTree, commands: &mut UiCommands, id: NodeId, change: impl FnOnce(&mut Style)) {
    if let Ok(style) = tree.style(id) {
        let mut style = style.clone();
        change(&mut style);
        commands.set_style(id, style);
    }
}
fn contains(rect: Rect, point: Point) -> bool {
    let origin = rect.origin();
    let size = rect.size();
    point.x() >= origin.x()
        && point.y() >= origin.y()
        && point.x() < origin.x() + size.width()
        && point.y() < origin.y() + size.height()
}
impl DemoState {
    fn background(role: Role, hovered: bool, pressed: bool) -> Color {
        let base = match role {
            Role::Tile(index) | Role::Grid(index) => {
                let [r, g, b] = palette(index);
                if pressed {
                    [
                        r.saturating_sub(28),
                        g.saturating_sub(28),
                        b.saturating_sub(28),
                    ]
                } else if hovered {
                    [
                        r.saturating_add(16),
                        g.saturating_add(16),
                        b.saturating_add(16),
                    ]
                } else {
                    [r, g, b]
                }
            }
            Role::Drag => {
                if pressed {
                    [225, 122, 62]
                } else if hovered {
                    [249, 170, 111]
                } else {
                    ORANGE
                }
            }
        };
        color(base)
    }
    fn handle(&mut self, event: &UiPointerEvent, tree: &UiTree, commands: &mut UiCommands) {
        if event.target != event.current_target {
            return;
        }
        let Some(role) = self.roles.get(&event.current_target).copied() else {
            return;
        };
        let id = event.current_target;
        match event.kind {
            PointerEventKind::Enter | PointerEventKind::Leave => {
                let hovered = matches!(event.kind, PointerEventKind::Enter);
                let pressed = self.pressed == Some(id);
                edit(tree, commands, id, |style| {
                    style.background = Self::background(role, hovered, pressed);
                });
            }
            PointerEventKind::Down if event.button == Some(PointerButton::Primary) => {
                self.pressed = Some(id);
                commands.capture(id);
                if matches!(role, Role::Drag) {
                    self.drag = Some(Drag {
                        grab: event.local_position,
                    });
                    self.last_action = "DRAGGING / CAPTURE ACTIVE";
                    self.label_dirty = true;
                }
                edit(tree, commands, id, |style| {
                    style.background = Self::background(role, true, true);
                });
            }
            PointerEventKind::Move if matches!(role, Role::Drag) => {
                if let Some(drag) = &self.drag
                    && let Ok(bounds) = tree.bounds(self.stage)
                {
                    let x = event.position.x() - bounds.origin().x() - drag.grab.x();
                    let y = event.position.y() - bounds.origin().y() - drag.grab.y();
                    edit(tree, commands, id, |style| {
                        style.layout.inset.left = px(x);
                        style.layout.inset.top = px(y);
                    });
                }
            }
            PointerEventKind::Up if event.button == Some(PointerButton::Primary) => {
                let inside = tree
                    .bounds(id)
                    .is_ok_and(|bounds| contains(bounds, event.position));
                let updated_tile = self.pressed == Some(id)
                    && inside
                    && matches!(role, Role::Tile(_) | Role::Grid(_));
                if self.pressed == Some(id) && inside {
                    match role {
                        Role::Tile(_) => {
                            edit(tree, commands, id, |style| {
                                style.layout.width = if style.layout.width == px(106.0) {
                                    px(160.0)
                                } else {
                                    px(106.0)
                                };
                                style.background = Self::background(role, inside, false);
                            });
                            self.last_action = "TILE WIDTH CHANGED";
                            self.label_dirty = true;
                        }
                        Role::Grid(_) => {
                            edit(tree, commands, id, |style| {
                                style.opacity = if style.opacity < 1.0 { 1.0 } else { 0.55 };
                                style.background = Self::background(role, inside, false);
                            });
                            self.last_action = "GRID GROUP OPACITY CHANGED";
                            self.label_dirty = true;
                        }
                        Role::Drag => {}
                    }
                }
                if matches!(role, Role::Drag) {
                    self.drag = None;
                    self.last_action = "DRAG ENDED / CAPTURE RELEASED";
                    self.label_dirty = true;
                }
                self.pressed = None;
                if !updated_tile {
                    edit(tree, commands, id, |style| {
                        style.background = Self::background(role, inside, false);
                    });
                }
            }
            PointerEventKind::Cancel => {
                self.pressed = None;
                self.drag = None;
                self.last_action = "INTERACTION CANCELED";
                self.label_dirty = true;
                edit(tree, commands, id, |style| {
                    style.background = Self::background(role, false, false);
                });
            }
            _ => {}
        }
    }
    fn activate(&mut self, action: Action, tree: &UiTree, commands: &mut UiCommands) {
        match action {
            Action::Add => {
                if self.tiles.len() >= 32 {
                    self.last_action = "PREVIEW LIMIT / 32 TILES";
                } else {
                    let number = self.next_tile;
                    match commands.append(self.flow, tile_style(number)) {
                        Ok(id) => {
                            self.tiles.push(id);
                            self.roles.insert(id, Role::Tile(number));
                            self.labels.push(
                                Label::new(
                                    id,
                                    format!("{:02}", number + 1),
                                    2.0,
                                    CaptionInk::Diagram,
                                )
                                .inset(14.0, 14.0),
                            );
                            self.next_tile += 1;
                            self.last_action = "NODE CREATED AND MOUNTED";
                        }
                        Err(error) => self.errors.push(error.to_string()),
                    }
                }
            }
            Action::Remove => {
                if let Some(id) = self.tiles.pop() {
                    commands.remove(id);
                    self.roles.remove(&id);
                    self.labels.retain(|label| label.node != id);
                    self.last_action = "NODE REMOVED / OLD ID INVALID";
                } else {
                    self.last_action = "FLOW IS EMPTY / ADD A TILE";
                }
            }
            Action::Wrap => {
                self.toggles.wrapped = !self.toggles.wrapped;
                let wrap = if self.toggles.wrapped {
                    FlexWrap::Wrap
                } else {
                    FlexWrap::NoWrap
                };
                edit(tree, commands, self.flow, |style| {
                    style.layout.flex_wrap = wrap;
                });
                self.last_action = if self.toggles.wrapped {
                    "FLEX WRAP ENABLED"
                } else {
                    "FLEX WRAP DISABLED / CLIPPED"
                };
            }
            Action::Size => {
                self.toggles.wide = !self.toggles.wide;
                let width = if self.toggles.wide { 148.0 } else { 106.0 };
                for &id in &self.tiles {
                    edit(tree, commands, id, |style| style.layout.width = px(width));
                }
                self.last_action = "TILE DIMENSIONS UPDATED / REFLOW";
            }
            Action::Layer => {
                self.toggles.front = !self.toggles.front;
                let z = if self.toggles.front { 6 } else { 2 };
                edit(tree, commands, self.draggable, |style| {
                    style.z_index = Some(z);
                });
                self.last_action = if self.toggles.front {
                    "ORANGE LAYER MOVED TO FRONT"
                } else {
                    "ORANGE LAYER MOVED BEHIND BLUE"
                };
            }
            Action::Reset => {
                self.toggles = LayoutToggles::default();
                edit(tree, commands, self.flow, |style| {
                    style.layout.flex_wrap = FlexWrap::Wrap;
                });
                for &id in &self.tiles {
                    edit(tree, commands, id, |style| style.layout.width = px(106.0));
                }
                edit(tree, commands, self.draggable, |style| {
                    style.layout.inset.left = px(34.0);
                    style.layout.inset.top = px(42.0);
                    style.z_index = Some(2);
                });
                self.last_action = "POSITIONS AND LAYOUT RESET";
            }
        }
        self.label_dirty = true;
    }
}

struct LayoutDemo {
    tree: UiTree,
    state: Rc<RefCell<DemoState>>,
    viewport: Size,
    presents: Arc<AtomicU64>,
    trace_input: bool,
}
impl LayoutDemo {
    fn new(presents: Arc<AtomicU64>, trace_input: bool) -> Result<Self, UiError> {
        let mut tree = UiTree::new()?;
        tree.set_theme(
            Theme::from_toml(include_str!("layout_theme.toml"))
                .map_err(|error| UiError::Style(error.to_string()))?,
        )?;
        let root = tree.root();
        tree.set_style(
            root,
            Style {
                layout: LayoutStyle {
                    width: Length::Percent(1.0),
                    height: Length::Percent(1.0),
                    padding: Edges::all(px(24.0)),
                    row_gap: px(16.0),
                    ..column()
                },
                background: tree.linear_palette().canvas,
                hit_test: false,
                ..Default::default()
            },
        )?;
        let mut labels = Vec::new();
        let mut roles = HashMap::new();
        Self::mount_header(&mut tree, root, &mut labels)?;
        let toolbar = chrome(&mut tree, root, "toolbar", row(44.0))?;
        let body = tree.append(
            root,
            layout_only(LayoutStyle {
                flex_grow: 1.0,
                min_height: px(320.0),
                min_width: px(0.0),
                column_gap: px(18.0),
                ..Default::default()
            }),
        )?;
        let left = tree.append(
            body,
            layout_only(LayoutStyle {
                flex_grow: 1.0,
                flex_basis: px(0.0),
                row_gap: px(16.0),
                ..column()
            }),
        )?;
        let (flow, tiles) = Self::mount_flow(&mut tree, left, &mut labels, &mut roles)?;
        let grid_tiles = Self::mount_grid(&mut tree, left, &mut labels, &mut roles)?;
        let right = tree.append(
            body,
            layout_only(LayoutStyle {
                width: px(318.0),
                flex_shrink: 0.0,
                row_gap: px(16.0),
                ..column()
            }),
        )?;
        let (stage, draggable) = Self::mount_layers(&mut tree, right, &mut labels, &mut roles)?;
        Self::mount_blocks(&mut tree, right, &mut labels)?;
        let footer = chrome(&mut tree, root, "toolbar", row(18.0))?;
        let viewport = Size::new(f64::from(WIDTH), f64::from(HEIGHT));
        let state = Rc::new(RefCell::new(DemoState {
            flow,
            stage,
            draggable,
            footer,
            tiles,
            grid_tiles,
            controls: HashMap::new(),
            roles,
            labels,
            drag: None,
            pressed: None,
            toggles: LayoutToggles::default(),
            next_tile: 8,
            last_action: "READY / RESIZE THE WINDOW OR TRY THE CONTROLS",
            errors: Vec::new(),
            label_dirty: false,
        }));
        Self::mount_toolbar(&mut tree, toolbar, &state)?;
        tree.layout(viewport)?;
        Ok(Self {
            tree,
            viewport,
            presents,
            trace_input,
            state,
        })
    }
    fn mount_header(
        tree: &mut UiTree,
        root: NodeId,
        labels: &mut Vec<Label>,
    ) -> Result<(), UiError> {
        let header = tree.append(root, layout_only(row(62.0)))?;
        let title_group = tree.append(
            header,
            layout_only(LayoutStyle {
                flex_grow: 1.0,
                row_gap: px(8.0),
                ..column()
            }),
        )?;
        let title = tree.append(title_group, layout_only(row(25.0)))?;
        labels.push(Label::new(
            title,
            "OXIVIEW / LAYOUT LAB",
            3.0,
            CaptionInk::Primary,
        ));
        let subtitle = tree.append(title_group, layout_only(row(14.0)))?;
        labels.push(Label::new(
            subtitle,
            "ONE TREE. NATIVE PIXELS. LIVE INTERACTION.",
            1.35,
            CaptionInk::Secondary,
        ));
        let badge = chrome(
            tree,
            header,
            "badge",
            LayoutStyle {
                width: px(176.0),
                height: px(34.0),
                flex_shrink: 0.0,
                border_width: Edges::all(M::BORDER_WIDTH),
                ..Default::default()
            },
        )?;
        labels.push(Label::new(badge, "M2 / PREVIEW", 1.65, CaptionInk::Primary).inset(26.0, 11.0));

        Ok(())
    }

    fn mount_flow(
        tree: &mut UiTree,
        left: NodeId,
        labels: &mut Vec<Label>,
        roles: &mut HashMap<NodeId, Role>,
    ) -> Result<(NodeId, Vec<NodeId>), UiError> {
        let flow_panel = panel(tree, left, Length::Auto, 1.0)?;
        let flow_heading = tree.append(flow_panel, layout_only(row(30.0)))?;
        labels.push(Label::new(
            flow_heading,
            "01 / FLEX FLOW",
            2.0,
            CaptionInk::Primary,
        ));
        let mut flow_style = layout_only(LayoutStyle {
            flex_grow: 1.0,
            min_height: px(160.0),
            min_width: px(0.0),
            flex_wrap: FlexWrap::Wrap,
            row_gap: px(12.0),
            column_gap: px(12.0),
            align_content: oxiview_style::ContentAlignment::Start,
            ..Default::default()
        });
        flow_style.overflow = Overflow::Clip;
        let flow = tree.append(flow_panel, flow_style)?;
        let mut tiles = Vec::new();
        for index in 0..8 {
            let id = tree.append(flow, tile_style(index))?;
            roles.insert(id, Role::Tile(index));
            labels.push(
                Label::new(id, format!("{:02}", index + 1), 2.0, CaptionInk::Diagram)
                    .inset(14.0, 14.0),
            );
            tiles.push(id);
        }
        let flow_note = tree.append(flow_panel, layout_only(row(13.0)))?;
        labels.push(Label::new(
            flow_note,
            "HOVER / CLICK TILES / ADD / REMOVE / REFLOW",
            1.2,
            CaptionInk::Secondary,
        ));

        Ok((flow, tiles))
    }

    fn mount_grid(
        tree: &mut UiTree,
        left: NodeId,
        labels: &mut Vec<Label>,
        roles: &mut HashMap<NodeId, Role>,
    ) -> Result<Vec<NodeId>, UiError> {
        let grid_panel = panel(tree, left, px(220.0), 0.0)?;
        let grid_heading = tree.append(grid_panel, layout_only(row(28.0)))?;
        labels.push(Label::new(
            grid_heading,
            "02 / GRID / 1FR 1FR 1FR",
            1.8,
            CaptionInk::Primary,
        ));
        let grid = tree.append(
            grid_panel,
            layout_only(LayoutStyle {
                display: Display::Grid,
                flex_grow: 1.0,
                min_height: px(100.0),
                grid_template_columns: vec![TrackSize::Fr(1.0); 3],
                grid_template_rows: vec![TrackSize::Fr(1.0); 2],
                row_gap: px(10.0),
                column_gap: px(10.0),
                ..Default::default()
            }),
        )?;
        let mut grid_tiles = Vec::new();
        for index in 0..6 {
            let mut style = surface(LayoutStyle::default(), palette(index + 2));
            style.hit_test = true;
            style.border_radii = CornerRadii::uniform(8.0);
            let id = tree.append(grid, style)?;
            roles.insert(id, Role::Grid(index + 2));
            labels.push(
                Label::new(id, format!("FR / {}", index + 1), 1.6, CaptionInk::Diagram)
                    .inset(13.0, 13.0),
            );
            grid_tiles.push(id);
        }

        Ok(grid_tiles)
    }

    fn mount_layers(
        tree: &mut UiTree,
        right: NodeId,
        labels: &mut Vec<Label>,
        roles: &mut HashMap<NodeId, Role>,
    ) -> Result<(NodeId, NodeId), UiError> {
        let layer_panel = panel(tree, right, px(330.0), 0.0)?;
        let layer_heading = tree.append(layer_panel, layout_only(row(28.0)))?;
        labels.push(Label::new(
            layer_heading,
            "03 / LAYERS + CLIP",
            1.8,
            CaptionInk::Primary,
        ));
        let mut stage_style = surface(
            LayoutStyle {
                position: Position::Relative,
                height: px(214.0),
                flex_shrink: 0.0,
                ..Default::default()
            },
            [43, 59, 67],
        );
        stage_style.z_index = Some(0);
        stage_style.overflow = Overflow::Clip;
        stage_style.border_radii = CornerRadii::uniform(13.0);
        let stage = tree.append(layer_panel, stage_style)?;
        for (x, y, width, height, radius, tone, z) in [
            (84.0, 24.0, 142.0, 110.0, 14.0, [126, 175, 174], 1),
            (126.0, 108.0, 142.0, 130.0, 20.0, [158, 174, 216], 3),
        ] {
            let mut style = surface(
                LayoutStyle {
                    position: Position::Absolute,
                    width: px(width),
                    height: px(height),
                    inset: Edges {
                        left: px(x),
                        top: px(y),
                        ..Edges::all(Length::Auto)
                    },
                    ..Default::default()
                },
                tone,
            );
            style.border_radii = CornerRadii::uniform(radius);
            style.z_index = Some(z);
            tree.append(stage, style)?;
        }
        let mut drag_style = surface(
            LayoutStyle {
                position: Position::Absolute,
                width: px(132.0),
                height: px(96.0),
                inset: Edges {
                    left: px(34.0),
                    top: px(42.0),
                    ..Edges::all(Length::Auto)
                },
                ..Default::default()
            },
            ORANGE,
        );
        drag_style.border_radii = CornerRadii::uniform(15.0);
        drag_style.z_index = Some(2);
        drag_style.hit_test = true;
        let draggable = tree.append(stage, drag_style)?;
        roles.insert(draggable, Role::Drag);
        let layer_note = tree.append(layer_panel, layout_only(row(16.0)))?;
        labels.push(Label::new(
            layer_note,
            "DRAG ORANGE / TOGGLE LAYER",
            1.2,
            CaptionInk::Secondary,
        ));

        Ok((stage, draggable))
    }

    fn mount_blocks(
        tree: &mut UiTree,
        right: NodeId,
        labels: &mut Vec<Label>,
    ) -> Result<(), UiError> {
        let block_panel = panel(tree, right, Length::Auto, 1.0)?;
        let block_heading = tree.append(block_panel, layout_only(row(25.0)))?;
        labels.push(Label::new(
            block_heading,
            "04 / BLOCK FLOW",
            1.8,
            CaptionInk::Primary,
        ));
        let block = tree.append(
            block_panel,
            layout_only(LayoutStyle {
                display: Display::Block,
                flex_grow: 1.0,
                min_height: px(100.0),
                ..Default::default()
            }),
        )?;
        for (index, ratio) in [0.95, 0.67, 0.82].into_iter().enumerate() {
            let mut style = surface(
                LayoutStyle {
                    height: px(24.0),
                    width: Length::Percent(ratio),
                    margin: Edges {
                        top: px(7.0),
                        bottom: px(7.0),
                        ..Edges::all(px(0.0))
                    },
                    ..Default::default()
                },
                palette(index + 3),
            );
            style.border_radii = CornerRadii::uniform(6.0);
            tree.append(block, style)?;
        }
        Ok(())
    }

    fn mount_toolbar(
        tree: &mut UiTree,
        toolbar: NodeId,
        state: &Rc<RefCell<DemoState>>,
    ) -> Result<(), UiError> {
        let palette = tree.linear_palette();
        for (action, id, caption, width) in [
            (Action::Add, "layout.add", "+ Add", 104.0),
            (Action::Remove, "layout.remove", "- Remove", 126.0),
            (Action::Wrap, "layout.wrap", "Wrap", 104.0),
            (Action::Size, "layout.resize", "Resize", 110.0),
            (Action::Layer, "layout.layer", "Layer", 104.0),
            (Action::Reset, "layout.reset", "Reset", 104.0),
        ] {
            let primary = action == Action::Add;
            let (face, label, ink) = if primary {
                ("primary", "primary_label", palette.on_accent)
            } else {
                ("button", "button_label", palette.text_primary)
            };
            let mut text_style = linear_text_style(TypeRole::LabelLg, ink);
            text_style.align = TextAlign::Center;
            let label = text(caption, text_style)
                .style(layout_only(LayoutStyle {
                    width: Length::Percent(1.0),
                    ..Default::default()
                }))
                .theme_type(label);
            let target = Rc::clone(state);
            let control = tree.mount(
                toolbar,
                node()
                    .theme_type(face)
                    .style_patch(StylePatch {
                        layout: LayoutStyle {
                            width: px(width),
                            height: px(40.0),
                            flex_shrink: 0.0,
                            border_width: Edges::all(M::BORDER_WIDTH),
                            justify_content: ContentAlignment::Center,
                            align_items: Alignment::Center,
                            ..column()
                        }
                        .into(),
                        ..Default::default()
                    })
                    .focusable(FocusPolicy::Tab)
                    .semantics(NodeSemantics::new(SemanticRole::Button, caption))
                    .on_action(UiAction::new(id, caption), move |_, tree, commands| {
                        target.borrow_mut().activate(action, tree, commands);
                    })
                    .activate_with(id)
                    .child(label),
            )?;
            state.borrow_mut().controls.insert(action, control);
        }
        Ok(())
    }

    fn refresh_canvas(&mut self) -> Result<bool, UiError> {
        let root = self.tree.root();
        let background = self.tree.linear_palette().canvas;
        let style = self.tree.style(root)?;
        if style.background == background {
            return Ok(false);
        }
        self.tree.set_style(
            root,
            Style {
                background,
                ..style.clone()
            },
        )?;
        Ok(true)
    }
    #[expect(
        clippy::print_stderr,
        reason = "this command reports its results and errors to the terminal"
    )]
    fn input(&mut self, event: &WindowEvent) -> Result<bool, oxiview_window::Error> {
        if let WindowEvent::Resized {
            physical_size,
            scale_factor,
            ..
        } = event
        {
            self.viewport = Size::new(
                f64::from(physical_size.width) / scale_factor,
                f64::from(physical_size.height) / scale_factor,
            );
        }
        let draggable = self.state.borrow().draggable;
        let mut drag_events = Vec::new();
        let result = self
            .tree
            .dispatch(event, self.viewport, |event, tree, commands| {
                if self.trace_input
                    && event.target == draggable
                    && event.current_target == draggable
                {
                    drag_events.push(event.kind);
                }
                self.state.borrow_mut().handle(event, tree, commands);
            })
            .map_err(application_error)?;
        if self.trace_input
            && matches!(
                event,
                WindowEvent::PointerMoved { .. }
                    | WindowEvent::PointerButton { .. }
                    | WindowEvent::PointerLeft { .. }
                    | WindowEvent::PointerInterrupted { .. }
                    | WindowEvent::ActivationChanged { .. }
                    | WindowEvent::VisibilityChanged { .. }
                    | WindowEvent::Resized { .. }
                    | WindowEvent::Destroyed
            )
        {
            eprintln!(
                "layout-input {event:?} viewport={:?} drag_events={drag_events:?} captured={} hovered={}",
                self.viewport,
                self.tree.capture_holder() == Some(draggable),
                self.tree.hover_target() == Some(draggable),
            );
        }
        let canvas_changed =
            matches!(event, WindowEvent::PreferencesChanged { .. }) && self.refresh_canvas()?;
        let mut state = self.state.borrow_mut();
        for report in result.reports {
            for outcome in report.outcomes {
                if let Err(error) = outcome.result {
                    state.errors.push(format!(
                        "batch {} command {}: {error}",
                        report.batch, outcome.sequence
                    ));
                }
            }
        }
        for error in state.errors.drain(..) {
            eprintln!("layout-preview: {error}");
        }
        let label_changed = std::mem::take(&mut state.label_dirty);
        Ok(result.changed || label_changed || canvas_changed)
    }
    fn compose(
        &mut self,
        size: PhysicalSize,
        scale: f64,
    ) -> Result<PaintedScene, oxiview_window::Error> {
        self.viewport = Size::new(
            f64::from(size.width) / scale,
            f64::from(size.height) / scale,
        );
        let mut painted = self
            .tree
            .paint(self.viewport, scale)
            .map_err(application_error)?;
        let state = self.state.borrow();
        let palette = self.tree.linear_palette();
        let diagram_ink = color(DIAGRAM_INK);
        for label in &state.labels {
            if let Ok(bounds) = self.tree.bounds(label.node) {
                let clip = if state.tiles.contains(&label.node) {
                    self.tree.bounds(state.flow).ok()
                } else {
                    None
                };
                let ink = match label.ink {
                    CaptionInk::Primary => palette.text_primary,
                    CaptionInk::Secondary => palette.text_secondary,
                    CaptionInk::Diagram => diagram_ink,
                };
                caption(&mut painted, bounds, clip, label, ink).map_err(application_error)?;
            }
        }
        let footer_text = format!(
            "{:02} FLOW NODES  /  {}",
            state.tiles.len(),
            state.last_action
        );
        let footer = Label::new(state.footer, footer_text, 1.2, CaptionInk::Secondary);
        if let Ok(bounds) = self.tree.bounds(state.footer) {
            caption(&mut painted, bounds, None, &footer, palette.text_secondary)
                .map_err(application_error)?;
        }
        Ok(painted)
    }
}
fn application_error(error: impl std::fmt::Display) -> oxiview_window::Error {
    oxiview_window::Error::Application(error.to_string())
}
impl Application for LayoutDemo {
    fn initialize_preferences(
        &mut self,
        preferences: SystemPreferences,
    ) -> Result<(), oxiview_window::Error> {
        self.tree.set_system_preferences(preferences)?;
        self.refresh_canvas()?;
        Ok(())
    }

    fn event(
        &mut self,
        event: &WindowEvent,
        scheduler: &mut Scheduler,
        _: &WindowWaker,
    ) -> Result<(), oxiview_window::Error> {
        if self.input(event)? {
            scheduler.invalidate();
        }
        scheduler.set_ui_frame_demand(self.tree.frame_demand());
        Ok(())
    }
    fn paint(
        &mut self,
        _: FrameTiming,
        size: PhysicalSize,
        scale: f64,
    ) -> Result<PaintedScene, oxiview_window::Error> {
        self.compose(size, scale)
    }
    fn presented(&mut self, _: Option<LatencyRecord>) {
        self.presents.fetch_add(1, Ordering::SeqCst);
    }
}

fn caption(
    painted: &mut PaintedScene,
    bounds: Rect,
    enclosing_clip: Option<Rect>,
    label: &Label,
    ink: Color,
) -> Result<(), oxiview_scene::Error> {
    let index = painted.scene.children(Some(painted.root))?.len();
    let clip_bounds = if let Some(parent) = enclosing_clip {
        let left = bounds.origin().x().max(parent.origin().x());
        let top = bounds.origin().y().max(parent.origin().y());
        let right = (bounds.origin().x() + bounds.size().width())
            .min(parent.origin().x() + parent.size().width());
        let bottom = (bounds.origin().y() + bounds.size().height())
            .min(parent.origin().y() + parent.size().height());
        if right <= left || bottom <= top {
            return Ok(());
        }
        Rect::new(left, top, right, bottom)
    } else {
        bounds
    };
    let clip = painted.scene.insert(
        Some(painted.root),
        index,
        NodeKind::Clip(Clip::Rect(clip_bounds)),
    )?;
    let origin = bounds.origin();
    let mut draw_index = 0;
    for (letter, character) in label.text.chars().enumerate() {
        let x = origin.x() + label.x + letter as f64 * 6.0 * label.pixel;
        if x >= origin.x() + bounds.size().width() {
            break;
        }
        for (row, bits) in glyph(character).into_iter().enumerate() {
            let mut column = 0;
            while column < 5 {
                if bits & (1 << (4 - column)) == 0 {
                    column += 1;
                    continue;
                }
                let start = column;
                while column < 5 && bits & (1 << (4 - column)) != 0 {
                    column += 1;
                }
                let y = origin.y() + label.y + row as f64 * label.pixel;
                painted.scene.insert(
                    Some(clip),
                    draw_index,
                    NodeKind::Draw(Primitive::Fill(
                        Rect::new(
                            x + f64::from(start) * label.pixel,
                            y,
                            x + f64::from(column) * label.pixel,
                            y + label.pixel,
                        ),
                        CornerRadii::uniform(0.0),
                        Brush::Solid(ink),
                    )),
                )?;
                draw_index += 1;
            }
        }
    }
    Ok(())
}
fn glyph(character: char) -> [u8; 7] {
    match character.to_ascii_uppercase() {
        'A' => [14, 17, 17, 31, 17, 17, 17],
        'B' => [30, 17, 17, 30, 17, 17, 30],
        'C' => [14, 17, 16, 16, 16, 17, 14],
        'D' => [30, 17, 17, 17, 17, 17, 30],
        'E' => [31, 16, 16, 30, 16, 16, 31],
        'F' => [31, 16, 16, 30, 16, 16, 16],
        'G' => [14, 17, 16, 23, 17, 17, 15],
        'H' => [17, 17, 17, 31, 17, 17, 17],
        'I' => [14, 4, 4, 4, 4, 4, 14],
        'J' => [7, 2, 2, 2, 18, 18, 12],
        'K' => [17, 18, 20, 24, 20, 18, 17],
        'L' => [16, 16, 16, 16, 16, 16, 31],
        'M' => [17, 27, 21, 21, 17, 17, 17],
        'N' => [17, 25, 25, 21, 19, 19, 17],
        'O' => [14, 17, 17, 17, 17, 17, 14],
        'P' => [30, 17, 17, 30, 16, 16, 16],
        'Q' => [14, 17, 17, 17, 21, 18, 13],
        'R' => [30, 17, 17, 30, 20, 18, 17],
        'S' => [15, 16, 16, 14, 1, 1, 30],
        'T' => [31, 4, 4, 4, 4, 4, 4],
        'U' => [17, 17, 17, 17, 17, 17, 14],
        'V' => [17, 17, 17, 17, 17, 10, 4],
        'W' => [17, 17, 17, 21, 21, 21, 10],
        'X' => [17, 17, 10, 4, 10, 17, 17],
        'Y' => [17, 17, 10, 4, 4, 4, 4],
        'Z' => [31, 1, 2, 4, 8, 16, 31],
        '0' => [14, 17, 19, 21, 25, 17, 14],
        '1' => [4, 12, 4, 4, 4, 4, 14],
        '2' => [14, 17, 1, 2, 4, 8, 31],
        '3' => [30, 1, 1, 14, 1, 1, 30],
        '4' => [2, 6, 10, 18, 31, 2, 2],
        '5' => [31, 16, 16, 30, 1, 1, 30],
        '6' => [14, 16, 16, 30, 17, 17, 14],
        '7' => [31, 1, 2, 4, 8, 8, 8],
        '8' => [14, 17, 17, 14, 17, 17, 14],
        '9' => [14, 17, 17, 15, 1, 1, 14],
        '/' => [1, 1, 2, 4, 8, 16, 16],
        '+' => [0, 4, 4, 31, 4, 4, 0],
        '-' => [0, 0, 0, 31, 0, 0, 0],
        '.' => [0, 0, 0, 0, 0, 12, 12],
        ':' => [0, 12, 12, 0, 12, 12, 0],
        _ => [0; 7],
    }
}

fn write_image(
    demo: &mut LayoutDemo,
    width: u32,
    height: u32,
    scale: f64,
    path: &Path,
) -> Result<(), Box<dyn Error>> {
    let painted = demo.compose(PhysicalSize { width, height }, scale)?;
    let image = CpuRenderer.render(
        &painted.scene,
        painted.root,
        oxiview_scene::PixelSize { width, height },
    )?;
    let mut encoder = png::Encoder::new(BufWriter::new(File::create(path)?), width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(image.pixels())?;
    writer.finish()?;
    Ok(())
}
fn center(rect: Rect) -> Point {
    Point::new(
        rect.origin().x() + rect.size().width() / 2.0,
        rect.origin().y() + rect.size().height() / 2.0,
    )
}
fn click(demo: &mut LayoutDemo, action: Action, clock: &mut u64) -> Result<(), Box<dyn Error>> {
    demo.tree.layout(demo.viewport)?;
    let id = *demo
        .state
        .borrow()
        .controls
        .get(&action)
        .ok_or("missing preview control")?;
    let position = center(demo.tree.bounds(id)?);
    *clock += 1;
    demo.input(&WindowEvent::PointerMoved {
        position,
        timestamp: Duration::from_millis(*clock),
    })?;
    for pressed in [true, false] {
        *clock += 1;
        demo.input(&WindowEvent::PointerButton {
            button: PointerButton::Primary,
            pressed,
            position,
            timestamp: Duration::from_millis(*clock),
        })?;
    }
    Ok(())
}
fn exercise(demo: &mut LayoutDemo) -> Result<(), Box<dyn Error>> {
    let mut clock = 10;
    let count = demo.state.borrow().tiles.len();
    click(demo, Action::Add, &mut clock)?;
    let added = *demo
        .state
        .borrow()
        .tiles
        .last()
        .ok_or("add produced no node")?;
    if demo.state.borrow().tiles.len() != count + 1 || !demo.tree.contains(added) {
        return Err("add did not mount a live node".into());
    }
    click(demo, Action::Remove, &mut clock)?;
    if demo.state.borrow().tiles.len() != count || demo.tree.contains(added) {
        return Err("remove did not invalidate node identity".into());
    }
    click(demo, Action::Wrap, &mut clock)?;
    if demo.tree.style(demo.state.borrow().flow)?.layout.flex_wrap != FlexWrap::NoWrap {
        return Err("wrap toggle did not apply".into());
    }
    click(demo, Action::Wrap, &mut clock)?;
    click(demo, Action::Size, &mut clock)?;
    demo.tree.layout(demo.viewport)?;
    if let Some(&first) = demo.state.borrow().tiles.first()
        && demo.tree.bounds(first)?.size().width() < 140.0
    {
        return Err("tile resize did not reach layout".into());
    }
    let first = *demo
        .state
        .borrow()
        .grid_tiles
        .first()
        .ok_or("grid fixture missing")?;
    let fourth = *demo
        .state
        .borrow()
        .grid_tiles
        .get(3)
        .ok_or("grid fixture missing")?;
    let a = demo.tree.bounds(first)?;
    let b = demo.tree.bounds(fourth)?;
    if b.origin().y() <= a.origin().y() || (a.origin().x() - b.origin().x()).abs() > 0.1 {
        return Err("grid did not produce two aligned rows".into());
    }
    let drag = demo.state.borrow().draggable;
    let before = demo.tree.bounds(drag)?;
    let start = Point::new(before.origin().x() + 18.0, before.origin().y() + 18.0);
    demo.input(&WindowEvent::PointerButton {
        button: PointerButton::Primary,
        pressed: true,
        position: start,
        timestamp: Duration::from_millis(100),
    })?;
    if demo.tree.capture_holder() != Some(drag) {
        return Err("drag failed to acquire capture".into());
    }
    let end = Point::new(start.x() + 62.0, start.y() + 34.0);
    demo.input(&WindowEvent::PointerMoved {
        position: end,
        timestamp: Duration::from_millis(101),
    })?;
    demo.input(&WindowEvent::PointerButton {
        button: PointerButton::Primary,
        pressed: false,
        position: end,
        timestamp: Duration::from_millis(102),
    })?;
    demo.tree.layout(demo.viewport)?;
    if demo.tree.capture_holder().is_some()
        || demo.tree.bounds(drag)?.origin().x() <= before.origin().x()
    {
        return Err("drag did not move and release capture".into());
    }
    click(demo, Action::Layer, &mut clock)?;
    if demo.tree.style(drag)?.z_index != Some(6) {
        return Err("layer toggle did not change z-index".into());
    }
    let position = Point::new(12.0, 12.0);
    demo.input(&WindowEvent::PointerMoved {
        position,
        timestamp: Duration::from_millis(200),
    })?;
    // Complete the requested preparation before checking a genuinely idle tree.
    let _ = demo.tree.paint(demo.viewport, 1.0)?;
    for tick in 201..211 {
        if demo.input(&WindowEvent::PointerMoved {
            position,
            timestamp: Duration::from_millis(tick),
        })? {
            return Err("unchanged pointer input requested redraw".into());
        }
    }
    Ok(())
}
#[expect(
    clippy::print_stdout,
    reason = "this command reports its results and errors to the terminal"
)]
pub(super) fn run(
    headless: bool,
    trace_input: bool,
    presents: Arc<AtomicU64>,
) -> Result<bool, Box<dyn Error>> {
    if headless {
        let mut demo = LayoutDemo::new(presents.clone(), trace_input)?;
        let directory =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/xtask/m2-preview");
        std::fs::create_dir_all(&directory)?;
        write_image(
            &mut demo,
            WIDTH,
            HEIGHT,
            1.0,
            &directory.join("initial.png"),
        )?;
        exercise(&mut demo)?;
        write_image(
            &mut demo,
            WIDTH,
            HEIGHT,
            1.0,
            &directory.join("interacted.png"),
        )?;
        write_image(&mut demo, 880, 760, 1.0, &directory.join("resized.png"))?;
        presents.fetch_add(3, Ordering::SeqCst);
        println!(
            "M2 preview checks passed: add/remove, stale identity, wrap, resize, grid, capture drag, z-index, unchanged-input redraw suppression."
        );
        println!("Preview images: {}", directory.display());
        return Ok(true);
    }
    #[cfg(target_os = "macos")]
    {
        println!(
            "M2 preview: use ADD/REMOVE/WRAP/RESIZE/LAYER/RESET; hover or click tiles; drag the orange tile across the clip or outside the window."
        );
        oxiview_app::run_macos(
            oxiview_platform_macos::MacOsPlatform::default(),
            WindowAttributes {
                title: "oxiview — M2 Layout Lab".into(),
                logical_size: Size::new(f64::from(WIDTH), f64::from(HEIGHT)),
                resize_timeout: Duration::from_millis(250),
            },
            move || LayoutDemo::new(presents, trace_input).map_err(application_error),
        )?;
        Ok(true)
    }
    #[cfg(not(target_os = "macos"))]
    Err(
        "native M2 preview currently requires macOS; use --layout-demo --headless on other hosts"
            .into(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxiview_platform::{KeyCode, SystemAppearance};
    use oxiview_style::linear::LinearPalette;

    #[test]
    fn preview_actions_use_live_nodes_and_capture() -> Result<(), Box<dyn Error>> {
        let mut demo = LayoutDemo::new(Arc::new(AtomicU64::new(0)), false)?;
        exercise(&mut demo)
    }

    #[test]
    fn toolbar_follows_live_appearance_and_keeps_keyboard_activation() -> Result<(), Box<dyn Error>>
    {
        let mut demo = LayoutDemo::new(Arc::new(AtomicU64::new(0)), false)?;
        let (add, remove, tile) = {
            let state = demo.state.borrow();
            (
                state.controls[&Action::Add],
                state.controls[&Action::Remove],
                state.tiles[0],
            )
        };
        let tile_style = demo.tree.style(tile)?.clone();
        let light = LinearPalette::light();
        let dark = LinearPalette::dark();
        assert_eq!(demo.tree.style(add)?.background, light.accent);
        assert_eq!(demo.tree.style(remove)?.background, light.elevated);

        let position = center(demo.tree.bounds(remove)?);
        demo.input(&WindowEvent::PointerMoved {
            position,
            timestamp: Duration::from_millis(1),
        })?;
        assert_eq!(demo.tree.style(remove)?.background, light.container);
        assert_eq!(demo.tree.style(remove)?.border_color, light.border_strong);
        assert!(demo.input(&WindowEvent::PreferencesChanged {
            preferences: SystemPreferences {
                appearance: Some(SystemAppearance::Dark),
                ..Default::default()
            },
        })?);
        assert_eq!(demo.tree.style(demo.tree.root())?.background, dark.canvas);
        assert_eq!(demo.tree.style(remove)?.background, dark.container);
        assert_eq!(demo.tree.style(remove)?.border_color, dark.border_strong);
        assert_eq!(demo.tree.style(tile)?, &tile_style);

        let previous = demo.state.borrow().tiles.len();
        for (code, pressed, time) in [
            (KeyCode::Tab, true, 2),
            (KeyCode::Tab, false, 3),
            (KeyCode::Space, true, 4),
        ] {
            demo.input(&WindowEvent::Key {
                code,
                logical: code.us_logical_key(),
                modifiers: Default::default(),
                pressed,
                repeat: false,
                timestamp: Duration::from_millis(time),
            })?;
        }
        assert_eq!(demo.tree.focused_node(), Some(add));
        let interaction = demo.tree.interaction_state(add)?;
        assert!(interaction.focused && interaction.pressed);
        assert_eq!(demo.state.borrow().tiles.len(), previous);
        demo.input(&WindowEvent::Key {
            code: KeyCode::Space,
            logical: KeyCode::Space.us_logical_key(),
            modifiers: Default::default(),
            pressed: false,
            repeat: false,
            timestamp: Duration::from_millis(5),
        })?;
        assert_eq!(demo.state.borrow().tiles.len(), previous + 1);
        assert!(!demo.tree.interaction_state(add)?.pressed);
        Ok(())
    }
}
