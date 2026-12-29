//! End-to-end pointer, keyboard, geometry and frame-demand checks under a virtual clock.

use super::{Replay, Result, STEP};
use oxiview::{
    NodeId, Point,
    desktop::{KeyCode, KeyModifiers, PointerButton, WindowEvent},
    luminous::DagNodeId,
};

impl Replay {
    pub(super) fn move_to(&mut self, position: Point) -> Result<()> {
        self.send(WindowEvent::PointerMoved {
            position,
            timestamp: self.time + STEP,
        })?;
        self.frame()
    }

    fn press(&mut self, position: Point, pressed: bool) -> Result<()> {
        self.send(WindowEvent::PointerButton {
            button: PointerButton::Primary,
            position,
            pressed,
            timestamp: self.time + STEP,
        })?;
        self.frame()
    }

    pub(super) fn click(&mut self, id: NodeId) -> Result<()> {
        let [x, y, right, bottom] = self.window.tree().bounds(id)?.edges();
        let center = Point::new((x + right) / 2., (y + bottom) / 2.);
        self.move_to(center)?;
        self.press(center, true)?;
        self.press(center, false)
    }

    pub(super) fn check_hue_drag(&mut self) -> Result<()> {
        let slider = self.region("OKLCH Accent Hue")?;
        let [x, y, right, bottom] = self.window.tree().bounds(slider)?.edges();
        let position = |ratio| Point::new(x + (right - x) * ratio, (y + bottom) * 0.5);
        self.move_to(position(0.42))?;
        self.press(position(0.42), true)?;
        let mut previous = 0.;
        for fraction in [0.5, 0.7, 0.9] {
            self.move_to(position(fraction))?;
            let hue = self.window.host().state.accent_hue.get()?;
            if self.region("OKLCH Accent Hue")? != slider
                || self.window.tree().capture_holder().is_none()
                || hue <= previous
            {
                return Err(format!("Accent drag lost capture or stalled at {hue} degrees").into());
            }
            previous = hue;
        }
        self.press(position(0.9), false)?;
        if self.window.tree().capture_holder().is_some() {
            return Err("Slider retained pointer capture".into());
        }
        Ok(())
    }

    pub(super) fn check_stage_layout(&self) -> Result<()> {
        let tree = self.window.tree();
        let stage = tree.bounds(self.region("Hero stage")?)?;
        let chart = tree.bounds(self.region("bento-telemetry")?)?;
        let scope = tree.bounds(self.region("bento-oscilloscope")?)?;
        let graph = tree.bounds(self.region("bento-dag")?)?;
        let [left, _, right, _] = stage.edges();
        let [x, top, r, bottom] = chart.edges();
        let [sx, sy, sr, _] = scope.edges();
        let horizontal = (sy - top).abs() < 0.1;
        let gap = if horizontal { sx - r } else { sy - bottom };
        if (gap - 16.).abs() > 0.1
            || (x - left).abs() > 0.1
            || (sr - right).abs() > 0.1
            || (stage.size().width() - graph.size().width()).abs() > 0.1
            || horizontal != (right - left > 936.)
        {
            return Err(format!(
                "Invalid card geometry: {stage:?}, {chart:?}, {scope:?}, {graph:?}"
            )
            .into());
        }
        let dag = self
            .window
            .host()
            .state
            .handles
            .dag
            .borrow()
            .clone()
            .ok_or("DAG missing")?;
        let bounds = tree.bounds(dag.stage_content_node().ok_or("DAG stage missing")?)?;
        for id in DagNodeId::ALL {
            let pt = dag.node_position(id);
            if pt.x() < 0.
                || pt.y() < 0.
                || pt.x() + 196. > bounds.size().width() + 0.1
                || pt.y() + 88. > bounds.size().height() + 0.1
            {
                return Err(format!("{id:?} at {pt:?} clipped by {bounds:?}").into());
            }
        }
        Ok(())
    }

    pub(super) fn check_loupe(&mut self) -> Result<()> {
        let dag = self
            .window
            .host()
            .state
            .handles
            .dag
            .borrow()
            .clone()
            .ok_or("DAG missing")?;
        let stage = dag.stage_content_node().ok_or("DAG stage missing")?;
        let top = self.window.tree().layout_bounds(stage)?.origin().y();
        self.scroll_stage(top - 170.)?;
        self.frame()?;
        let origin = self.window.tree().bounds(stage)?.origin();
        self.move_to(Point::new(origin.x() + 95., origin.y() + 130.))?;
        for pressed in [true, false] {
            self.send(WindowEvent::Key {
                code: KeyCode::Shift,
                logical: KeyCode::Shift.us_logical_key(),
                modifiers: KeyModifiers {
                    shift: pressed,
                    ..Default::default()
                },
                pressed,
                repeat: false,
                timestamp: self.time + STEP,
            })?;
            self.frame()?;
            let lens = dag.loupe_reference_node().ok_or("Lens missing")?;
            if dag.is_loupe_active() != pressed
                || self.window.tree().subtree_reference(lens)?.is_some() != pressed
            {
                return Err("Shift failed to track the scrolled DAG".into());
            }
        }
        self.scroll_stage(0.)?;
        self.frame()
    }

    pub(super) fn require_idle(&mut self) -> Result<()> {
        for _ in 0..3 {
            self.time += std::time::Duration::from_secs(2);
            self.paint()?;
        }
        let demand = self.window.tree().frame_demand();
        if demand.needs_frame() || self.scheduler.schedule().request_frame {
            return Err(format!("Idle view still requests frames: {demand:?}").into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxiview::luminous::TelemetryMode;

    #[test]
    fn english_starts_each_studio_and_language_switches_preserve_location() -> Result<()> {
        use oxiview::luminous::LuminousLanguage::{Chinese, English};
        let mut r = Replay::new(false)?;
        let state = r.window.host().state.clone();
        state.live_stream.set(false)?;
        r.require_idle()?;
        assert_eq!(state.lang(), English);
        for label in [
            "Main Stage",
            "Motion Gallery",
            "Clear Glass Studio",
            "▶ Start Tour",
        ] {
            r.region(label)?;
        }
        r.key(KeyCode::KeyC, KeyModifiers::default())?;
        assert_eq!(state.active_view.get()?, 0);
        r.scroll_stage(440.)?;
        r.frame()?;
        r.click(r.region("中文")?)?;
        r.advance_frames(3)?;
        assert_eq!(state.lang(), Chinese);
        r.region("主舞台概览")?;
        r.region("▶ 自动编排巡礼")?;
        assert!(r.region("▶ Start Tour").is_err());
        let viewport = state
            .handles
            .viewport
            .get()
            .ok_or("Missing stage viewport")?;
        assert_eq!(r.window.tree().scroll_offset(viewport)?.y(), 440.);
        r.key(KeyCode::Digit4, KeyModifiers::default())?;
        r.advance_frames(3)?;
        r.click(r.region("清透玻璃")?)?;
        let glass = || {
            state
                .handles
                .clear_glass
                .borrow()
                .clone()
                .ok_or("No glass studio")
        };
        assert!(glass()?.is_clear_glass());
        r.click(r.region("English")?)?;
        r.advance_frames(3)?;
        assert_eq!(state.lang(), English);
        assert_eq!(state.active_view.get()?, 2);
        assert!(glass()?.is_clear_glass());
        r.region("Clear glass")?;
        r.require_idle()
    }

    #[test]
    fn language_command_accepts_queries_in_both_languages() -> Result<()> {
        use oxiview::luminous::LuminousLanguage::{Chinese, English};
        let mut r = Replay::new(false)?;
        let state = r.window.host().state.clone();
        state.live_stream.set(false)?;
        r.require_idle()?;
        for (query, language) in [("语言", Chinese), ("language", English)] {
            state.navigate(crate::app::StudioCommand::Palette);
            r.advance_frames(3)?;
            r.text_input(query)?;
            r.key(KeyCode::Enter, KeyModifiers::default())?;
            r.advance_frames(3)?;
            assert!(!state.palette_open.get()?);
            assert_eq!(state.lang(), language);
        }
        r.require_idle()
    }

    #[test]
    fn chart_and_tour_drive_real_mode_morph_and_settle() -> Result<()> {
        let mut replay = Replay::new(false)?;
        replay.window.host().state.live_stream.set(false)?;
        replay.require_idle()?;
        let chart = replay
            .window
            .host()
            .state
            .handles
            .telemetry
            .borrow()
            .clone()
            .ok_or("missing telemetry")?;
        assert_eq!(chart.window(), (0.18, 0.52));
        replay.click(replay.region("Calm")?)?;
        assert_eq!(chart.mode(), TelemetryMode::Calm);
        replay.click(replay.region("▶ Start Tour")?)?;
        replay.advance_frames(86)?;
        assert_eq!(chart.mode(), TelemetryMode::Burst);
        replay.advance_frames(46)?;
        assert_eq!(replay.window.host().state.profile.get()?, 1);
        replay.advance_frames(41)?;
        assert!(replay.window.host().state.flip_open.get()?);
        replay.advance_frames(116)?;
        assert!(!replay.window.host().state.flip_open.get()?);
        assert_eq!(chart.mode(), TelemetryMode::Live);
        assert!(!replay.window.host().state.tour_active.get()?);
        replay.require_idle()
    }

    #[test]
    fn keyboard_routes_gallery_glass_and_matrix_and_search_executes_a_command() -> Result<()> {
        let mut r = Replay::new(false)?;
        let keys = KeyModifiers::default();
        r.window.host().state.live_stream.set(false)?;
        r.require_idle()?;
        for (key, screen) in [
            (KeyCode::Digit1, 0),
            (KeyCode::Digit2, 1),
            (KeyCode::Digit3, 2),
        ] {
            r.key(key, keys)
                .map_err(|e| format!("key {key:?} in gallery: {e}"))?;
            assert_eq!(r.window.host().state.active_view.get()?, 1);
            assert_eq!(r.window.host().state.gallery_screen.get()?, screen);
        }
        // Screen three starts with an active editor. A digit must reach it before
        // Escape closes local search and releases global navigation shortcuts.
        let search = r.region("Optical command search")?;
        r.key(KeyCode::Digit4, keys)
            .map_err(|e| format!("protected 4: {e}"))?;
        assert_eq!(r.window.host().state.active_view.get()?, 1);
        r.key(KeyCode::Escape, keys)
            .map_err(|e| format!("escape search: {e}"))?;
        assert!(!r.window.tree().contains(search));
        r.key(KeyCode::Digit4, keys)
            .map_err(|e| format!("view 4: {e}"))?;
        assert_eq!(r.window.host().state.active_view.get()?, 2);
        r.key(KeyCode::KeyM, keys)
            .map_err(|e| format!("matrix: {e}"))?;
        assert_eq!(r.window.host().state.active_view.get()?, 0);
        let section = r
            .window
            .tree()
            .bounds(r.region("Optical primitive matrix")?)?;
        assert!(
            section.origin().y() < 170.,
            "matrix did not scroll into view {section:?}"
        );
        r.key(
            KeyCode::KeyK,
            KeyModifiers {
                meta: cfg!(target_os = "macos"),
                control: !cfg!(target_os = "macos"),
                ..Default::default()
            },
        )?;
        r.text_input("Gallery")?;
        r.key(KeyCode::ArrowDown, keys)?;
        r.key(KeyCode::Enter, keys)
            .map_err(|e| format!("enter: {e}"))?;
        assert!(!r.window.host().state.palette_open.get()?);
        assert_eq!(r.window.host().state.active_view.get()?, 1);
        assert_eq!(r.window.host().state.gallery_screen.get()?, 1);
        Ok(())
    }
}
