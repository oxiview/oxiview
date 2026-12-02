//! Captured dragging and click recognition in logical window coordinates.

use super::{Layout, RESET, SplitAxis, cursor};
use oxiview_base::Point;
use oxiview_core::{NodeId, PointerEventKind, UiCommands, UiPointerEvent, UiTree, View};
use oxiview_platform::PointerButton;
use oxiview_reactive::Signal;
use std::time::Duration;

const DOUBLE_CLICK_INTERVAL: Duration = Duration::from_millis(500);
const CLICK_SLOP: f64 = 4.;

pub(super) fn bind(handle: View, axis: SplitAxis, layout: Layout, ratio: Signal<f64>) -> View {
    let mut pointer = Pointer {
        axis,
        layout,
        ratio,
        drag: None,
        last_click: None,
    };
    handle.on_pointer(move |event, tree, commands| pointer.deliver(event, tree, commands))
}

struct Pointer {
    axis: SplitAxis,
    layout: Layout,
    ratio: Signal<f64>,
    drag: Option<Drag>,
    last_click: Option<Click>,
}

struct Drag {
    // Retain the exact grabbed point even when the divider moves under capture.
    offset: f64,
    last_position: f64,
    click: Option<Click>,
    cursor: Option<NodeId>,
}

#[derive(Clone, Copy)]
struct Click {
    position: Point,
    timestamp: Duration,
}

impl Click {
    fn is_near(self, point: Point) -> bool {
        (point.x() - self.position.x()).hypot(point.y() - self.position.y()) <= CLICK_SLOP
    }

    fn matches(self, position: Point, timestamp: Duration) -> bool {
        self.is_near(position)
            && timestamp
                .checked_sub(self.timestamp)
                .is_some_and(|elapsed| elapsed <= DOUBLE_CLICK_INTERVAL)
    }
}

impl Pointer {
    fn deliver(&mut self, event: &UiPointerEvent, tree: &UiTree, commands: &mut UiCommands) {
        let id = event.current_target;
        let primary = event.button == Some(PointerButton::Primary);
        if event.kind == PointerEventKind::Cancel {
            // Core releases capture on cancellation, including while removing the holder.
            if let Some(drag) = self.drag.take() {
                cursor::end(commands, tree, drag.cursor);
            }
            self.last_click = None;
            return;
        }
        if self.drag.is_none() && !(primary && event.kind == PointerEventKind::Down) {
            return;
        }
        if !tree
            .interaction_state(id)
            .is_ok_and(|state| !state.disabled)
        {
            if let Some(drag) = self.drag.take() {
                cursor::end(commands, tree, drag.cursor);
                commands.release_capture(id);
            }
            self.last_click = None;
            return;
        }
        match event.kind {
            PointerEventKind::Down
                if primary && self.drag.is_none() && tree.capture_holder().is_none() =>
            {
                if let Some(mut drag) = self.begin(event, tree) {
                    commands.capture(id);
                    drag.cursor = cursor::begin(commands, id, tree);
                    self.drag = Some(drag);
                    commands.stop_propagation();
                }
            }
            PointerEventKind::Move => {
                self.resize(event, tree);
                commands.stop_propagation();
            }
            PointerEventKind::Up if primary => {
                self.resize(event, tree);
                if let Some(drag) = self.drag.take() {
                    self.finish(drag.click, event, commands);
                    cursor::end(commands, tree, drag.cursor);
                }
                commands.release_capture(id);
                commands.stop_propagation();
            }
            _ => {}
        }
    }

    fn begin(&self, event: &UiPointerEvent, tree: &UiTree) -> Option<Drag> {
        let position = self.coordinate(event, tree)?;
        let ratio = self.layout.clamp_ratio(self.ratio.get().ok()?);
        Some(Drag {
            offset: position - ratio * self.layout.extent(),
            last_position: position,
            click: Some(Click {
                position: event.position,
                timestamp: event.timestamp,
            }),
            cursor: None,
        })
    }

    fn resize(&mut self, event: &UiPointerEvent, tree: &UiTree) {
        let Some(position) = self.coordinate(event, tree) else {
            return;
        };
        let Some(drag) = &mut self.drag else { return };
        drag.click = drag.click.filter(|click| click.is_near(event.position));
        // A plain click leaves the caller's preferred ratio intact when layout is constrained.
        if position == drag.last_position {
            return;
        }
        drag.last_position = position;
        let extent = self.layout.extent();
        if extent > 0. {
            let requested = (position - drag.offset) / extent;
            if requested.is_finite() {
                let _ = self
                    .ratio
                    .set_if_changed(self.layout.clamp_ratio(requested));
            }
        }
    }

    fn finish(&mut self, click: Option<Click>, event: &UiPointerEvent, commands: &mut UiCommands) {
        let previous = self.last_click.take();
        if let Some(click) = click.filter(|click| click.matches(event.position, event.timestamp)) {
            if previous.is_some_and(|prior| prior.matches(click.position, click.timestamp)) {
                commands.invoke_action(event.current_target, RESET);
            } else {
                self.last_click = Some(click);
            }
        }
    }

    fn coordinate(&self, event: &UiPointerEvent, tree: &UiTree) -> Option<f64> {
        let id = event.current_target;
        let divider = tree.parent(id).ok()??;
        let root = tree.parent(divider).ok()??;
        // The local input has already been mapped through enclosing presentation transforms.
        let handle = self.axis.coordinate(tree.layout_bounds(id).ok()?.origin());
        let root = self
            .axis
            .coordinate(tree.layout_bounds(root).ok()?.origin());
        let position = handle - root + self.axis.coordinate(event.local_position);
        position.is_finite().then_some(position)
    }
}
