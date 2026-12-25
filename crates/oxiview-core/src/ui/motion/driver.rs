//! On-demand frame-clock animation drivers attached to retained UI nodes.

use super::{Duration, NodeId, UiError, UiTree};
use crate::ui::{UiCommandSender, UiCommands, commands::Command};

/// Activity state returned by a per-node frame-clock animation driver.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnimationStatus {
    /// Request another frame tick on the next presentation opportunity.
    Active,
    /// Stop requesting frames until woken by [`UiTree::wake_animation_driver`].
    Settled,
}

type DriverCallback =
    Box<dyn FnMut(&mut UiTree, NodeId, Duration) -> Result<AnimationStatus, UiError>>;

pub(super) struct AnimationDriver {
    callback: Option<DriverCallback>,
    status: AnimationStatus,
    eligible: bool,
    last_tick: Option<Duration>,
}

impl UiTree {
    /// Installs a per-frame animation driver on a live node.
    ///
    /// While the node is mounted and unsuppressed and the driver remains
    /// [`AnimationStatus::Active`], [`UiTree::frame_demand`] reports active
    /// style animation and each frame tick invokes `driver` with the monotonic
    /// presentation timestamp. Returning [`AnimationStatus::Settled`] pauses
    /// ticks until [`UiTree::wake_animation_driver`] is called.
    ///
    /// # Errors
    /// Returns an error if the tree is closed or `id` is not live.
    pub fn set_animation_driver(
        &mut self,
        id: NodeId,
        driver: impl FnMut(&mut UiTree, NodeId, Duration) -> Result<AnimationStatus, UiError> + 'static,
    ) -> Result<(), UiError> {
        self.ensure_motion_open()?;
        self.node(id)?;
        let eligible = self.driver_eligible(id)?;
        self.visual.style_motion.drivers.insert(
            id,
            AnimationDriver {
                callback: Some(Box::new(driver)),
                status: AnimationStatus::Active,
                eligible,
                last_tick: None,
            },
        );
        self.publish_style_demand();
        Ok(())
    }

    /// Removes a node's animation driver and returns whether one was installed.
    ///
    /// # Errors
    /// Returns an error if the tree is closed or `id` is not live.
    pub fn clear_animation_driver(&mut self, id: NodeId) -> Result<bool, UiError> {
        self.ensure_motion_open()?;
        self.node(id)?;
        let removed = self.visual.style_motion.drivers.remove(&id).is_some();
        if removed {
            self.publish_style_demand();
        }
        Ok(removed)
    }

    /// Wakes a previously settled animation driver so it requests frames again.
    ///
    /// # Errors
    /// Returns an error if the tree is closed or `id` is not live.
    pub fn wake_animation_driver(&mut self, id: NodeId) -> Result<(), UiError> {
        self.ensure_motion_open()?;
        self.node(id)?;
        let eligible = self.driver_eligible(id)?;
        if let Some(entry) = self.visual.style_motion.drivers.get_mut(&id) {
            entry.status = AnimationStatus::Active;
            entry.eligible = eligible;
            entry.last_tick = None;
            self.publish_style_demand();
        }
        Ok(())
    }

    pub(super) fn animation_driver_active(&self) -> bool {
        self.visual
            .style_motion
            .drivers
            .values()
            .any(|driver| driver.status == AnimationStatus::Active && driver.eligible)
    }

    fn driver_eligible(&self, id: NodeId) -> Result<bool, UiError> {
        Ok(!self.arena.closing && self.interaction.state.visible && !self.suppressed(id)?)
    }

    pub(in crate::ui) fn refresh_animation_drivers(&mut self) -> Result<(), UiError> {
        if self.visual.style_motion.drivers.is_empty() {
            return Ok(());
        }
        let ids: Vec<NodeId> = self.visual.style_motion.drivers.keys().copied().collect();
        for id in ids {
            let eligible = self.contains(id) && self.driver_eligible(id)?;
            if let Some(entry) = self.visual.style_motion.drivers.get_mut(&id) {
                entry.eligible = eligible;
            }
        }
        self.publish_style_demand();
        Ok(())
    }

    pub(super) fn advance_animation_drivers(&mut self, at: Duration) -> Result<bool, UiError> {
        if !self.animation_driver_active() {
            return Ok(false);
        }
        let candidates: Vec<NodeId> = self
            .visual
            .style_motion
            .drivers
            .iter()
            .filter_map(|(&id, entry)| {
                (entry.status == AnimationStatus::Active
                    && entry.eligible
                    && entry.last_tick != Some(at))
                .then_some(id)
            })
            .collect();
        let mut ran = false;
        for id in candidates {
            if !self.contains(id) || !self.driver_eligible(id)? {
                if let Some(entry) = self.visual.style_motion.drivers.get_mut(&id) {
                    entry.eligible = false;
                }
                continue;
            }
            let Some(mut callback) = self
                .visual
                .style_motion
                .drivers
                .get_mut(&id)
                .and_then(|entry| entry.callback.take())
            else {
                continue;
            };
            ran = true;
            let outcome = callback(self, id, at);
            if self.contains(id) {
                let eligible = self.driver_eligible(id)?;
                if let Some(entry) = self.visual.style_motion.drivers.get_mut(&id)
                    && entry.callback.is_none()
                {
                    entry.callback = Some(callback);
                    entry.last_tick = Some(at);
                    entry.eligible = eligible;
                    if let Ok(status) = outcome {
                        entry.status = status;
                    }
                }
            }
            if let Err(error) = outcome {
                self.publish_style_demand();
                return Err(error);
            }
        }
        self.publish_style_demand();
        Ok(ran)
    }

    pub(in crate::ui) fn forget_animation_driver(&mut self, id: NodeId) {
        if self.visual.style_motion.drivers.remove(&id).is_some() {
            self.publish_style_demand();
        }
    }

    pub(in crate::ui) fn forget_animation_drivers(&mut self) {
        self.visual.style_motion.drivers.clear();
        self.publish_style_demand();
    }
}

impl UiCommands {
    /// Queues waking a node's settled animation driver.
    pub fn wake_animation_driver(&mut self, id: NodeId) {
        self.push(Command::Mutation(
            id,
            Box::new(move |tree, _, _| tree.wake_animation_driver(id)),
        ));
    }

    /// Queues removal of a node's animation driver.
    pub fn clear_animation_driver(&mut self, id: NodeId) {
        self.push(Command::Mutation(
            id,
            Box::new(move |tree, _, _| tree.clear_animation_driver(id).map(|_| ())),
        ));
    }
}

impl UiCommandSender {
    /// Queues waking a node's settled animation driver.
    pub fn wake_animation_driver(&self, node: NodeId) -> Result<(), UiError> {
        self.mutate(
            node,
            Box::new(move |tree, _, _| tree.wake_animation_driver(node)),
        )
    }

    /// Queues removal of a node's animation driver.
    pub fn clear_animation_driver(&self, node: NodeId) -> Result<(), UiError> {
        self.mutate(
            node,
            Box::new(move |tree, _, _| tree.clear_animation_driver(node).map(|_| ())),
        )
    }
}
