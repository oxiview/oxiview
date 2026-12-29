// Full frames from the examples’ CPU renderers and checked-in pixel snapshots.
// Rust and .oxi excerpts come from the indicated files in the same workspace.
export const examples = [
  {
    id: "example-luminous-precision",
    section: "examples",
    title: "Luminous Precision",
    titleZh: "Luminous Precision 光学工作台",
    description: "Scrub a simulated telemetry stream, send pulses through a signal graph, and compare frosted and clear glass over a mountain landscape.",
    descriptionZh: "拖动时间窗查看模拟遥测数据，在信号图中发射脉冲，再用同一片山景对比磨砂与清透玻璃。",
    image: "assets/examples/luminous-precision.webp",
    source: "examples/luminous-precision",
    command: "cargo run --release -p luminous-precision",
    group: "Showcases",
    groupZh: "精选展示",
    live: "luminous",
    rustSource: "examples/luminous-precision/src/stage_view/grid.rs",
    rust: `let lang = state.lang();
let chart = LuminousTelemetryChart::new(p, state.chart_playback.enabled)
    .language(lang)
    .waveform();
let chart_handle = chart.handle();
*state.handles.telemetry.borrow_mut() = Some(chart_handle);
let chart = chart.view();`,
  },
  {
    id: "example-oxiview-ui-design",
    section: "examples",
    title: "Linear Precision",
    titleZh: "Linear Precision 设计指南",
    description: "Try the controls, compare Rust and .oxi implementations, and explore workflows for forms, data tables and dialogs.",
    descriptionZh: "试用控件，对照 Rust 与 .oxi 的实现，再体验表单校验、数据表格和对话框的交互流程。",
    image: "assets/examples/oxiview-ui-design.webp",
    source: "examples/oxiview-ui-design",
    command: "cargo run --release -p oxiview-ui-design",
    group: "Showcases",
    groupZh: "精选展示",
    rustSource: "examples/oxiview-ui-design/src/shell.rs",
    rust: `let split = SplitPane::horizontal(ratio, nav, document)
    .min_first(204.)
    .min_second(660.)
    .default_ratio(0.195)
    .label("Navigation width")
    .view()
    .grow();`,
  },
  {
    id: "example-widget-gallery",
    section: "examples",
    title: "Widget Gallery",
    titleZh: "控件画廊",
    description: "Validate a workspace name, toggle row numbers and scroll through 120 records in a virtual list.",
    descriptionZh: "输入工作区名称查看校验反馈，切换行号，在虚拟列表中浏览 120 条记录。",
    image: "assets/examples/widget-gallery.webp",
    source: "examples/widget-gallery",
    command: "cargo run --release -p widget-gallery",
    group: "Showcases",
    groupZh: "精选展示",
    live: "widgets",
    rustSource: "examples/widget-gallery/src/lib.rs",
    rust: `let labels = view::Labels::new(deterministic);
let nodes = view::mount(tree, &controls, &labels, signals)?;
let mut records = VirtualList::new(ROW_HEIGHT, 2).map_err(app_error)?;
records.set_rows(1..=count as u64).map_err(app_error)?;`,
  },
  {
    id: "example-desktop-workbench",
    section: "examples",
    title: "Desktop Workbench",
    titleZh: "桌面工作台",
    description: "Open two project windows, drop in files and move text or PNG images between projects using the clipboard.",
    descriptionZh: "在两个项目窗口中拖入文件，通过剪贴板在项目之间传递文字和 PNG 图片。",
    image: "assets/examples/desktop-workbench.webp",
    source: "examples/desktop-workbench",
    command: "cargo run --release -p desktop-workbench",
    group: "Apps",
    groupZh: "应用",
    rustSource: "examples/desktop-workbench/src/main.rs",
    rust: `fn native(mode: ThreadMode) -> Result<()> {
    oxiview::run_multi_window(Workspace::new(mode, None).windows())?;
    Ok(())
}`,
  },
  {
    id: "example-markdown-editor-oxi",
    section: "examples",
    title: "Markdown Editor",
    titleZh: "Markdown 编辑器",
    description: "Edit Markdown alongside a live preview of tables, Mermaid diagrams and LaTeX. Find and replace text without leaving the editor.",
    descriptionZh: "左侧编辑 Markdown，右侧实时预览表格、Mermaid 图和 LaTeX 公式。可直接在编辑器中查找并替换文字。",
    image: "assets/examples/markdown-editor-oxi.webp",
    source: "examples/markdown-editor-oxi",
    command: "cargo run --release -p markdown-editor-oxi",
    group: "Apps",
    groupZh: "应用",
    rustSource: "examples/markdown-editor-oxi/src/app.rs",
    rust: `let id = ui
    .source
    .node()
    .ok_or_else(|| error("Source did not mount"))?;
tree.set_focus_return_target(ui.slots.guard.get()?, Some(id))?;
tree.set_focus_return_target(ui.slots.find.get()?, Some(id))?;
tree.focus(id)?;`,
    oxiSource: "examples/markdown-editor-oxi/src/screen.oxi",
    oxi: `<Node style_patch={workspace_patch()}>
    {source_pane(&ui)}
    {preview_pane(&ui)}
</Node>`,
  },
  {
    id: "example-log-viewer-oxi",
    section: "examples",
    title: "Log Viewer",
    titleZh: "日志查看器",
    description: "Filter 100,000 sample records or follow a growing log file on macOS. Switch to the table to select and copy a range of cells.",
    descriptionZh: "在 macOS 上筛选 10 万条示例日志，或跟踪不断写入的日志文件。切换到表格后可以框选并复制单元格。",
    image: "assets/examples/log-viewer-oxi.webp",
    source: "examples/log-viewer-oxi",
    command: "cargo run --release -p log-viewer-oxi",
    group: "Apps",
    groupZh: "应用",
    rustSource: "examples/log-viewer-oxi/src/app.rs",
    rust: `let list = VirtualList::new(view::LIST_HEIGHT, 3).map_err(error)?;
let mut table =
    VirtualTable::new(view::TABLE_HEIGHT, view::HEADER_HEIGHT, 3, 1).map_err(error)?;`,
    oxiSource: "examples/log-viewer-oxi/src/screen.oxi",
    oxi: `pub(crate) view screen(ui: Ui, inputs: Inputs) {
    <Node theme_type={CANVAS} style_patch={shell_patch()}>
        {toolbar(&ui)}
        {filters(&ui, inputs.mode)}
        {collection(&ui, inputs.header, inputs.vertical, inputs.horizontal)}
        {detail(&ui)}
        {footer(&ui)}
    </Node>
}`,
  },
  {
    id: "example-motion-lab",
    section: "examples",
    title: "Motion Lab",
    titleZh: "动效实验室",
    description: "On macOS, redirect a moving puck and compare easing curves. Run animations in sequence, in parallel or with staggered starts.",
    descriptionZh: "在 macOS 上拖动滑块，在运动中途改变目标。对比缓动曲线，观察动画依次、并行或错峰启动的区别。",
    image: "assets/examples/motion-lab.webp",
    source: "examples/motion-lab",
    command: "cargo run --release -p motion-lab",
    group: "Labs",
    groupZh: "实验室",
    rustSource: "examples/motion-lab/src/view.rs",
    rust: `pub(crate) fn spring(&mut self, value: f64, target: f64) -> Result<(), Error> {
    let [left, right] = SPRING_LIMITS;
    self.translate(self.puck, value.clamp(left, right) - SPRING_START, 1.)?;
    self.translate(self.target, target - SPRING_START, 0.8)
}`,
  },
  {
    id: "example-compositing-lab",
    section: "examples",
    title: "Compositing Lab",
    titleZh: "合成实验室",
    description: "Orbit a crystal formation, switch to a game surface with a separate HUD, or play a local HEVC clip on macOS.",
    descriptionZh: "在 macOS 上环绕观察晶体，切换到带独立仪表层的游戏画面，或播放本地 HEVC 短片。",
    image: "assets/examples/compositing-lab.webp",
    source: "examples/compositing-lab",
    command: "cargo run --release -p compositing-lab",
    group: "Labs",
    groupZh: "实验室",
    rustSource: "examples/compositing-lab/src/pages.rs",
    rust: `let mut card = fill(52., 24., 68.);
card.overflow = Overflow::Clip;
card.border_radii = CornerRadii::uniform(10.);
let field = tree.mount(root, node().style(card).layer(layer))?;
tree.mount(
    field,
    viewport::texture(native, camera, node().style(fill(0., 0., 0.)))?,
)?;`,
  },
  {
    id: "example-devtools-lab",
    section: "examples",
    title: "DevTools Lab",
    titleZh: "开发者工具实验室",
    description: "Inspect a task board on macOS. Pick a UI node, trace the signals behind an update and record a session for replay.",
    descriptionZh: "在 macOS 上检查任务看板。点选界面节点，追踪触发更新的信号，录制并回放一次操作。",
    image: "assets/examples/devtools-lab.webp",
    source: "examples/devtools-lab",
    command: "cargo run --release -p devtools-lab",
    group: "Labs",
    groupZh: "实验室",
    rustSource: "examples/devtools-lab/src/native.rs",
    rust: `let window = build_app_window(None);
run_macos_multi_window_with_options(
    MacOsPlatform::default(),
    AppRunOptions::new().with_devtools(devtools_options()),
    vec![window],
)?;`,
  },
  {
    id: "example-animation-fps",
    section: "examples",
    title: "Animation FPS",
    titleZh: "动画帧率",
    description: "Press Up or Down to change the number of objects on three tracks. Compare submitted and displayed frame rates on a Mac with Metal.",
    descriptionZh: "用上下方向键调整三条轨道上的物体数量，在支持 Metal 的 Mac 上对比提交帧率与实际显示帧率。",
    image: "assets/examples/animation-fps.webp",
    source: "examples/animation-fps",
    command: "cargo run --release -p animation-fps",
    group: "Labs",
    groupZh: "实验室",
    rustSource: "examples/animation-fps/src/scene.rs",
    rust: `self.tree.layout(viewport)?;
let bounds = self.tree.bounds(self.canvas)?;
self.tree
    .set_content(self.canvas, tracks(bounds.size(), phase, objects))?;
self.tree.paint(viewport, scale)`,
  },
  {
    id: "example-window-lab",
    section: "examples",
    title: "Window Lab",
    titleZh: "窗口实验室",
    description: "Open a second window, type with an input method and wake a background worker. The file dialogs show the selected paths without changing files.",
    descriptionZh: "打开第二个窗口，试用输入法并唤醒后台线程。文件对话框只显示选中的路径，不改动文件。",
    image: "assets/examples/window-lab.webp",
    source: "examples/window-lab",
    command: "cargo run --release -p window-lab",
    group: "Windows",
    groupZh: "窗口",
    rustSource: "examples/window-lab/src/main.rs",
    rust: `tree.set_theme(Theme::from_toml(include_str!("theme.toml")).map_err(failure)?)?;
let ui = Ui::new()?;
tree.mount(tree.root(), view::screen(ui.clone()))?;`,
    oxiSource: "examples/window-lab/src/screen.oxi",
    oxi: `<Node theme_type={"lab-paper"} style_patch={paper()}>
    {label("Title", TypeRole::LabelLg)}
    {ui.title.view("Title", TextStyle::default())}
    {label("Note", TypeRole::LabelLg)}
    {ui.body.bound_view("Note", TextStyle::default(), ui.note)}
    {label("Secure field", TypeRole::LabelLg)}
    {ui.secure.view("Secure field", TextStyle::default())}
    {actions(&ui)}
</Node>`,
  },
  {
    id: "example-window",
    section: "examples",
    title: "Layout Lab",
    titleZh: "布局实验室",
    description: "Add and remove tiles to compare Flex, Grid and Block layouts. Drag a tile across a clipping boundary to test pointer capture.",
    descriptionZh: "增删色块，比较 Flex、Grid 和 Block 布局。将色块拖出裁剪区域，观察指针捕获如何保持拖拽。",
    image: "assets/examples/window.webp",
    source: "examples/window",
    command: "cargo run --release -p window -- --layout-demo",
    group: "Windows",
    groupZh: "窗口",
    rustSource: "examples/window/src/layout_demo.rs",
    rust: `let mut tree = UiTree::new()?;
tree.set_theme(
    Theme::from_toml(include_str!("layout_theme.toml"))
        .map_err(|error| UiError::Style(error.to_string()))?,
)?;
let root = tree.root();`,
  },
  {
    id: "example-snake",
    section: "examples",
    title: "Snake in Rust",
    titleZh: "Rust 贪吃蛇",
    description: "Steer with the arrow keys or WASD. The Rust view binds the board, score and recent runs to a game with a fixed simulation clock.",
    descriptionZh: "用方向键或 WASD 控制方向。游戏按固定时间步推进，Rust 视图同步更新棋盘、得分与最近战绩。",
    image: "assets/examples/snake.webp",
    source: "examples/snake",
    command: "cargo run --release -p snake",
    group: "Games",
    groupZh: "游戏",
    rustSource: "examples/snake/src/application.rs",
    rust: `fn score_card(props: ScoreProps) -> View {
    let ScoreProps { ui, caption, value } = props;
    let caption = label(&ui, caption, TypeRole::CaptionXs, "caption");
    let number = chrome::score_number(value);
    view! { <Node theme_type={"score"} style_patch={chrome::score_card()}> {caption} {number} </Node> }
}`,
  },
  {
    id: "example-snake-oxi",
    section: "examples",
    title: "Snake in .oxi",
    titleZh: ".oxi 贪吃蛇",
    description: "Play the same Snake simulation with precompiled .oxi views. The diagnostics overlay tracks frame timing, layout and node counts.",
    descriptionZh: "使用预编译的 .oxi 视图运行同一套贪吃蛇逻辑。诊断浮层显示帧耗时、布局和节点数量。",
    image: "assets/examples/snake-oxi.webp",
    source: "examples/snake-oxi",
    command: "cargo run --release -p snake-oxi -- --debug-overlay --seed 1234",
    group: "Games",
    groupZh: "游戏",
    rustSource: "examples/snake-oxi/src/lib.rs",
    rust: `mod board {
    oxiview_macros::oxi_module!("src/board.oxi");
}
mod screen {
    oxiview_macros::oxi_module!("src/screen.oxi");
}`,
    oxiSource: "examples/snake-oxi/src/screen.oxi",
    oxi: `<Node style={chrome::play_area(400.0)}>
    <game_panel props={game_props}/>
    <sidebar props={sidebar_props}/>
</Node>`,
  },
  {
    id: "example-snake-m5-oxi",
    section: "examples",
    title: "Snake with Keymaps",
    titleZh: "可改键的贪吃蛇",
    description: "Open Settings on macOS to rebind game actions, check for shortcuts already in use and switch between light and dark themes.",
    descriptionZh: "在 macOS 的游戏设置中重新绑定按键，检查快捷键冲突，并切换浅色和深色主题。",
    image: "assets/examples/snake-m5-oxi.webp",
    source: "examples/snake-m5-oxi",
    command: "cargo run --release -p snake-m5-oxi",
    group: "Games",
    groupZh: "游戏",
    rustSource: "examples/snake-m5-oxi/src/shortcuts.rs",
    rust: `let mut bindings = Vec::new();
for (direction, arrow, position, _) in DIRECTIONS {
    let action = action_id(Action::Turn(direction));
    bindings.push(KeyBinding::new(action, [named(arrow)]));
    bindings.push(KeyBinding::new(
        action,
        [KeyChord::physical(position, KeyModifiers::default())],
    ));
}`,
    oxiSource: "examples/snake-m5-oxi/src/settings/panel.oxi",
    oxi: `<Node theme_type={"settings"} style_patch={panel_patch()}>
    <Node children={fields} style={fields_style()}>
        <Node style={spacer()}/>
        {close}
    </Node>
</Node>`,
  },
];
