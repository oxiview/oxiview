// Runnable examples use the same Luminous Precision application on every platform.
// The snippets show the relevant Rust construction or action inside that example.
const pack = 'crates/oxiview-luminous/src/';
const example = 'examples/luminous-precision/src/';
const command = 'cargo run --release -p luminous-precision';
const groups = {Stage: '主舞台', Primitives: '光学原语', Controls: '控件', Gallery: '画廊'};

export const luminous = [
  {
    id: 'aurora-light-field', group: 'Stage',
    title: 'Aurora Light Field', titleZh: '极光光场',
    description: 'Move the pointer across the headline to steer the glow. Drag the hue slider to recolor the light field and the instruments below.',
    descriptionZh: '在标题上移动光标，观察光场跟随变化。拖动色相滑块，光场和下方仪表会一起变色。',
    source: example + 'aurora_web.rs',
    rust: `let surface = CanvasTexture::new(
    AURORA_LIGHT_FIELD_WGSL,
    SIZE,
    uniforms(spec.get()),
)?;
surface.update(uniforms(spec.get()));`,
  },
  {
    id: 'streaming-telemetry', group: 'Stage',
    title: 'Streaming Telemetry', titleZh: '流式遥测',
    description: 'Inspect individual frames in a stream of 100,000 samples. Drag the range below the chart to change the time window and try Burst mode to spot spikes.',
    descriptionZh: '悬停查看十万个采样点中任意一帧的原始数据。拖动图表下方的滑轨调整时间窗，切到突发模式观察尖峰。',
    source: pack + 'telemetry_chart.rs',
    rust: `let live = signal(true)?;
let chart = LuminousTelemetryChart::new(palette, live)
    .waveform();
chart.view()`,
  },
  {
    id: 'spring-oscilloscope', group: 'Stage',
    title: 'Spring Oscilloscope', titleZh: '弹簧示波器',
    description: 'Click a second position before the spring settles. The trace records how the moving thumb changes direction. Use the arrow keys to compare an instant step.',
    descriptionZh: '胶囊尚未停稳时再点击另一档，观察曲线如何记录它的转向。聚焦后用方向键切换，对比瞬时跳变。',
    source: pack + 'oscilloscope.rs',
    rust: `let scope = SpringOscilloscope::new(palette)?;
let handle = scope.handle();
scope.view()`,
  },
  {
    id: 'signal-dag', group: 'Stage',
    title: 'Reactive Signal Graph', titleZh: '响应式信号图',
    description: 'Drag nodes to reroute the curves and send a pulse through the graph. Hold Shift over a connection to examine it at 2.5× magnification.',
    descriptionZh: '拖动节点改变连线路径，发射脉冲追踪信号流向。按住 Shift 并悬停在连线上，用 2.5 倍放大镜查看细节。',
    source: pack + 'signal_dag.rs',
    rust: `let query = signal("optical_glass".to_owned())?;
let graph = SignalPulseDag::new(palette, query);
graph.view()`,
  },
  {
    id: 'border-trail', group: 'Primitives',
    title: 'Border Trail', titleZh: '边框光迹',
    description: 'Follow the light around two rounded borders. Compare constant travel speed with a rotating sweep, adjust the tail and fire a single pulse.',
    descriptionZh: '沿两种圆角轮廓观察光点运动。切换恒速彗星和锥形渐变，比较转角处的速度，再调整尾迹或发射单圈脉冲。',
    source: pack + 'primitives/border_trail_lab.rs',
    rust: `let lab = BorderTrailLab::new(palette)?;
let handle = lab.handle();
lab.view()`,
  },
  {
    id: 'cursor-glow-grid', group: 'Primitives',
    title: 'Cursor Glow Grid', titleZh: '光标辉光网格',
    description: 'Move through the central gap. All four tiles read the same pointer position, so the highlights meet at the nearest corners.',
    descriptionZh: '把光标移到中央缝隙。四张卡片共享同一光标位置，高光会同时汇聚到相邻的角上。',
    source: pack + 'primitives/cursor_glow_grid.rs',
    rust: `CursorGlowingGrid::new(palette).view()`,
  },
  {
    id: 'dynamic-island', group: 'Primitives',
    title: 'Dynamic Status Island', titleZh: '动态状态岛',
    description: 'Switch between a compact status, shader compilation and a frame profiler. Change states midflight to see width, height and corner radius respond together.',
    descriptionZh: '在空闲、着色器编译和帧性能分析之间切换。动画中途再次选择，观察宽度、高度和圆角如何一起改变。',
    source: pack + 'primitives/dynamic_island.rs',
    rust: `let island = DynamicStatusIsland::new(palette);
let status = island.handle();
island.view()`,
  },
  {
    id: 'progressive-blur', group: 'Primitives',
    title: 'Progressive Edge Blur', titleZh: '渐进边缘模糊',
    description: 'Scroll the render log and watch text soften near both edges. Switch to the dark fade to compare how much of each letter remains sharp.',
    descriptionZh: '滚动渲染日志，文字越靠近上下边缘越模糊。切换到传统暗色渐隐，对比字形边缘的清晰度。',
    source: pack + 'primitives/progressive_blur.rs',
    rust: `ProgressiveBlurScroll::new(palette).view()`,
  },
  {
    id: 'prism-lamp', group: 'Primitives',
    title: 'Prism Lamp', titleZh: '棱镜聚光灯',
    description: 'Move sideways under the light strip to aim the two beams. Try the three color temperatures and move away to let the lamp settle back at center.',
    descriptionZh: '在灯带下左右移动光标，引导两束光的方向。尝试三档色温，再移出卡片，让灯光回到中央。',
    source: pack + 'primitives/prism_lamp.rs',
    rust: `PrismLampHeader::new(palette).view()`,
  },
  {
    id: 'animated-beam', group: 'Primitives',
    title: 'Animated Beam Hub', titleZh: '光纤脉冲枢纽',
    description: 'Click an input to send a packet along a Bézier curve. Watch the hub flash as it arrives, then follow the outgoing signal.',
    descriptionZh: '点击输入节点，沿贝塞尔曲线发射光包。光包到达时枢纽会闪亮，随后可追踪输出信号。',
    source: pack + 'primitives/animated_beam.rs',
    rust: `let live = signal(true)?;
AnimatedBeamHub::new(palette, live).view()`,
  },
  {
    id: 'text-scramble', group: 'Primitives',
    title: 'Text Scramble', titleZh: '字符解码与变形',
    description: 'Choose a readout and watch its characters resolve from left to right. Toggle the mode to reveal the same text with a staggered blur.',
    descriptionZh: '选择一条读数，观察字符从左到右逐个解码。切换模式，体验同一行文字逐字变清晰的效果。',
    source: pack + 'primitives/text_transitions.rs',
    rust: `let lab = TextScrambleLab::new(palette);
let readout = lab.handle();
lab.view()`,
  },
  {
    id: 'parallax-card', group: 'Primitives',
    title: 'Multi-Plane Parallax', titleZh: '四层视差卡片',
    description: 'Hover near a corner of the tilt sample, then move across the layered card. Each plane shifts by a different distance beneath a moving reflection.',
    descriptionZh: '先悬停体验独立的倾斜示例，再移到分层卡片上。镜面高光随光标移动，四层内容按各自的深度偏移。',
    source: pack + 'primitives/parallax_card.rs',
    rust: `MultiPlaneParallaxCard::new(palette).view()`,
  },
  {
    id: 'clear-glass-studio', group: 'Primitives',
    title: 'Clear Glass Studio', titleZh: '玻璃工作台',
    description: 'Switch the sidebar from frosted to clear glass. Pan the mountain scene behind it, adjust the blur or select another shot to compare contrast.',
    descriptionZh: '切换磨砂和清透玻璃，平移侧边栏背后的雪山，调节模糊强度。选择其他镜头，对比不同背景上的文字可读性。',
    source: pack + 'primitives/clear_glass_studio.rs',
    rust: `ClearGlassStudio::new(palette)?
    .min_height(710.)
    .prewarm_scenery(None)
    .view()`,
  },
  {
    id: 'optical-command-palette', group: 'Controls',
    title: 'Optical Command Palette', titleZh: '光学命令面板',
    description: 'Type to filter actions. Move the selection with the pointer or arrow keys, press Enter to run a command and Escape to dismiss the panel.',
    descriptionZh: '输入关键词筛选命令，用鼠标或方向键选择。按回车执行，按 Esc 关闭面板。',
    source: pack + 'controls/command_palette.rs',
    rust: `let open = signal(true)?;
let items = vec![LuminousCommandItem::new(
    "replay", "Replay entrance", move || state.request_replay(),
)];
OpticalCommandPalette::new(palette, open, items)?.view()`,
  },
  {
    id: 'flip-inspector', group: 'Controls',
    title: 'FLIP Inspector', titleZh: 'FLIP 共享布局检查器',
    description: 'Open the interactive preview inside the inspector. Close it to follow the panel back to its source card, then use the expand icon to replay the transition.',
    descriptionZh: '在检查器内打开交互示例。关闭时观察面板如何回到原卡片，再点击卡片右上角的展开图标重播变形。',
    source: example + 'stage_view/inspector.rs',
    rust: `FlipMorphDialog::new(palette, open, "Telemetry", body)
    .shared_layout_key("bento-telemetry")
    .width(640.)
    .view()`,
  },
  {
    id: 'optical-dock', group: 'Controls',
    title: 'Optical Dock', titleZh: '悬浮光学程序坞',
    description: 'Sweep the pointer along the bottom toolbar to magnify nearby icons. Click one to jump to a workbench or open command search.',
    descriptionZh: '沿底部工具栏移动光标，相邻图标随距离放大。点击图标可切换工作台或打开命令搜索。',
    source: pack + 'controls/dock.rs',
    rust: `let items = vec![DockItem::new(
    "glass", "◇", "Clear Glass Studio",
    move || state.navigate(StudioCommand::Glass),
)];
OpticalDock::new(palette, items).view()`,
  },
  {
    id: 'gallery-overview', group: 'Gallery',
    title: 'Bento Stage', titleZh: '画廊 · 首屏剧场',
    description: 'Scroll from the headline and counters into paired telemetry and spring panels. Switch between the live layout and the original artwork.',
    descriptionZh: '从标题和数字仪表向下滚动，查看并排的遥测与弹簧面板。切换动态演示和高清原稿，比较两种画面。',
    source: example + 'gallery_view/overview.rs',
    rust: `state.navigate(StudioCommand::Gallery(0));`,
  },
  {
    id: 'gallery-telemetry', group: 'Gallery',
    title: 'Telemetry Workbench', titleZh: '画廊 · 遥测工作台',
    description: 'Change the time window over 108,000 simulated samples. Explore the shader graph and tune lightness, chroma and hue in its color inspector.',
    descriptionZh: '在 10.8 万个模拟采样点中切换时间窗，查看着色器节点图，并在颜色检查器中调节明度、彩度和色相。',
    source: example + 'gallery_view/telemetry.rs',
    rust: `state.navigate(StudioCommand::Gallery(1));`,
  },
  {
    id: 'gallery-controls', group: 'Gallery',
    title: 'Command & Control Matrix', titleZh: '画廊 · 命令与控件矩阵',
    description: 'Search the gallery commands, then dismiss the floating sheet to try the switches, input fields and selectable rows behind it.',
    descriptionZh: '搜索画廊命令，再关闭悬浮面板，体验下方的开关、输入框和可选表格行。',
    source: example + 'gallery_view/controls.rs',
    rust: `state.navigate(StudioCommand::Gallery(2));`,
  },
].map(entry => ({
  ...entry, section: 'luminous', live: 'luminous', command, groupZh: groups[entry.group],
  image: `assets/luminous/${entry.id}.webp`,
}));
