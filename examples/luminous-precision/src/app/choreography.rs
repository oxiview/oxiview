//! Showcase navigation and one-shot choreography driven by the host's monotonic clock.

use super::{Error, Host, StudioState, UiTree, failure};
use oxiview::{
    Point,
    luminous::{CometMode, TelemetryMode},
};
use std::time::Duration;

#[derive(Clone, Copy)]
pub(crate) enum StudioCommand {
    Stage,
    Matrix,
    Comet,
    Island,
    Tour,
    Replay,
    Pulse,
    Gallery(usize),
    Compare,
    Theme,
    Glass,
    Palette,
}

impl StudioState {
    pub(crate) fn navigate(&self, command: StudioCommand) {
        use StudioCommand::{Comet, Compare, Gallery, Glass, Island, Matrix, Palette, Theme};
        let view = match command {
            Gallery(screen) => {
                let _ = self.gallery_screen.set_if_changed(screen);
                1
            }
            Compare => 2,
            Glass => 3,
            Theme => return self.toggle_appearance(),
            Palette => {
                let _ = self.palette_open.set_if_changed(true);
                return;
            }
            _ => {
                if matches!(command, Matrix | Comet | Island) {
                    let _ = self.matrix_filter.set_if_changed(0);
                }
                self.pending.set(Some(command));
                0
            }
        };
        let _ = self.active_view.set_if_changed(view);
    }

    pub(crate) fn start_tour(&self) {
        self.request_replay();
        let _ = self.tour_active.set(true);
    }
}

impl Host {
    pub(super) fn sync_choreography(
        &mut self,
        tree: &mut UiTree,
        now: Duration,
        playing: bool,
    ) -> Result<(), Error> {
        let stage = self.state.active_view.get().map_err(failure)? == 0;
        if !stage {
            self.pulse_deadline = None;
            self.intro_deadline = None;
            self.tour_deadline = None;
            self.state
                .tour_active
                .set_if_changed(false)
                .map_err(failure)?;
        } else {
            self.run_pending(tree, now)?;
            self.advance_tour(tree, now)?;
            self.sync_entrance(tree, now)?;
            self.sync_chart(tree, now)?;
            self.sync_pulses(tree, now, playing)?;
        }
        self.sync_commit(tree, now, stage)
    }

    fn run_pending(&mut self, tree: &mut UiTree, now: Duration) -> Result<(), Error> {
        use StudioCommand::{Comet, Island, Pulse, Replay, Stage, Tour};
        let Some(command) = self.state.pending.take() else {
            return Ok(());
        };
        let handles = &self.state.handles;
        if let Some(viewport) = handles.viewport.get().filter(|id| tree.contains(*id)) {
            let target = match command {
                Stage | Replay | Tour => handles.hero.get(),
                Pulse => handles
                    .dag
                    .borrow()
                    .as_ref()
                    .and_then(|dag| dag.stage_content_node()),
                Island => handles
                    .island
                    .borrow()
                    .as_ref()
                    .and_then(|island| island.capsule_node()),
                _ => handles.matrix.get(),
            };
            if let Some(target) = target.filter(|id| tree.contains(*id)) {
                let y = tree.layout_bounds(target)?.origin().y()
                    - tree.layout_bounds(viewport)?.origin().y();
                let inset = match command {
                    Pulse | Island => 190.,
                    _ => 18.,
                };
                tree.set_scroll_offset(viewport, Point::new(0., (y - inset).max(0.)))?;
            }
        }
        match command {
            Comet => {
                if let Some(lab) = handles.border_lab.borrow().as_ref() {
                    let next = if lab.mode() == CometMode::LegacyPolarCompare {
                        CometMode::SingleComet
                    } else {
                        CometMode::LegacyPolarCompare
                    };
                    lab.set_mode(tree, next)?;
                }
            }
            Island => {
                if let Some(island) = handles.island.borrow().as_ref() {
                    island.cycle(tree, now)?;
                }
            }
            Tour => self.state.start_tour(),
            Replay => self.state.request_replay(),
            Pulse => {
                self.state.jitter_odometers();
                self.fire_pulse(tree, now)?;
            }
            _ => {}
        }
        Ok(())
    }

    fn sync_chart(&self, tree: &mut UiTree, now: Duration) -> Result<(), Error> {
        let next = match self.state.chart_mode.get().map_err(failure)? {
            1 => TelemetryMode::Burst,
            2 => TelemetryMode::Calm,
            _ => TelemetryMode::Live,
        };
        if let Some(chart) = self.state.handles.telemetry.borrow().as_ref()
            && chart.mode() != next
            && chart.canvas_node().is_some_and(|id| tree.contains(id))
        {
            chart.set_mode(tree, next, now)?;
        }
        Ok(())
    }

    fn sync_entrance(&mut self, tree: &mut UiTree, now: Duration) -> Result<(), Error> {
        let nonce = self.state.replay_nonce.get().map_err(failure)?;
        if nonce != self.last_replay_nonce {
            self.last_replay_nonce = nonce;
            if let Some(headline) = self.state.handles.blur_headline.borrow().as_ref() {
                headline.replay(tree)?;
            }
            self.metrics(["0.00", "000,000", "000"])?;
            self.intro_deadline = Some(if tree.reduced_motion() {
                now
            } else {
                now + Duration::from_millis(90)
            });
        }
        if self.intro_deadline.is_some_and(|d| now >= d) {
            self.intro_deadline = None;
            self.metrics(["2.14", "100,000", "420"])?;
        }
        let jitter = self.state.jitter_step.get().map_err(failure)?;
        if jitter != self.last_jitter_step {
            self.last_jitter_step = jitter;
            for (cell, delay) in [
                (&self.state.handles.frame_odometer, 0),
                (&self.state.handles.rows_odometer, 60),
                (&self.state.handles.encode_odometer, 120),
            ] {
                if let Some(handle) = cell.borrow().as_ref() {
                    handle.flash(tree, now + Duration::from_millis(delay))?;
                }
            }
        }
        Ok(())
    }

    fn metrics(&self, values: [&str; 3]) -> Result<(), Error> {
        for (signal, value) in [
            self.state.frame_time_text,
            self.state.rows_text,
            self.state.encode_text,
        ]
        .into_iter()
        .zip(values)
        {
            signal.set_if_changed(value.to_owned()).map_err(failure)?;
        }
        Ok(())
    }

    fn fire_pulse(&self, tree: &mut UiTree, now: Duration) -> Result<(), Error> {
        if let Some(dag) = self.state.handles.dag.borrow().as_ref()
            && dag.stage_content_node().is_some_and(|id| tree.contains(id))
        {
            dag.fire_pulse(tree, now)?;
        }
        Ok(())
    }

    fn sync_pulses(
        &mut self,
        tree: &mut UiTree,
        now: Duration,
        playing: bool,
    ) -> Result<(), Error> {
        let query = self.state.dag_query.get().map_err(failure)?;
        let changed = query != self.last_query;
        if changed {
            self.last_query = query;
        }
        let visible = self
            .state
            .handles
            .dag
            .borrow()
            .as_ref()
            .and_then(|dag| dag.stage_content_node())
            .and_then(|id| tree.bounds(id).ok())
            .is_some_and(|bounds| {
                bounds.edges()[3] > 56.
                    && bounds.origin().y()
                        < tree.bounds(tree.root()).map_or(0., |r| r.size().height())
            });
        if !visible && let Some(dag) = self.state.handles.dag.borrow().as_ref() {
            dag.settle_pulses();
        }
        if !playing || !visible {
            self.pulse_deadline = None;
        } else {
            self.pulse_deadline
                .get_or_insert(now + Duration::from_millis(700));
        }
        if changed || self.pulse_deadline.is_some_and(|d| now >= d) {
            self.fire_pulse(tree, now)?;
            if self.pulse_deadline.is_some() {
                self.pulse_deadline = Some(now + Duration::from_millis(3200));
            }
        }
        Ok(())
    }

    fn sync_commit(&mut self, tree: &mut UiTree, now: Duration, stage: bool) -> Result<(), Error> {
        match self.state.commit_phase.get().map_err(failure)? {
            1 => {
                let deadline = *self
                    .commit_deadline
                    .get_or_insert(now + Duration::from_millis(650));
                if now >= deadline {
                    self.state.commit_phase.set(2).map_err(failure)?;
                    self.state
                        .commit_label
                        .set("✓ Committed · 0.38ms".to_owned())
                        .map_err(failure)?;
                    if stage {
                        self.state.jitter_odometers();
                        self.fire_pulse(tree, now)?;
                    }
                    self.commit_deadline = Some(deadline + Duration::from_millis(1450));
                }
            }
            2 if self.commit_deadline.is_some_and(|d| now >= d) => {
                self.state.commit_phase.set(0).map_err(failure)?;
                self.state
                    .commit_label
                    .set("⚡ Commit Frame".into())
                    .map_err(failure)?;
                self.commit_deadline = None;
            }
            _ => {}
        }
        Ok(())
    }

    fn advance_tour(&mut self, tree: &mut UiTree, now: Duration) -> Result<(), Error> {
        if !self.state.tour_active.get().map_err(failure)? {
            self.tour_deadline = None;
            return Ok(());
        }
        if self.tour_deadline.is_none() {
            self.tour_step = 0;
            self.tour_deadline = Some(now + Duration::from_millis(650));
        }
        while let Some(deadline) = self.tour_deadline.filter(|d| now >= *d) {
            let delay = match self.tour_step {
                0 => {
                    self.state.jitter_odometers();
                    self.fire_pulse(tree, now)?;
                    self.pulse_deadline = Some(now + Duration::from_millis(3200));
                    700
                }
                1 => {
                    self.state.chart_mode.set(1).map_err(failure)?;
                    650
                }
                2 => {
                    self.state.profile.set(1).map_err(failure)?;
                    700
                }
                3 => {
                    self.state
                        .open_flip("bento-telemetry", "Luminous 100k-Point Telemetry Engine");
                    1800
                }
                _ => {
                    self.state.flip_open.set(false).map_err(failure)?;
                    self.state.chart_mode.set(0).map_err(failure)?;
                    self.state.tour_active.set(false).map_err(failure)?;
                    self.tour_deadline = None;
                    return Ok(());
                }
            };
            self.tour_step += 1;
            self.tour_deadline = Some(deadline + Duration::from_millis(delay));
        }
        Ok(())
    }
}
