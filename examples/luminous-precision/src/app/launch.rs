//! One-time website entry points. Resolve card keys from the mounted stage
//! so the destination follows the actual row height and column count.

use super::{
    Host, LuminousAppearance, LuminousLanguage, Mode, SemanticRole, Size, UiTree, failure,
};
use oxiview::{Point, luminous::IslandState, window::Error};
use std::time::Duration;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum Destination {
    #[default]
    Stage,
    Card(&'static str),
    Gallery(usize),
    Glass,
    Palette,
    Inspector,
}

impl Destination {
    fn parse(id: &str) -> Self {
        match id {
            "streaming-telemetry" => Self::Card("bento-telemetry"),
            "spring-oscilloscope" => Self::Card("bento-oscilloscope"),
            "signal-dag" => Self::Card("bento-dag"),
            "border-trail" => Self::Card("primitive-01"),
            "cursor-glow-grid" => Self::Card("primitive-02"),
            "dynamic-island" => Self::Card("primitive-03"),
            "progressive-blur" => Self::Card("primitive-04"),
            "prism-lamp" => Self::Card("primitive-05"),
            "animated-beam" => Self::Card("primitive-06"),
            "text-scramble" => Self::Card("primitive-07"),
            "parallax-card" => Self::Card("primitive-08"),
            "clear-glass-studio" => Self::Glass,
            "optical-command-palette" => Self::Palette,
            "flip-inspector" => Self::Inspector,
            "gallery-overview" => Self::Gallery(0),
            "gallery-telemetry" => Self::Gallery(1),
            "gallery-controls" => Self::Gallery(2),
            // The light field and floating Dock are both on the initial stage.
            _ => Self::Stage,
        }
    }
}

impl Host {
    pub(crate) fn mount_case(
        tree: &mut UiTree,
        mode: Mode,
        size: Size,
        id: &str,
        language: &str,
        theme: &str,
    ) -> Result<Self, Error> {
        let destination = Destination::parse(id);
        let host = Self::mount_configured(tree, mode, |state| {
            state.compact.set_if_changed(size.width() < 1360.)?;
            if language == "zh" || language == "zh-CN" {
                state.language.set(LuminousLanguage::Chinese)?;
                state.set_commit_phase(0)?;
            }
            if theme == "light" {
                state.appearance.set(LuminousAppearance::PorcelainLight)?;
            }
            match destination {
                Destination::Gallery(screen) => {
                    state.gallery_screen.set(screen)?;
                    state.active_view.set(1)?;
                }
                Destination::Glass => state.active_view.set(2)?,
                _ => {}
            }
            Ok(())
        })?;
        match destination {
            Destination::Stage | Destination::Gallery(_) | Destination::Glass => return Ok(host),
            Destination::Palette => host.state.palette_open.set(true).map_err(failure)?,
            Destination::Card(_) | Destination::Inspector => {
                let key = if let Destination::Card(key) = destination {
                    key
                } else {
                    "bento-telemetry"
                };
                super::check_dispatch(&tree.flush_updates(size, |_, _, _| {})?)?;
                host.reveal_card(tree, key)?;
                if destination == Destination::Inspector {
                    host.state.open_flip(key);
                } else if key == "primitive-03"
                    && let Some(island) = host.state.handles.island.borrow().as_ref()
                {
                    island.set_state(tree, IslandState::Profiler, Duration::ZERO)?;
                }
            }
        }
        super::check_dispatch(&tree.flush_updates(size, |_, _, _| {})?)?;
        Ok(host)
    }

    fn reveal_card(&self, tree: &mut UiTree, key: &str) -> Result<(), Error> {
        let viewport = self
            .state
            .handles
            .viewport
            .get()
            .ok_or_else(|| failure("No stage viewport"))?;
        let mut pending = vec![viewport];
        while let Some(node) = pending.pop() {
            if tree
                .semantics(node)?
                .is_some_and(|s| s.role == SemanticRole::Region && s.label == key)
            {
                let y = tree.layout_bounds(node)?.origin().y()
                    - tree.layout_bounds(viewport)?.origin().y();
                tree.set_scroll_offset(viewport, Point::new(0., (y - 16.).max(0.)))?;
                return Ok(());
            }
            pending.extend_from_slice(tree.children(node)?);
        }
        Err(failure(format!("Missing stage card {key}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordinary_launch_keeps_the_english_dark_stage() -> crate::Result<()> {
        let mut tree = UiTree::new()?;
        let host = Host::mount(&mut tree, Mode::SingleFont)?;
        assert_eq!(host.state.lang(), LuminousLanguage::English);
        assert_eq!(
            host.state.appearance.get()?,
            LuminousAppearance::ObsidianDark
        );
        assert_eq!(host.state.active_view.get()?, 0);
        assert!(!host.state.palette_open.get()? && !host.state.flip_open.get()?);
        assert_eq!(Destination::parse("unrecognized"), Destination::Stage);
        Ok(())
    }

    #[test]
    fn deep_link_scrolls_once_using_localized_card_geometry() -> crate::Result<()> {
        let mut tree = UiTree::new()?;
        let size = Size::new(816., 760.);
        let host = Host::mount_case(
            &mut tree,
            Mode::SingleFont,
            size,
            "border-trail",
            "zh",
            "light",
        )?;
        assert_eq!(host.state.lang(), LuminousLanguage::Chinese);
        assert_eq!(
            host.state.appearance.get()?,
            LuminousAppearance::PorcelainLight
        );
        let viewport = host.state.handles.viewport.get().ok_or("no viewport")?;
        let capsule = host
            .state
            .handles
            .border_lab
            .borrow()
            .as_ref()
            .and_then(|lab| lab.capsule_node())
            .ok_or("no border lab")?;
        let bounds = tree.bounds(viewport)?;
        let top = tree.bounds(capsule)?.origin().y();
        assert!(tree.scroll_offset(viewport)?.y() > 0.);
        assert!(top >= bounds.origin().y() && top < bounds.edges()[3]);
        tree.set_scroll_offset(viewport, Point::default())?;
        tree.flush_updates(size, |_, _, _| {})?;
        assert_eq!(tree.scroll_offset(viewport)?, Point::default());
        Ok(())
    }

    #[test]
    fn opening_a_gallery_case_selects_its_actual_screen() -> crate::Result<()> {
        let mut tree = UiTree::new()?;
        let host = Host::mount_case(
            &mut tree,
            Mode::SingleFont,
            super::super::SIZE,
            "gallery-controls",
            "en",
            "dark",
        )?;
        assert_eq!(host.state.active_view.get()?, 1);
        assert_eq!(host.state.gallery_screen.get()?, 2);
        assert!(!host.state.flip_open.get()?);
        Ok(())
    }
}
