//! Copyable excerpts use the same facade and composition primitives as their mounted pages.
use crate::{catalog::Showcase, i18n::Locale};

pub(crate) fn source(page: Showcase, l: Locale) -> &'static str {
    macro_rules! excerpt {
        ($en:literal, $zh:literal, $code:literal) => {
            l.tr(
                concat!("// ", $en, "\n", $code),
                concat!("// ", $zh, "\n", $code),
            )
        };
    }
    match page {
        Showcase::Viewport => excerpt!(
            "Draw on the window's shared device.",
            "使用窗口共享的 GPU 设备绘制。",
            r#"let surface = FrameTexture::new(TextureEncoding::Srgb, move |ctx, target, _| {
    ctx.queue().submit([renderer.draw(ctx, target.texture(), camera.get())]);
    Ok(())
});
surface.with_fallback(preview).mount(node().layer(layer))"#
        ),
        Showcase::Policies => excerpt!(
            "Keep static chrome outside the continuous layer.",
            "将静态控件放在连续刷新图层之外。",
            r#"let layer = LayerId::allocate();
let scene = node().child(viewport.layer(layer)).child(card.repaint_boundary());
tree.set_frame_policy(match selection {
    Selection::Layer => FramePolicy::ContinuousLayer(layer),
    Selection::Window => FramePolicy::ContinuousWindow,
    Selection::Idle => FramePolicy::OnDemand,
});"#
        ),
        Showcase::Game => excerpt!(
            "The HUD shares the underlay's layout box.",
            "仪表和底层画面共用布局区域。",
            r#"tree.set_frame_policy(FramePolicy::OnDemand);
let content = ctx.underlay_content();
content.publish_fallback(Some(preview));
let arena = node().underlay(content).child(reticle).child(hud);"#
        ),
        Showcase::Video => excerpt!(
            "The system player owns decoding and presentation.",
            "系统播放器负责解码并呈现视频。",
            r#"let player = oxiview::media::VideoPlayer::open(&path)?;
player.set_controls_visible(false)?;
let screen = node().native_view(player.native_view_handle());
let monitor = ScrollArea::default().vertical("Video", screen)?;"#
        ),
    }
}
