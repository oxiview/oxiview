//! The shared twelve-column stage, controls and inspectable specimen captions.
use super::*;

pub(super) struct Card {
    pub key: &'static str,
    title: &'static str,
    subtitle: &'static str,
    tag: &'static str,
    pub inspect: &'static str,
    pub description: &'static str,
    span: u16,
    group: usize,
}

pub(super) const CARDS: [Card; 11] = [
    Card {
        key: "bento-telemetry",
        title: "Luminous 100k-Point 流式遥测图表（实时曲线插值 + 拖拽选区）",
        subtitle: "划过曲线锁定 3 环光晕与毛玻璃 HUD；切换模式观察顶点级弹簧变形；拖动底部滑轨缩放时间窗",
        tag: "",
        inspect: "Luminous 100k-Point Telemetry Engine",
        description: "底层复用 oxiview-widgets-extra::charts 的 10 万点 LTTB 抽稀与 Vello GPU 渲染，叠加垂直渐变面积淡出、11 级 Z 层、3 环径向锁定光晕、毛玻璃 HUD 卡片与双柄 RangeScrubber。",
        span: 7,
        group: 0,
    },
    Card {
        key: "bento-oscilloscope",
        title: "240Hz 保速弹簧示波器 & 双速共享胶囊",
        subtitle: "快速连点体验中途保速打断；聚焦后按 ← → 对比 0ms 瞬切阶跃",
        tag: "",
        inspect: "240Hz Interruptible Spring & Dual-Speed Capsule",
        description: "直接映射 oxiview-style::motion::Spring：支持保速中途打断（连续快速点击 A→B→C 不重置速度），并严格遵守键盘方向键 0ms 瞬切铁律。",
        span: 5,
        group: 0,
    },
    Card {
        key: "bento-dag",
        title: "可拖拽响应式信号图（多跳脉冲连线 SignalPulseEdge）+ 弹簧跟随光学放大镜（OpticalLoupe）",
        subtitle: "拖动任意节点卡片实时重绘连线；在 Signal<Query> 内打字或点击发射光脉冲；按住 Shift 悬停画布开启 2.5× 光学检视镜",
        tag: "",
        inspect: "Draggable Reactive Signal DAG & Vector OpticalLoupe",
        description: "节点可真实拖拽并实时重算三次贝塞尔连线；信号更新沿 StrokeStyle::with_trim 发射多跳阻尼光脉冲；画布内移动鼠标体验基于 NodeKind::Reference 的零副本 2.5× 矢量光学放大镜。",
        span: 12,
        group: 0,
    },
    Card {
        key: "primitive-01",
        title: "01 · BorderTrail 等弧长白炽彗星实验室",
        subtitle: "在 12:1 扁长行与 3:2 卡片上直觉对比：恒定弧长彗星 vs 旧 Conic 极坐标雨刷",
        tag: "StrokeStyle::with_trim",
        inspect: "Case 01 · BorderTrail 等弧长白炽彗星",
        description: "彻底抛弃中心极坐标 conic-gradient 雨刷畸变，采用精确圆角矩形弧长参数化 (pathLength=1000) 驱动 3 层非对称白炽彗星 (#ffffff → #22d3ee → #6366f1) 与同坐标 54px 贴边微晕染，内底保持深邃黑曜石高动态反差。",
        span: 6,
        group: 1,
    },
    Card {
        key: "primitive-02",
        title: "02 · CursorGlowingGrid 跨卡片共享光标光场",
        subtitle: "在 4 张黑曜石卡片的 6px 缝隙间游走，观察多卡转角同步被光标点亮（静止零帧）",
        tag: "WindowCursorSignal",
        inspect: "Case 02 · CursorGlowingGrid 跨卡片共享光场",
        description: "Aceternity GlowingEffect 范式：2×2 紧密黑曜石网格共享全局光标坐标系，鼠标划过 6px 缝隙时相邻四张卡片的圆角边沿同步亮起白炽-电光青弧光，静止无空转。",
        span: 6,
        group: 1,
    },
    Card {
        key: "primitive-03",
        title: "03 · DynamicStatusIsland 灵动状态胶囊",
        subtitle: "快速连续点击下方 4 态，体验 240Hz 弹簧中途保速变形与形态切换",
        tag: "LayoutSizeSpring",
        inspect: "Case 03 · DynamicStatusIsland 灵动状态胶囊",
        description: "融合 Status-Trio 状态反馈与 Motion Primitives ToolbarDynamic：用 240Hz Spring1D 驱动宽高与圆角变形，快速连点状态可中途保速打断，编译/采样态自动激活白炽 BorderTrail。",
        span: 5,
        group: 2,
    },
    Card {
        key: "primitive-04",
        title: "04 · ProgressiveBlurScroll 阶梯渐进边缘模糊流",
        subtitle: "上下滚动查看 4 层梯度散焦光学边界；点击切换对比「真光学散焦 vs 传统黑遮罩」",
        tag: "",
        inspect: "Case 04 · ProgressiveBlurScroll 多层阶梯渐进边缘模糊",
        description: "Motion Primitives ProgressiveBlur 原语：上下各叠加 4 层递增半径 (1.5px → 4px → 9px → 16px) 的 backdrop-filter 梯度遮罩，让滚动文字像透过真实光学磨砂棱镜自然散焦，而非传统黑渐变盖板。",
        span: 7,
        group: 2,
    },
    Card {
        key: "primitive-05",
        title: "05 · PrismLampHeader 棱镜聚光灯舞台",
        subtitle: "水平划过舞台感受 2px 白炽狭缝与双锥光扇的弹簧视差追光",
        tag: "Dual SweepCone",
        inspect: "Case 05 · PrismLampHeader 棱镜聚光灯舞台",
        description: "桌面克制版 Aceternity Lamp：顶部 2px 白炽发光狭缝向下投射双锥各向异性体积光扇，水平移动鼠标以弹簧阻尼微调入射光束角度。",
        span: 5,
        group: 1,
    },
    Card {
        key: "primitive-06",
        title: "06 · AnimatedBeamHub 双向异步光纤总线",
        subtitle: "点击任意平台或目标节点，沿三次贝塞尔光纤发射高速白炽光包至 Vello Hub",
        tag: "BezPath Comet",
        inspect: "Case 06 · AnimatedBeamHub 双向异步光纤总线",
        description: "Magic UI AnimatedBeam 范式：4 路平台输入端经三次贝塞尔光纤汇入中央 Vello Scene Hub 并分发至 GPU Swapchain，点击任意节点立即触发高速白炽光包与中枢共振。",
        span: 7,
        group: 3,
    },
    Card {
        key: "primitive-07",
        title: "07 · TextScramble & GraphemeMorph 字符解码",
        subtitle: "点击下方预设或切换模式，对比「密码学逐位解码」与「逐字符模糊变形」",
        tag: "",
        inspect: "Case 07 · TextScramble & GraphemeMorph 字符解码与变形",
        description: "融合 Motion Primitives TextScramble/TextMorph 与 React Bits DecryptedText：支持确定性密码学字形解码与逐字符高斯模糊平滑替换。",
        span: 6,
        group: 3,
    },
    Card {
        key: "primitive-08",
        title: "08 · MultiPlaneParallaxCard 四层 Z 轴景深悬浮卡",
        subtitle: "划过卡片内部：4 层元素按不同深度差位移，斜向玻璃镜面反光同步掠过",
        tag: "2D Affine Parallax",
        inspect: "Case 08 · MultiPlaneParallaxCard 四层景深悬浮卡",
        description: "桌面亚像素安全版 Aceternity 3D Card：使用 2D 仿射分层视差位移 (Z=0/14/28/44) 替代透视投影矩阵，既呈现强烈立体悬浮感与斜向玻璃反光，又保证桌面字体零发虚。",
        span: 6,
        group: 1,
    },
];

fn grid(cards: Vec<(u16, View)>) -> View {
    let (spans, items): (Vec<_>, Vec<_>) = cards.into_iter().unzip();
    let children = items.into_iter().zip(&spans).map(|(item, span)| {
        let mut cell = column(0.);
        cell.layout.min_width = Length::Points(0.);
        cell.layout.grid_column_end = GridPlacement::Span(*span);
        node().style(cell).child(item)
    });
    node()
        .style(Style {
            layout: LayoutStyle {
                display: Display::Grid,
                width: Length::Percent(1.0),
                grid_template_columns: tracks(12),
                column_gap: Length::Points(16.),
                row_gap: Length::Points(16.),
                ..Default::default()
            },
            ..Default::default()
        })
        .children(children)
        .on_layout_change(move |tree, id, bounds| {
            let narrow = bounds.size().width() <= 936.;
            for (child, span) in tree.children(id)?.to_vec().into_iter().zip(&spans) {
                let next = GridPlacement::Span(if narrow { 12 } else { *span });
                let mut style = tree.style(child)?.clone();
                if style.layout.grid_column_end != next {
                    style.layout.grid_column_end = next;
                    tree.set_style(child, style)?;
                }
            }
            Ok(())
        })
}

pub(super) fn primary_bento_row(state: &StudioState, p: LuminousPalette) -> Result<View, UiError> {
    let chart = LuminousTelemetryChart::new(p, state.chart_playback.enabled).waveform();
    let chart_handle = chart.handle();
    *state.handles.telemetry.borrow_mut() = Some(chart_handle);
    let chart = chart.view();
    let options = ["Live", "Burst", "Calm"].map(|name| LuminousSegmentOption::new(name, name));
    let modes = DualSpeedSegmented::new(p, "Chart mode", state.chart_mode, options.into())
        .map_err(to_ui_err)?
        .compact()
        .view();
    let scope = SpringOscilloscope::with_signals(p, state.profile, state.damping, state.guides)
        .map_err(to_ui_err)?;
    *state.handles.oscilloscope.borrow_mut() = Some(scope.handle());
    let dag = SignalPulseDag::new(p, state.dag_query);
    let fire = dag.handle();
    *state.handles.dag.borrow_mut() = Some(fire.clone());
    let pulse = LuminousButton::new(p, "⚡ Emit Signal Pulse")
        .on_activate(move |tree, at| fire.fire_pulse(tree, at))
        .view();
    let items = [
        (state.chart_playback.track(chart), Some(modes), 260),
        (scope.view(), None, 330),
        (dag.view(), Some(pulse), 400),
    ];
    Ok(grid(
        items
            .into_iter()
            .zip(&CARDS)
            .map(|((body, tools, delay), spec)| {
                let tile = card(state, p, spec, body, tools);
                let mut shell = column(0.);
                shell.layout.flex_grow = 1.;
                (
                    spec.span,
                    stagger(node().style(shell).child(tile), state, delay),
                )
            })
            .collect(),
    ))
}

fn card(
    state: &StudioState,
    p: LuminousPalette,
    spec: &'static Card,
    body: View,
    tools: Option<View>,
) -> View {
    let mut head = row(10.);
    head.layout.align_items = Alignment::Start;
    head.layout.justify_content = ContentAlignment::SpaceBetween;
    head.layout.padding.right = Length::Points(32.);
    let mut caption = column(4.);
    caption.layout.min_width = Length::Points(0.);
    let mut header = node().style(head).child(
        node()
            .style(caption)
            .child(text(
                spec.title,
                label(LuminousTypeRole::CardTitle, p.text_primary, 14., 18.),
            ))
            .child(text(
                spec.subtitle,
                label(LuminousTypeRole::Body, p.text_secondary, 12., 17.),
            )),
    );
    if let Some(tool) = tools {
        header = header.child(tool);
    } else if !spec.tag.is_empty() {
        let mut tag = row(5.);
        tag.background = oxiview::luminous::with_alpha(p.cyan, 0.08);
        tag.border_color = oxiview::luminous::with_alpha(p.cyan, 0.22);
        tag.border_radii = CornerRadii::uniform(6.);
        tag.layout.padding = Edges::symmetric(Length::Points(8.), Length::Points(4.));
        tag.layout.border_width = Edges::all(1.);
        tag.layout.flex_shrink = 0.;
        header = header.child(node().style(tag).child(text(
            spec.tag,
            label(LuminousTypeRole::Keycap, p.cyan, 10., 11.),
        )));
    }
    let owner = state.clone();
    let open = state.flip_open;
    let source = state.flip_key;
    let key = spec.key;
    ProximityRimCard::new(p, node().style(column(13.)).child(header).child(body))
        .rim_signal(state.guides)
        .shared_layout_key(key)
        .on_inspect(move || owner.open_flip(key, spec.inspect))
        .view()
        .style_patch(oxiview::style::StylePatch {
            layout: oxiview::style::LayoutPatch {
                flex_grow: Some(1.),
                ..Default::default()
            },
            ..Default::default()
        })
        .semantics(NodeSemantics::new(SemanticRole::Region, key))
        .on_binding(move |id, sender| {
            oxiview::effect(move || {
                if open.get()? && source.get()? == key {
                    sender
                        .update(id, move |tree| tree.capture_shared_layout(id).map(|_| ()))
                        .map_err(|e| oxiview::ReactiveError::User(e.to_string()))?;
                }
                Ok(())
            })
            .map_err(to_ui_err)?;
            Ok(())
        })
}

pub(super) fn primitives_matrix_section(
    state: &StudioState,
    p: LuminousPalette,
) -> Result<View, UiError> {
    let options = [
        ("all", "全部 (8)"),
        ("rim", "光学边框 & 聚光"),
        ("morph", "灵动形态 & 模糊"),
        ("beam", "拓扑光束 & 字符"),
    ];
    let filter = DualSpeedSegmented::new(
        p,
        "Primitive category filter",
        state.matrix_filter,
        options
            .map(|(id, title)| LuminousSegmentOption::new(id, title))
            .into(),
    )
    .map_err(to_ui_err)?
    .view();
    let mut head = row(14.);
    head.layout.flex_wrap = FlexWrap::Wrap;
    head.layout.align_items = Alignment::End;
    head.layout.justify_content = ContentAlignment::SpaceBetween;
    head.layout.row_gap = Length::Points(14.);
    head.layout.padding.bottom = Length::Points(14.);
    head.layout.border_width.bottom = 1.;
    head.border_color = p.border_hairline;
    let mut intro = column(7.);
    intro.layout.align_items = Alignment::Start;
    let mut badge = p;
    badge.text_secondary = p.cyan;
    let heading=node().style(head)
        .child(node().style(intro)
            .child(StatusCapsule::new(badge,"OPTICAL & KINETIC PRIMITIVE MATRIX · 8 CASES").tone(StatusTone::Telemetry).pulsing(false).view())
            .child(text("Luminous Precision · 8 大进阶光学与动效原语实验室",luminous_text_style(LuminousTypeRole::SectionTitle,p.text_primary)))
            .child(text("提炼 Aceternity UI / Motion Primitives / Magic UI / React Bits / Status-Trio 的光学物理精髓，去 Web 廉价霓虹化并 1:1 映射到 oxiview 原生 GPU 原语。",label(LuminousTypeRole::Body,p.text_secondary,13.,18.))))
        .child(filter);
    let signal = state.matrix_filter;
    let owner = state.clone();
    let section = state.handles.matrix.clone();
    let mut style = column(16.);
    style.layout.margin.top = Length::Points(10.);
    Ok(node()
        .style(style)
        .semantics(NodeSemantics::new(
            SemanticRole::Region,
            "Optical primitive matrix",
        ))
        .on_mount(move |id| section.set(Some(id)))
        .child(heading)
        .child(reactive_col(
            false,
            move || signal.get(),
            move |category| {
                let mut cards = Vec::with_capacity(9);
                for spec in CARDS
                    .iter()
                    .skip(3)
                    .filter(|c| category == 0 || category == c.group)
                {
                    cards.push((
                        spec.span,
                        card(&owner, p, spec, specimen(&owner, p, spec.key)?, None),
                    ));
                }
                if category == 0 {
                    let studio = super::glass(&owner, p, 560.)?;
                    let body = node()
                        .style(column(14.))
                        .child(text(
                            "09 · Clear Glass Studio",
                            luminous_text_style(LuminousTypeRole::CardTitle, p.text_primary),
                        ))
                        .child(studio.view().surface_boundary());
                    cards.push((12, ProximityRimCard::new(p, body).view()));
                }
                Ok(grid(cards))
            },
        )))
}

pub(super) fn specimen(
    state: &StudioState,
    p: LuminousPalette,
    key: &str,
) -> Result<View, UiError> {
    let h = &state.handles;
    Ok(match key {
        "primitive-01" => {
            let lab = BorderTrailLab::new(p)
                .map_err(to_ui_err)?
                .live_stream(state.border_playback.enabled);
            *h.border_lab.borrow_mut() = Some(lab.handle());
            state.border_playback.track(lab.view())
        }
        "primitive-02" => CursorGlowingGrid::new(p).view(),
        "primitive-03" => {
            let island = DynamicStatusIsland::new(p);
            *h.island.borrow_mut() = Some(island.handle());
            island.view()
        }
        "primitive-04" => {
            let blur = ProgressiveBlurScroll::new(p);
            *h.progressive_blur.borrow_mut() = Some(blur.handle());
            blur.view()
        }
        "primitive-05" => {
            let lamp = PrismLampHeader::new(p);
            *h.prism_lamp.borrow_mut() = Some(lamp.handle());
            lamp.view()
        }
        "primitive-06" => {
            let beam = AnimatedBeamHub::new(p, state.beam_playback.enabled);
            *h.beam_hub.borrow_mut() = Some(beam.handle());
            state.beam_playback.track(beam.view())
        }
        "primitive-07" => {
            let scramble = TextScrambleLab::new(p);
            *h.scramble_lab.borrow_mut() = Some(scramble.handle());
            scramble.view()
        }
        "primitive-08" => motion_samples(p),
        _ => return Err(UiError::View("Unknown optical specimen".into())),
    })
}
