//! Pointer, keyboard, copy-snippet, and idle-exit checks for the five Developer Tools pages.
use super::Replay;
use crate::{
    Result,
    catalog::{DevTool, Page, Portal},
    devtools::snippets,
    i18n::Locale,
};
use oxiview::{
    FramePolicy, WindowHost,
    desktop::{ClipboardRequest, ClipboardResponse, KeyCode, PlatformCommand, WindowEvent},
    window::Application,
};

pub(super) fn exercise() -> Result<()> {
    let mut r = Replay::with_fonts(!cfg!(target_os = "macos"))?;
    for l in [Locale::En, Locale::Zh] {
        r.window.host().studio.locale.set(l)?;
        for mode in 0..2 {
            r.window.host().studio.appearance.set(mode)?;
            for page in DevTool::ALL {
                r.frame()?;
                if mode == 1 {
                    r.click("Quick Jump")?;
                    r.input(page.title(l))?;
                    r.key(KeyCode::Enter, Default::default())?;
                } else {
                    r.click(l.portal_title(Portal::DevTools))?;
                    if page != DevTool::Inspector {
                        r.click(page.title(l))?;
                    }
                }
                r.require_page(Page::DevTools(page))?;
                match page {
                    DevTool::Inspector => inspector(&mut r, l),
                    DevTool::SignalGraph => signal_graph(&mut r, l),
                    DevTool::Performance => performance(&mut r, l),
                    DevTool::Recording => recording(&mut r, l),
                    DevTool::HotPatching => hot_patching(&mut r, l),
                }
                .map_err(|e| format!("{page:?} ({l:?}, mode={mode}): {e}"))?;
                copy(&mut r, page, l)?;
                r.click(l.portal_title(Portal::Design))?;
                r.require_page(Page::Design(0))?;
                idle(&mut r)?;
            }
        }
    }
    Ok(())
}

fn require(value: bool, reason: &str) -> Result<()> {
    if value {
        Ok(())
    } else {
        Err(reason.to_owned().into())
    }
}

fn require_text_contains(r: &Replay, needle: &str) -> Result<()> {
    let tree = r.window.tree();
    let mut nodes = vec![tree.root()];
    while let Some(id) = nodes.pop() {
        if tree.text_source(id).is_ok_and(|s| s.contains(needle)) {
            return Ok(());
        }
        nodes.extend(tree.children(id)?);
    }
    Err(format!("Expected readout containing {needle:?}").into())
}

fn inspector(r: &mut Replay, l: Locale) -> Result<()> {
    r.click(l.tr("Inspect Tree", "检查节点树"))?;
    require_text_contains(r, "bounds=")?;
    r.click(l.tr("Toggle Highlight", "切换高亮遮罩"))?;
    require(
        r.window.tree().inspector_highlight().is_some(),
        "Inspector highlight did not activate",
    )?;
    require_text_contains(r, l.tr("Highlight ON", "高亮开启"))?;
    Ok(())
}

fn signal_graph(r: &mut Replay, l: Locale) -> Result<()> {
    r.click(l.tr("Trace On / Off", "开启 / 关闭追踪"))?;
    r.click(l.tr("Bump Count", "递增计数"))?;
    require_text_contains(r, l.tr("Trace ON", "追踪开启"))?;
    require_text_contains(r, "triggers=")?;
    r.click(l.tr("Snapshot Graph", "采样依赖图"))?;
    require_text_contains(r, "4 demo")
}

fn performance(r: &mut Replay, l: Locale) -> Result<()> {
    r.click(l.tr("Toggle Profiling", "开启 / 关闭剖析"))?;
    require_text_contains(r, l.tr("Profiling ON", "剖析开启"))?;
    r.click(l.tr("Capture Sample Frame", "采集示例帧"))?;
    require_text_contains(r, "events=120us")?;
    r.click(l.tr("Export Chrome Trace", "生成 Chrome 追踪"))?;
    require_text_contains(r, "traceEvents=")
}

fn recording(r: &mut Replay, l: Locale) -> Result<()> {
    r.click(l.tr("Start / Stop Recording", "开始 / 停止录制"))?;
    r.click(l.tr("Record Sample Action", "触发示例交互"))?;
    r.click(l.tr("Verify Headless Replay", "验证无头回放"))?;
    require_text_contains(r, "v1  events=")?;
    require_text_contains(r, "digest=")
}

fn hot_patching(r: &mut Replay, l: Locale) -> Result<()> {
    r.click(l.tr("Mutate State", "修改应用状态"))?;
    r.click(l.tr("Simulate View Remount", "模拟视图重载"))?;
    require_text_contains(
        r,
        l.tr(
            "Child scope remounted; host-owned signal preserved.",
            "子作用域已热重载，宿主信号状态完整保留。",
        ),
    )?;
    r.click(l.tr("Simulate Window Rebuild", "模拟窗口重建"))?;
    require_text_contains(r, "hot_patch.window_rebuilt")
}

fn copy(r: &mut Replay, page: DevTool, l: Locale) -> Result<()> {
    r.click(l.tr("Copy Code", "复制代码"))?;
    let mut commands = vec![];
    r.window.flush_platform(&mut commands)?;
    let id = commands
        .into_iter()
        .find_map(|cmd| match cmd {
            PlatformCommand::Clipboard(ClipboardRequest::Write { id, text })
                if text == snippets::source(page, l) =>
            {
                Some(id)
            }
            _ => None,
        })
        .ok_or("Copy did not write the localized Developer Tools Rust snippet")?;
    r.send(WindowEvent::Clipboard {
        id,
        result: Ok(ClipboardResponse::Written),
    })?;
    r.frame()
}

fn idle(r: &mut Replay) -> Result<()> {
    for _ in 0..90 {
        let _ = r.paint()?;
        require(
            r.window.tree().inspector_highlight().is_none()
                && !oxiview::window::frame_profiling_enabled()
                && oxiview::reactive::take_trigger_trace()?.is_empty(),
            "Departed Developer Tools page left highlight, profiling, or trigger trace active",
        )?;
        if !r.window.tree().frame_demand().needs_frame() {
            break;
        }
    }
    for _ in 0..5 {
        let schedule = r.scheduler.schedule();
        require(
            !schedule.request_frame
                && schedule.deadline.is_none()
                && r.window.host().next_deadline().is_none()
                && r.window.tree().frame_policy() == FramePolicy::OnDemand
                && r.scheduler.frame_policy() == FramePolicy::OnDemand
                && !r.window.tree().frame_demand().needs_frame(),
            "Settled window still requested work after leaving Developer Tools",
        )?;
        r.send(WindowEvent::Wake)?;
    }
    Ok(())
}
