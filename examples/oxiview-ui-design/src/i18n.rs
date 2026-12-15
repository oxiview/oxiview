//! Bilingual locale state and translation helpers for English (default) and Chinese UI copy.

use crate::catalog::{GROUPS, Kind, Page, Portal};

/// Active display language of the showcase window. Defaults to [`Locale::En`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Locale {
    #[default]
    En,
    Zh,
}

impl Locale {
    pub(crate) const fn pick<T: Copy>(self, en: T, zh: T) -> T {
        match self {
            Self::En => en,
            Self::Zh => zh,
        }
    }

    pub(crate) const fn tr<'a>(self, en: &'a str, zh: &'a str) -> &'a str {
        match self {
            Self::En => en,
            Self::Zh => zh,
        }
    }

    pub(crate) const fn portal_title(self, p: Portal) -> &'static str {
        match (self, p) {
            (Self::En, Portal::Design) => "Design",
            (Self::Zh, Portal::Design) => "设计",
            (Self::En, Portal::Components) => "Components",
            (Self::Zh, Portal::Components) => "组件",
            (Self::En, Portal::Extensions) => "2D Lab",
            (Self::Zh, Portal::Extensions) => "2D 专题",
            (Self::En, Portal::Compositing) => "3D & External",
            (Self::Zh, Portal::Compositing) => "3D 与外部",
            (Self::En, Portal::DevTools) => "DevTools",
            (Self::Zh, Portal::DevTools) => "开发工具",
            (Self::En, Portal::Patterns) => "Patterns",
            (Self::Zh, Portal::Patterns) => "范式",
        }
    }

    pub(crate) fn group_title(self, index: usize) -> &'static str {
        const ZH: [&str; 6] = ["通用", "布局", "导航", "数据录入", "数据展示", "反馈与浮层"];
        match self {
            Self::En => GROUPS[index],
            Self::Zh => ZH[index],
        }
    }

    pub(crate) fn page_title(self, page: Page) -> &'static str {
        const DESIGN_ZH: [&str; 7] = [
            "介绍",
            "快速上手",
            "设计原则",
            "色彩与对比度",
            "排版与字体",
            "层级、模糊与动效",
            "图标库",
        ];
        const PATTERN_ZH: [&str; 3] =
            ["表单校验与恢复", "可筛选数据浏览器", "模态确认与上下文菜单"];
        match (self, page) {
            (Self::En, _) => page.name(),
            (Self::Zh, Page::Design(i)) => DESIGN_ZH[i],
            (Self::Zh, Page::Overview) => "组件总览",
            (Self::Zh, Page::Detail(k)) => self.kind_title(k),
            (Self::Zh, Page::Extension(i)) => [
                "2D 扩展套件总览",
                "2D 交互式画布",
                "十万点时序与联动图表",
                "分类柱图、散点、环图与微图",
                "自动分层有向图 (DAG)",
                "交互式节点流编辑器",
                "双模式代码对比 (DiffView)",
                "2D 火焰图与追踪瀑布流",
            ][i],
            (Self::Zh, Page::Compositing(p)) => p.title(self),
            (Self::Zh, Page::DevTools(p)) => p.title(self),
            (Self::Zh, Page::Pattern(i)) => PATTERN_ZH[i],
        }
    }

    pub(crate) const fn kind_title(self, k: Kind) -> &'static str {
        match (self, k) {
            (Self::En, _) => k.entry().name,
            (Self::Zh, Kind::Radio) => "RadioGroup 单选组与三态勾选",
            (Self::Zh, Kind::TextArea) => "TextArea 多行文本框",
            (Self::Zh, Kind::NumberInput) => "NumberInput 数值步进框",
            (Self::Zh, Kind::Tree) => "TreeView 树形视图",
            (Self::Zh, Kind::Button) => "Button 按钮",
            (Self::Zh, Kind::Icon) => "Icon 图标",
            (Self::Zh, Kind::Typography) => "Typography 排版与富文本",
            (Self::Zh, Kind::Flex) => "Flex & Grid 弹性与网格",
            (Self::Zh, Kind::Split) => "SplitPane 分割面板",
            (Self::Zh, Kind::Scroll) => "ScrollArea 滚动区域",
            (Self::Zh, Kind::Segments) => "Segmented 分段控制器",
            (Self::Zh, Kind::Tabs) => "Tabs 标签页",
            (Self::Zh, Kind::Palette) => "CommandPalette 命令面板",
            (Self::Zh, Kind::Field) => "TextField 文本输入框",
            (Self::Zh, Kind::Toggle) => "Toggle 开关与复选框",
            (Self::Zh, Kind::Select) => "Select 下拉选择器",
            (Self::Zh, Kind::Slider) => "Slider 滑动条",
            (Self::Zh, Kind::Chip) => "FilterChip 筛选胶囊与键帽",
            (Self::Zh, Kind::Image) => "ImageFit 图像裁剪与遮罩",
            (Self::Zh, Kind::Virtual) => "VirtualList 虚拟列表与表格",
            (Self::Zh, Kind::Menu) => "Menu 下拉与右键菜单",
            (Self::Zh, Kind::Tooltip) => "Tooltip 文字提示",
            (Self::Zh, Kind::Dialog) => "Dialog 模态对话框",
            (Self::Zh, Kind::Progress) => "Progress 进度与通知",
        }
    }

    pub(crate) const fn kind_summary(self, k: Kind) -> &'static str {
        match (self, k) {
            (Self::En, _) => k.entry().summary,
            (Self::Zh, Kind::Radio) => "联动互斥选项和部分勾选的复选框。",
            (Self::Zh, Kind::TextArea) => {
                "编辑或只读检视多行笔记，支持超长粘贴按字符上限原子截断与单步撤销。"
            }
            (Self::Zh, Kind::NumberInput) => "按步长和小数精度调整尺寸。",
            (Self::Zh, Kind::Tree) => "浏览模块层级，区分焦点与选中项。",
            (Self::Zh, Kind::Button) => "触发即时操作，具备清晰的就绪、加载中与禁用状态。",
            (Self::Zh, Kind::Icon) => "通过像素对齐矢量描边与语义着色快速传达操作意图。",
            (Self::Zh, Kind::Typography) => "构建支持文本涂抹选择与内联交互控件的原生段落。",
            (Self::Zh, Kind::Flex) => "按主轴弹性排列子视图或对齐到共享网格轨道。",
            (Self::Zh, Kind::Split) => "为相邻工作面板提供可拖拽与双击复位的共享边界。",
            (Self::Zh, Kind::Scroll) => "保持有界阅读视口与比例滚动条滑块实时同步。",
            (Self::Zh, Kind::Segments) => "通过平滑浮动的选中滑块在互斥视图间切换。",
            (Self::Zh, Kind::Tabs) => "在切换活动面板时保持同级导航目的地稳定。",
            (Self::Zh, Kind::Palette) => "无需离开键盘即可搜索页面跳转或执行全局窗口命令。",
            (Self::Zh, Kind::Field) => {
                "支持剪贴板快捷键、只读复制、密码遮罩显隐、IME 预编辑与即时校验的单行输入。"
            }
            (Self::Zh, Kind::Toggle) => "表达即时生效的偏好开关或多项独立的布尔勾选。",
            (Self::Zh, Kind::Select) => "从带图标与键盘导航的有界菜单中选择预设项。",
            (Self::Zh, Kind::Slider) => "通过指针捕获拖拽与离散方向键步进调节数值配额。",
            (Self::Zh, Kind::Chip) => "将可多选分类筛选胶囊与紧凑键盘快捷键提示组合展示。",
            (Self::Zh, Kind::Image) => "在切换等比包含、裁切铺满与 Alpha 着色遮罩时保持图像清晰。",
            (Self::Zh, Kind::Virtual) => "以恒定节点开销流畅浏览数千条键值记录与固定表头表格。",
            (Self::Zh, Kind::Menu) => "在工具栏按钮或鼠标右键位置暴露同一套命令与快捷键。",
            (Self::Zh, Kind::Tooltip) => "在悬停或键盘聚焦时于锚点旁展示说明与快捷键提示。",
            (Self::Zh, Kind::Dialog) => "在关键破坏性操作前阻断确认，并在关闭后恢复原焦点。",
            (Self::Zh, Kind::Progress) => "内联展示任务确定进度，并通过非阻塞通知提供撤销入口。",
        }
    }

    pub(crate) const fn kind_specs(self, k: Kind) -> (&'static str, &'static str, &'static str) {
        let e = k.entry();
        match self {
            Self::En => (e.geometry, e.keys, e.role),
            Self::Zh => ZH_SPECS[k as usize],
        }
    }
}

const ZH_SPECS: [(&str, &str, &str); 24] = [
    (
        "32 pt 高度 / 6 pt 圆角",
        "Space 或 Enter 激活",
        "Button 按钮",
    ),
    (
        "14 / 16 / 20 / 24 pt，1.5 pt 描边",
        "有语义图标需声明无障碍标签",
        "Image 图像",
    ),
    (
        "12 级字阶 / 光学基线对齐",
        "拖拽选择文本，Cmd/Ctrl+C 复制",
        "Text 文本",
    ),
    (
        "4 pt 间距栅格",
        "子视图保持声明顺序的 Tab 焦点流",
        "Group 分组",
    ),
    (
        "1 pt 分割线 / 9 pt 命中热区",
        "方向键微调比例，双击恢复默认",
        "Separator 分割器",
    ),
    (
        "原生裁剪视口 / 按比例滑块",
        "滚轮、方向键、Home 与 End",
        "ScrollArea 滚动区",
    ),
    (
        "32 pt 高度 / 内凹轨道与浮动滑块",
        "左右方向键切换选项",
        "RadioGroup 单选组",
    ),
    (
        "2 pt 活动下划线指示器",
        "左右方向键在标签间漫游",
        "TabList 标签列表",
    ),
    (
        "560 pt 模态框 / 44 pt 搜索栏",
        "Cmd/Ctrl+K 唤起，Enter 执行，Esc 关闭",
        "SearchBox 搜索框",
    ),
    (
        "32–36 pt 高度 / 6 pt 圆角",
        "Tab 聚焦，Cmd/Ctrl+C/X/V、Edit 菜单与撤销重做",
        "TextBox 文本框",
    ),
    (
        "16 pt 勾选框 / 胶囊拨杆",
        "Space 切换当前聚焦控件",
        "Switch / Checkbox",
    ),
    (
        "32 pt 触发器 / 8 pt 弹层圆角",
        "上下键漫游，Enter 确认，Esc 关闭",
        "ComboBox 组合框",
    ),
    (
        "1% 步进 / 圆形拇指滑块",
        "方向键步进，Home / End 直达极值",
        "Slider 滑块",
    ),
    (
        "26 pt 胶囊 / 18 pt 键帽",
        "Space 切换筛选启用状态",
        "Checkbox 复选框",
    ),
    (
        "圆角裁剪 / 保持原始宽高比",
        "配合分段或开关切换裁剪与遮罩",
        "Image 图像",
    ),
    (
        "30 pt 行高 / 上下 2 行预渲染",
        "滚轮滚动，End 直达末尾记录",
        "List / Table",
    ),
    (
        "8 pt 菜单圆角 / 1 pt 描边",
        "右键或点击展开，Esc 关闭并回焦",
        "Menu 菜单",
    ),
    (
        "紧凑锚点气泡",
        "悬停或 Tab 聚焦显示，Esc 关闭",
        "Tooltip 提示",
    ),
    (
        "10 pt 圆角 / 模态遮罩焦点陷阱",
        "Tab 在按钮间循环，Esc 取消",
        "Dialog 对话框",
    ),
    (
        "6 pt 轨道 / 右下角通知栈",
        "Tab 可聚焦通知动作按钮",
        "ProgressBar 进度条",
    ),
    ("两种排列方向", "方向键选择", "单选组"),
    (
        "96 pt 编辑区 / 实时计数",
        "回车换行，Cmd/Ctrl+C/X/V 与单步撤销",
        "文本框",
    ),
    ("小数步进", "方向键步进", "步进框"),
    ("28 pt 行高", "方向键移动，回车选择", "树形视图"),
];
