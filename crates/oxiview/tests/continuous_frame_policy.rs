//! Display-timed policy changes through a real managed window and the headless CPU presenter.

use oxiview::{
    AppContext, AppWindow, Color, CornerRadii, FramePolicy, HostTurn, LayerId, Point, Rect, Size,
    UiTree, WindowAttributes, WindowHost,
    desktop::{PointerButton, WindowEvent},
    headless::{HeadlessOutput, HeadlessPlatform, run_headless_multi_window},
    input::{PointerEventKind, UiDiagnostics},
    node,
    style::{Length, Position, Style},
    window::{Brush, Error, FrameSubmission, Primitive},
};
use std::{cell::Cell, rc::Rc, sync::mpsc, thread, time::Duration};

const INTERVAL: Duration = Duration::from_millis(10);
const TIMEOUT: Duration = Duration::from_secs(5);

struct Sample {
    diagnostics: UiDiagnostics,
    pixel: u8,
    sibling: u32,
    static_paints: u32,
    presents: u64,
}

struct Host {
    output: HeadlessOutput,
    frames: mpsc::Sender<Result<Sample, String>>,
    policies: mpsc::Sender<FramePolicy>,
    sibling: Rc<Cell<u32>>,
    static_paints: Rc<Cell<u32>>,
    clicks: u32,
}

impl Host {
    fn sample(&self, tree: &UiTree) -> Result<Sample, String> {
        let output = self.output.snapshot().map_err(|e| e.to_string())?;
        let image = output.image.ok_or("missing presented image")?;
        Ok(Sample {
            diagnostics: tree.diagnostics(),
            pixel: *image.pixels().first().ok_or("missing presented pixel")?,
            sibling: self.sibling.get(),
            static_paints: self.static_paints.get(),
            presents: output.presents,
        })
    }
}

impl WindowHost for Host {
    fn frame_submitted(&mut self, tree: &UiTree, _: FrameSubmission) {
        let _ = self.frames.send(self.sample(tree));
    }

    fn event(
        &mut self,
        event: &WindowEvent,
        tree: &mut UiTree,
        turn: &mut HostTurn<'_>,
    ) -> Result<(), Error> {
        if let WindowEvent::PointerButton { pressed: true, .. } = event {
            self.clicks += 1;
            // The retained callback has run. Both APIs must see the same latest request.
            assert_eq!(tree.frame_policy(), turn.scheduler.frame_policy());
            if self.clicks == 1 {
                turn.scheduler.set_frame_policy(FramePolicy::OnDemand);
            } else if self.clicks == 3 {
                turn.scheduler
                    .set_frame_policy(FramePolicy::ContinuousWindow);
                tree.set_frame_policy(FramePolicy::OnDemand);
            }
        }
        if matches!(event, WindowEvent::PointerLeft { .. }) {
            let _ = self.policies.send(tree.frame_policy());
        }
        Ok(())
    }
}

fn tile(x: f64) -> Style {
    let mut style = Style::default();
    style.layout.position = Position::Absolute;
    style.layout.inset.left = Length::Points(x);
    style.layout.width = Length::Points(4.0);
    style.layout.height = Length::Points(4.0);
    style
}

fn red(value: u8) -> Primitive {
    Primitive::Fill(
        Rect::new(0.0, 0.0, 4.0, 4.0),
        CornerRadii::default(),
        Brush::Solid(Color::from_rgba8(value, 0, 0, 255)),
    )
}

fn window(
    layer: LayerId,
    frames: mpsc::Sender<Result<Sample, String>>,
    policies: mpsc::Sender<FramePolicy>,
) -> AppWindow {
    let attributes = WindowAttributes {
        title: "Continuous frame policy".into(),
        logical_size: Size::new(12.0, 4.0),
        resize_timeout: Duration::from_secs(1),
    };
    AppWindow::try_hosted(attributes, move |context: AppContext, tree| {
        assert_eq!(tree.frame_policy(), FramePolicy::ContinuousWindow);
        let mut calls = 0u8;
        let root = tree.mount(
            tree.root(),
            node()
                .style(tile(0.0))
                .bind_layer_frame(layer, move |_| {
                    calls += 1;
                    vec![red(calls * 20); if calls.is_multiple_of(2) { 1 } else { 2 }]
                })
                .on_pointer(move |event, tree, commands| {
                    if event.kind == PointerEventKind::Down {
                        let next = if tree.frame_policy() == FramePolicy::ContinuousLayer(layer) {
                            FramePolicy::OnDemand
                        } else {
                            FramePolicy::ContinuousLayer(layer)
                        };
                        commands.set_frame_policy(next);
                    }
                }),
        )?;
        let child = tree.mount(root, node())?;
        assert_eq!(tree.node_layer(root), Some(layer));
        assert_eq!(tree.node_layer(child), None);
        assert_eq!(tree.enclosing_layer(child), Some(layer));

        let sibling = Rc::new(Cell::new(0));
        let paints = sibling.clone();
        tree.mount(
            tree.root(),
            node()
                .style(tile(4.0))
                .bind_layer_frame(LayerId::allocate(), move |_| {
                    paints.set(paints.get() + 1);
                    vec![red(127)]
                }),
        )?;
        let static_paints = Rc::new(Cell::new(0));
        let paints = static_paints.clone();
        tree.mount(
            tree.root(),
            node().style(tile(8.0)).bind_content(move || {
                paints.set(paints.get() + 1);
                Ok(vec![red(255)])
            }),
        )?;
        Ok(Host {
            output: context
                .headless_output()
                .ok_or_else(|| Error::Application("missing headless output".into()))?,
            frames,
            policies,
            sibling,
            static_paints,
            clicks: 0,
        })
    })
    .with_frame_policy(FramePolicy::ContinuousWindow)
}

#[test]
fn managed_window_switches_display_cadence_and_refreshes_only_the_selected_content() {
    let layer = LayerId::allocate();
    let (frames_tx, frames) = mpsc::channel();
    let (policy_tx, policies) = mpsc::channel();
    let (ready_tx, ready) = mpsc::channel();
    let worker = thread::spawn(move || {
        let (platform, driver) = HeadlessPlatform::new(INTERVAL).unwrap();
        run_headless_multi_window(
            platform,
            vec![window(layer, frames_tx, policy_tx)],
            move |_, outputs| {
                ready_tx.send((driver, outputs[0].clone())).unwrap();
                Ok(())
            },
        )
    });
    let (driver, (id, output)) = ready.recv_timeout(TIMEOUT).unwrap();
    let next = || frames.recv_timeout(TIMEOUT).unwrap().unwrap();
    let initial = next();
    assert_eq!(initial.presents, 1);
    driver.advance_by(INTERVAL * 3).unwrap();
    for i in 1..=3 {
        let frame = next();
        assert_eq!(frame.presents, 1 + i);
        assert_eq!(frame.sibling, i as u32);
        assert_eq!(frame.diagnostics.content_paints, 2 * i);
        assert_eq!(frame.pixel, i as u8 * 20);
    }

    let click = |expected| {
        for pressed in [true, false] {
            driver
                .pointer_button(
                    id,
                    PointerButton::Primary,
                    pressed,
                    Point::new(1.0, 1.0),
                    None,
                )
                .unwrap();
        }
        // FIFO delivery places this observation after the policy was applied to the endpoint.
        driver.pointer_left(id, None).unwrap();
        assert_eq!(policies.recv_timeout(TIMEOUT).unwrap(), expected);
    };
    let idle = |count| {
        driver.advance_by(INTERVAL * 7).unwrap();
        assert_eq!(driver.counters(id).unwrap().frames, count);
        assert_eq!(output.snapshot().unwrap().presents, count + 1);
    };
    click(FramePolicy::OnDemand);
    idle(3);
    click(FramePolicy::ContinuousLayer(layer));
    driver.advance_by(INTERVAL * 4).unwrap();
    for i in 1..=4 {
        let frame = next();
        assert_eq!(frame.presents, 4 + i);
        assert_eq!(frame.pixel, (3 + i as u8) * 20);
        assert_eq!(frame.sibling, 3);
        assert_eq!(frame.static_paints, initial.static_paints);
        assert_eq!(frame.diagnostics.content_paints, 6 + i);
        assert_eq!(
            frame.diagnostics.layout_passes,
            initial.diagnostics.layout_passes
        );
        assert_eq!(
            frame.diagnostics.scene_builds,
            initial.diagnostics.scene_builds
        );
        assert_eq!(
            frame.diagnostics.painted_nodes,
            initial.diagnostics.painted_nodes
        );
    }
    click(FramePolicy::OnDemand);
    idle(7);
    driver.request_user_close(id).unwrap();
    worker.join().unwrap().unwrap();
}
