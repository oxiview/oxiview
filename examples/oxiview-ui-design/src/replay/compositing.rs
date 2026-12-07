//! Pointer, keyboard, presentation and page-exit checks against the managed showcase window.
use super::{Replay, STEP};
use crate::{
    Result,
    catalog::{Page, Portal, Showcase},
    compositing::snippets,
    i18n::Locale,
};
use oxiview::{
    FramePolicy, PixelSize, Point, WindowHost,
    desktop::{
        ClipboardRequest, ClipboardResponse, KeyCode, PlatformCommand, SystemPreferences,
        WindowEvent,
    },
    window::{Application, PaintedScene},
};

pub(super) fn exercise() -> Result<()> {
    let mut r = Replay::with_fonts(!cfg!(target_os = "macos"))?;
    for l in [Locale::En, Locale::Zh] {
        r.window.host().studio.locale.set(l)?;
        for mode in 0..2 {
            r.window.host().studio.appearance.set(mode)?;
            for page in Showcase::ALL {
                r.frame()?;
                if mode == 1 {
                    r.click("Quick Jump")?;
                    r.input(page.title(l))?;
                    r.key(KeyCode::Enter, Default::default())?;
                } else {
                    r.click(l.portal_title(Portal::Compositing))?;
                    if page != Showcase::Viewport {
                        r.click(page.title(l))?;
                    }
                }
                r.require_page(Page::Compositing(page))?;
                match page {
                    Showcase::Viewport => viewport(&mut r, l)?,
                    Showcase::Policies => policies(&mut r)?,
                    Showcase::Game => survey(&mut r, l)?,
                    Showcase::Video => video(&mut r, l)?,
                }
                copy(&mut r, page, l)?;
                if page == Showcase::Video {
                    // Leave a running transport with an armed deadline through Quick Jump.
                    r.click(l.tr("Play / Pause", "播放 / 暂停"))?;
                    require(
                        r.window
                            .host()
                            .next_deadline()
                            .is_some_and(|at| at <= r.time + std::time::Duration::from_secs(1)),
                        "Playing transport has no deadline",
                    )?;
                    r.click("Quick Jump")?;
                    let placements = r.paint()?.native_views.placements;
                    require(
                        placements.len() == 1 && placements.iter().all(|p| !p.visible),
                        "Player airspace covered Quick Jump",
                    )?;
                    r.input("Component Overview")?;
                    r.key(KeyCode::Enter, Default::default())?;
                    r.require_page(Page::Overview)?;
                } else {
                    r.click(l.portal_title(Portal::Design))?;
                    r.require_page(Page::Design(0))?;
                }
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
fn viewport(r: &mut Replay, l: Locale) -> Result<()> {
    r.click(l.tr("Rotate / Pause", "旋转 / 暂停"))?;
    require(
        r.window.tree().frame_policy() == FramePolicy::OnDemand,
        "Rotation did not pause",
    )?;
    let before = texture(&r.paint()?)?;
    r.click(l.tr("Orbit", "环绕"))?;
    let orbited = texture(&r.paint()?)?;
    require(
        before != orbited,
        "Orbit left the projected pixels unchanged",
    )?;
    r.click(l.tr("Tilt", "俯仰"))?;
    require(
        orbited != texture(&r.paint()?)?,
        "Tilt left the projected pixels unchanged",
    )?;
    for _ in 0..2 {
        r.click(l.tr("Inspector", "检查面板"))?;
        require(
            r.window.tree().frame_demand().style_animation,
            "Inspector spring did not animate",
        )?;
    }
    r.click(l.tr("Rotate / Pause", "旋转 / 暂停"))?;
    Ok(())
}
fn texture(scene: &PaintedScene) -> Result<oxiview::RgbaImage> {
    scene
        .scene
        .encode(scene.root)?
        .nodes
        .into_iter()
        .find_map(|n| match n {
            oxiview::window::EncodedNode::Draw {
                primitive: oxiview::window::Primitive::ExternalTexture(_, t),
                ..
            } => t.fallback,
            _ => None,
        })
        .ok_or_else(|| "Missing depth-rendered surface".into())
}
fn policies(r: &mut Replay) -> Result<()> {
    for (label, kind) in [
        (
            "ContinuousWindow",
            oxiview::desktop::FramePolicyKind::ContinuousWindow,
        ),
        (
            "ContinuousLayer",
            oxiview::desktop::FramePolicyKind::ContinuousLayer,
        ),
        ("OnDemand", oxiview::desktop::FramePolicyKind::OnDemand),
    ] {
        r.click(label)?;
        require(
            r.window.tree().frame_policy().kind() == kind
                && r.scheduler.frame_policy().kind() == kind,
            "Policy selection did not reach the window scheduler",
        )?;
        if r.window.tree().frame_policy().is_continuous() {
            let first = r.paint()?;
            let layout = r.window.tree().diagnostics().layout_passes;
            let next = r.paint()?;
            if kind == oxiview::desktop::FramePolicyKind::ContinuousLayer {
                let l = r.window.host().studio.locale.get()?;
                let id = r
                    .nodes(|s| s == l.tr("Static cards", "静态卡片"))?
                    .into_iter()
                    .next()
                    .ok_or("Missing static card")?;
                let layer = r
                    .window
                    .tree()
                    .enclosing_layer(id)
                    .ok_or("Static card lacks repaint boundary")?;
                let revision = |scene: &PaintedScene| -> Result<u64> {
                    scene
                        .scene
                        .encode(scene.root)?
                        .repaint_boundaries()
                        .iter()
                        .find(|boundary| boundary.id == layer)
                        .map(|b| b.subtree_revision)
                        .ok_or_else(|| "Missing static layer revision".into())
                };
                require(
                    revision(&first)? == revision(&next)?
                        && r.window.tree().diagnostics().layout_passes == layout,
                    "Continuous layer invalidated static cards or repeated layout",
                )?;
            }
            require(
                texture(&first)? != texture(&next)?,
                "Continuous display turns did not animate",
            )?;
        }
    }
    idle(r)?;
    r.click("ContinuousLayer")?;
    for reduced in [true, false] {
        r.send(WindowEvent::PreferencesChanged {
            preferences: SystemPreferences {
                reduced_motion: Some(reduced),
                ..Default::default()
            },
        })?;
        require(
            r.window.tree().frame_policy().is_continuous() != reduced,
            "Reduce Motion policy did not follow preferences",
        )?;
    }
    Ok(())
}
fn survey(r: &mut Replay, l: Locale) -> Result<()> {
    let mut scene = r.paint()?;
    let underlay = scene.underlay.as_ref().ok_or("Missing survey underlay")?;
    let still = underlay
        .fallback
        .as_ref()
        .ok_or("Missing survey fallback")?
        .clone();
    let size = PixelSize {
        width: 1280,
        height: 840,
    };
    let image = oxiview::headless::render_headless_scene(&scene, size)?;
    require(
        (f64::from(still.width()) / f64::from(still.height())
            - underlay.rect.size().width() / underlay.rect.size().height())
        .abs()
            < 0.01,
        "Underlay preview has the wrong aspect ratio",
    )?;
    scene.underlay = None;
    let ui = oxiview::headless::render_headless_scene(&scene, size)?;
    let mut facets = 0;
    let mut background = 0;
    for (ui, [r, g, b, a]) in ui
        .pixels()
        .as_chunks::<4>()
        .0
        .iter()
        .zip(image.pixels().as_chunks::<4>().0)
    {
        if ui[3] == 0 && *a == 255 {
            background += usize::from([*r, *g, *b] == crate::minerals::BACKGROUND);
            facets += usize::from(*g > 145 && *b > 145 && *g > r.saturating_add(55));
        }
    }
    require(
        background > 500 && facets > 500,
        "Opaque document obscured the survey surface",
    )?;
    r.click(l.tr("Speed", "速度"))?;
    r.click(l.tr("Camera", "相机"))?;
    require(
        r.paint()?
            .underlay
            .and_then(|u| u.fallback)
            .is_some_and(|f| f != still),
        "Camera preset did not update the underlay",
    )?;
    let expected = format!(
        "{} 0020   /   2×   /   {}",
        l.tr("Score", "得分"),
        l.tr("Overhead", "俯视")
    );
    super::workflows::require_text(r, &expected)
}
fn video(r: &mut Replay, l: Locale) -> Result<()> {
    let play = l.tr("Play / Pause", "播放 / 暂停");
    r.click(play)?;
    r.click(l.tr("Seek to 1 s", "跳至 1 秒"))?;
    r.click(play)?;
    r.click(l.tr("Mute", "静音"))?;
    super::workflows::require_text(
        r,
        &format!(
            "{}   /   1.0 s   /   {}",
            l.tr("Paused", "已暂停"),
            l.tr("Sound on", "有声")
        ),
    )?;
    r.click(l.tr("Restart", "重新开始"))?;
    let first = r
        .paint()?
        .native_views
        .placements
        .into_iter()
        .next()
        .ok_or("Missing placeholder geometry")?;
    let [x, y, right, bottom] = first.frame.edges();
    r.send(WindowEvent::Wheel {
        position: Point::new((x + right) / 2., (y + bottom) / 2.),
        delta_x: 0.,
        delta_y: 100.,
        timestamp: r.time + STEP,
    })?;
    let views = r.paint()?.native_views;
    let after = views
        .placements
        .first()
        .ok_or("Scrolled player disappeared")?;
    require(
        after.visible
            && after.clip.size().height() < after.frame.size().height()
            && after.frame != first.frame,
        "Native player failed to track the scroll clip",
    )?;
    let id = r
        .nodes(|s| s == play)?
        .into_iter()
        .next()
        .ok_or("Missing transport button")?;
    r.window.tree_mut().focus(id)?;
    for _ in 0..4 {
        r.key(KeyCode::Tab, Default::default())?;
        if r.paint()?.native_views.focused == Some(first.lease.handle().id()) {
            r.key(KeyCode::Tab, Default::default())?;
            return require(
                r.paint()?.native_views.focused.is_none(),
                "Tab did not leave player",
            );
        }
    }
    Err("Tab did not enter player".into())
}
fn copy(r: &mut Replay, page: Showcase, l: Locale) -> Result<()> {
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
        .ok_or("Copy did not write the localized Rust snippet")?;
    r.send(WindowEvent::Clipboard {
        id,
        result: Ok(ClipboardResponse::Written),
    })?;
    r.frame()
}
fn idle(r: &mut Replay) -> Result<()> {
    for _ in 0..90 {
        let scene = r.paint()?;
        require(
            scene.underlay.is_none() && scene.native_views.placements.is_empty(),
            "Departed surface still mounted",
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
            "Settled window still requested work",
        )?;
        r.send(WindowEvent::Wake)?;
    }
    Ok(())
}
