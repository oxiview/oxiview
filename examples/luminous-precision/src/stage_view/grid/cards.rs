//! Shared copy for the stage cards and their expanded inspectors.

use super::{Card, LuminousLanguage};

pub(super) fn bento(lang: LuminousLanguage) -> [Card; 3] {
    [
        Card {
            key: "bento-telemetry",
            title: lang.text("Live telemetry · 100,000 samples", "流式遥测 · 10 万个采样点"),
            subtitle: lang.text(
                "Hover to inspect a frame. Drag the bar below to pan through time, or switch modes to reshape the curve.",
                "悬停查看单帧数据，拖动下方滑轨平移时间窗，切换模式观察曲线变化。",
            ),
            tag: "",
            inspect: lang.text("Luminous 100k-Point Telemetry Engine", "Luminous · 10 万点流式遥测"),
            description: lang.text(
                "The chart uses LTTB to select points from 100,000 samples for the visible time range. A three-ring halo marks the frame under the pointer. The glass readout shows the original sample.",
                "图表用 LTTB 从 10 万个采样点中选取当前时间窗的代表点。三环光晕标出光标对应的帧，毛玻璃面板显示原始采样值。",
            ),
            span: 7,
            group: 0,
        },
        Card {
            key: "bento-oscilloscope",
            title: lang.text("240 Hz spring oscilloscope", "240 Hz 保速弹簧示波器"),
            subtitle: lang.text(
                "Click rapidly to interrupt the spring. Focus the control and press ← or → for an instant step.",
                "快速连点，观察弹簧如何保留速度。聚焦控件后按 ← 或 → 对比瞬时阶跃。",
            ),
            tag: "",
            inspect: lang.text("Interruptible spring motion at 240 Hz", "240 Hz 弹簧与双速状态切换"),
            description: lang.text(
                "Click a new position while the capsule is moving. The spring keeps its velocity as it changes direction. The arrow keys move the capsule immediately, drawing a sharp step on the trace.",
                "胶囊移动时点击新位置，弹簧在改变目标时保留当前速度。方向键让胶囊立即到达目标，示波器上会出现清晰的阶跃。",
            ),
            span: 5,
            group: 0,
        },
        Card {
            key: "bento-dag",
            title: lang.text("Reactive signal graph · OpticalLoupe", "可拖拽响应式信号图 · OpticalLoupe 光学放大镜"),
            subtitle: lang.text(
                "Drag nodes to reroute connections. Type in Signal<Query> or emit a pulse. Hold Shift over the canvas for a 2.5× view.",
                "拖动节点重绘连线，在 Signal<Query> 中输入文字或点击发射脉冲。按住 Shift 悬停画布，放大 2.5 倍查看细节。",
            ),
            tag: "",
            inspect: lang.text("Signal graph and vector magnifier", "信号图与矢量光学放大镜"),
            description: lang.text(
                "Each node updates its cubic Bézier connections as you drag. StrokeStyle::with_trim sends a pulse along each path. The 2.5× loupe uses NodeKind::Reference to show the same vector scene without copying it.",
                "拖动节点会实时更新三次贝塞尔连线。StrokeStyle::with_trim 让脉冲沿路径逐段传播，2.5 倍放大镜通过 NodeKind::Reference 直接复用同一矢量场景。",
            ),
            span: 12,
            group: 0,
        },
    ]
}

pub(super) fn first_cases(lang: LuminousLanguage) -> [Card; 4] {
    [
        Card {
            key: "primitive-01",
            title: lang.text("01 · BorderTrail at constant speed", "01 · BorderTrail 等弧长彗星"),
            subtitle: lang.text(
                "Compare the comet with a rotating sweep on a long row and a rounded card.",
                "在细长行和圆角卡片上，对比恒速彗星与极坐标扫光。",
            ),
            tag: "StrokeStyle::with_trim",
            inspect: lang.text("01 · Constant-speed BorderTrail", "01 · BorderTrail 等弧长彗星"),
            description: lang.text(
                "The comet advances by distance along the rounded border. Its white core, cyan tail and soft halo travel together, even around tight corners. Switch to Conic to compare the speed around the corners.",
                "彗星按圆角边框的实际弧长前进。白色亮点、青色拖尾和柔和光晕同步绕过转角。切到锥形渐变，观察转角处的速度差异。",
            ),
            span: 6,
            group: 1,
        },
        Card {
            key: "primitive-02",
            title: lang.text("02 · CursorGlowingGrid", "02 · CursorGlowingGrid 共享光场"),
            subtitle: lang.text(
                "Move across the central gap to light up all four corners at once.",
                "将光标移到中央缝隙，观察四张卡片的相邻转角同步亮起。",
            ),
            tag: "WindowCursorSignal",
            inspect: lang.text("02 · Shared cursor glow", "02 · 跨卡片共享光场"),
            description: lang.text(
                "Four cards share one pointer position. Across the 6 pt gap, each edge responds to its distance from the pointer. Once the pointer stops, the grid requests no more frames.",
                "四张卡片共享光标坐标。光标穿过 6 pt 的间隙时，每条边根据与光标的距离发光。光标停下后，网格不再请求新帧。",
            ),
            span: 6,
            group: 1,
        },
        Card {
            key: "primitive-03",
            title: lang.text("03 · DynamicStatusIsland", "03 · DynamicStatusIsland 状态胶囊"),
            subtitle: lang.text(
                "Switch states mid-motion to see the capsule change shape without losing speed.",
                "在动画中途切换状态，观察胶囊如何保留速度、连续变形。",
            ),
            tag: "LayoutSizeSpring",
            inspect: lang.text("03 · Dynamic status capsule", "03 · 灵动状态胶囊"),
            description: lang.text(
                "Three springs control width, height and corner radius. Select another state before the motion settles to redirect the springs. A comet traces the border while the capsule is active.",
                "三组弹簧分别控制宽度、高度和圆角。动画结束前选择新状态，弹簧会带着当前速度改变目标。胶囊活动时，彗星沿边框移动。",
            ),
            span: 5,
            group: 2,
        },
        Card {
            key: "primitive-04",
            title: lang.text("04 · ProgressiveBlurScroll", "04 · ProgressiveBlurScroll 渐进边缘模糊"),
            subtitle: lang.text(
                "Scroll through the render log and compare progressive blur with a dark fade.",
                "滚动渲染日志，切换渐进模糊和深色渐隐，对比上下边缘的文字变化。",
            ),
            tag: "",
            inspect: lang.text("04 · Progressive edge blur", "04 · 渐进边缘模糊"),
            description: lang.text(
                "Each end of the log has four masked blur bands. Blur increases toward the edge from 1.5 to 4, 9 and 16 pt. The dark fade changes the brightness while keeping letter shapes sharp.",
                "日志上下两端各有四层模糊遮罩，越接近边缘，模糊强度越高，依次为 1.5、4、9 和 16 pt。深色渐隐只改变亮度，字形轮廓依然清晰。",
            ),
            span: 7,
            group: 2,
        },
    ]
}

pub(super) fn last_cases(lang: LuminousLanguage) -> [Card; 4] {
    [
        Card {
            key: "primitive-05",
            title: lang.text("05 · PrismLampHeader", "05 · PrismLampHeader 棱镜聚光灯"),
            subtitle: lang.text(
                "Move sideways to steer the light. Try each color temperature.",
                "水平移动光标控制光束方向，切换色温比较光效。",
            ),
            tag: lang.text("Dual SweepCone", "双锥光束"),
            inspect: lang.text("05 · Prism lamp", "05 · 棱镜聚光灯"),
            description: lang.text(
                "A 2 pt strip of light projects two soft cones. A damped spring follows horizontal pointer movement and guides the light back to the center when you leave.",
                "顶部 2 pt 宽的发光狭缝向下投射两束柔光。阻尼弹簧跟随光标水平移动，光标移出后，光束平滑回到中央。",
            ),
            span: 5,
            group: 1,
        },
        Card {
            key: "primitive-06",
            title: lang.text("06 · AnimatedBeamHub", "06 · AnimatedBeamHub 光纤总线"),
            subtitle: lang.text(
                "Click a platform, the hub or an output to send a burst along the curves.",
                "点击平台、中枢或输出节点，沿曲线发射光脉冲。",
            ),
            tag: lang.text("BezPath Comet", "贝塞尔彗星"),
            inspect: lang.text("06 · Animated beam routing", "06 · 光束路由与脉冲"),
            description: lang.text(
                "Six cubic Bézier paths connect four inputs and two outputs to the Vello Hub. Click an input to follow a packet through the hub. The counter records each burst.",
                "六条三次贝塞尔曲线将四个输入端和两个输出端连接至 Vello Hub。点击输入节点，跟随光包穿过中枢，观察脉冲计数变化。",
            ),
            span: 7,
            group: 3,
        },
        Card {
            key: "primitive-07",
            title: lang.text("07 · TextScramble & GraphemeMorph", "07 · TextScramble 与 GraphemeMorph 字符变换"),
            subtitle: lang.text(
                "Pick a preset, then switch between scrambled text and a soft reveal.",
                "选择文字预设，切换字符解码与逐字模糊显现。",
            ),
            tag: "",
            inspect: lang.text("07 · Two ways to reveal text", "07 · 字符解码与逐字变形"),
            description: lang.text(
                "TextScramble replaces shifting glyphs with the final text from left to right. GraphemeMorph reveals one more character every 18 ms as the blur clears.",
                "TextScramble 从左到右将跳动的字形替换成目标文字。GraphemeMorph 每隔 18 ms 显示一个新字符，文字逐步变清晰。",
            ),
            span: 6,
            group: 3,
        },
        Card {
            key: "primitive-08",
            title: lang.text("08 · MultiPlaneParallaxCard", "08 · MultiPlaneParallaxCard 四层视差卡片"),
            subtitle: lang.text(
                "Hover over the tilt sample, then move across the layered card to compare depth and reflections.",
                "先悬停体验独立倾斜示例，再划过分层卡片，观察景深和镜面反光。",
            ),
            tag: lang.text("2D Affine Parallax", "二维仿射视差"),
            inspect: lang.text("08 · Tilt and four-layer parallax", "08 · 倾斜与四层视差"),
            description: lang.text(
                "The tilt sample moves as a single card. The parallax sample shifts four layers by different amounts using 2D transforms. A diagonal highlight follows the pointer across the glass.",
                "倾斜示例让整张卡片一起移动。视差示例用二维变换让四个图层分别移动不同距离，斜向高光沿着光标掠过玻璃表面。",
            ),
            span: 6,
            group: 1,
        },
    ]
}
