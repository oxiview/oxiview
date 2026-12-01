//! Window-free M9 workloads against the headless desktop adapter.

use oxiview_base::Size;
use oxiview_platform::{
    DesktopCommand, DesktopEvent, DesktopRequest, DesktopResponse, Menu, MenuItem, MenuItemId,
    OpenPanelKind, Platform, PlatformCommand, RequestId, WindowAttributes, WindowEndpoint,
    WindowEvent,
};
use oxiview_platform_headless::{Driver, HeadlessPlatform};
use std::{path::PathBuf, sync::mpsc, thread, time::Duration};

type Endpoints = [Box<dyn WindowEndpoint>; 2];

const MENU_ITEM: MenuItemId = MenuItemId(8);
const PANEL_SAMPLE_SIZE: u32 = 64;

fn main() {
    divan::main();
}

#[expect(
    clippy::expect_used,
    reason = "a failed fixture operation invalidates the benchmark measurement"
)]
fn with_two_windows(measure: impl FnOnce(Driver, Endpoints)) {
    thread::scope(|scope| {
        let (send, receive) = mpsc::sync_channel(0);
        let event_loop = scope.spawn(move || {
            let (platform, driver) = HeadlessPlatform::new(Duration::from_millis(16))
                .expect("headless benchmark platform");
            platform
                .run(move |ctx| {
                    let mut create = |title: &str| {
                        ctx.create_window(WindowAttributes {
                            title: title.into(),
                            logical_size: Size::new(960.0, 640.0),
                            resize_timeout: Duration::from_millis(100),
                        })
                        .map(|window| window.endpoint)
                    };
                    let endpoints = [create("Notes")?, create("Reference")?];
                    assert!(send.send((driver, endpoints)).is_ok());
                    Ok(())
                })
                .expect("headless benchmark event loop");
        });
        let (driver, mut endpoints) = receive.recv().expect("two live headless windows");
        assert_ne!(endpoints[0].id(), endpoints[1].id());
        for endpoint in &mut endpoints {
            let token = match endpoint.wait_event().expect("initial window event") {
                WindowEvent::Resized { token, .. } => Some(token),
                _ => None,
            }
            .expect("expected initial resize");
            endpoint
                .acknowledge_resize(token)
                .expect("acknowledge initial resize");
        }
        measure(driver, endpoints);
        event_loop.join().expect("headless benchmark event loop");
    });
}

fn command(id: RequestId, command: DesktopCommand) -> PlatformCommand {
    PlatformCommand::Desktop(DesktopRequest { id, command })
}

fn response(id: RequestId, response: DesktopResponse) -> WindowEvent {
    WindowEvent::Desktop(DesktopEvent::Response {
        id,
        result: Ok(response),
    })
}

#[expect(
    clippy::expect_used,
    reason = "a failed fixture operation invalidates the benchmark measurement"
)]
fn next_event(endpoint: &mut dyn WindowEndpoint) -> WindowEvent {
    endpoint
        .poll_event()
        .expect("poll live endpoint")
        .expect("desktop event ready")
}

fn workbench_menu() -> Vec<Menu> {
    let mut next_id = 0;
    [
        ("File", ["New", "Open…", "Save"]),
        ("Edit", ["Cut", "Copy", "Paste"]),
        ("View", ["Zoom In", "Zoom Out", "Show Sidebar"]),
    ]
    .into_iter()
    .map(|(title, items)| Menu {
        title: title.into(),
        items: items
            .into_iter()
            .map(|title| {
                let id = MenuItemId(next_id);
                next_id += 1;
                MenuItem::Action {
                    id,
                    title: title.into(),
                    enabled: true,
                }
            })
            .collect(),
    })
    .collect()
}

#[divan::bench(sample_count = 100, sample_size = 128)]
#[expect(
    clippy::expect_used,
    reason = "a failed fixture operation invalidates the benchmark measurement"
)]
fn menu_activation_to_endpoint(bencher: divan::Bencher) {
    with_two_windows(|driver, mut endpoints| {
        let request = RequestId(0);
        for endpoint in &mut endpoints {
            endpoint
                .flush_platform(vec![command(
                    request,
                    DesktopCommand::SetMenu(workbench_menu()),
                )])
                .expect("install window menu");
            assert_eq!(
                next_event(endpoint.as_mut()),
                response(request, DesktopResponse::Applied)
            );
        }
        let activate = |endpoint: &mut dyn WindowEndpoint| {
            driver
                .menu_activate(endpoint.id(), MENU_ITEM)
                .expect("activate installed menu item");
            next_event(endpoint)
        };
        for index in 0..endpoints.len() {
            assert_eq!(
                activate(endpoints[index].as_mut()),
                WindowEvent::Desktop(DesktopEvent::MenuActivated(MENU_ITEM))
            );
            assert_eq!(
                endpoints[1 - index].poll_event().expect("other endpoint"),
                None
            );
        }

        let mut targets = (0..endpoints.len()).cycle();
        bencher
            .with_inputs(|| targets.next().expect("two target endpoints"))
            .bench_local_values(|index| activate(endpoints[index].as_mut()));
    });
}

struct PanelExchange {
    request: RequestId,
    commands: [Vec<PlatformCommand>; 2],
    selections: [Vec<PathBuf>; 2],
}

fn panel_exchange(request: RequestId, selections: &[Vec<PathBuf>; 2]) -> PanelExchange {
    PanelExchange {
        request,
        commands: [OpenPanelKind::Folder, OpenPanelKind::MultipleFiles]
            .map(|kind| vec![command(request, DesktopCommand::OpenPanel(kind))]),
        selections: selections.clone(),
    }
}

#[expect(
    clippy::expect_used,
    reason = "a failed fixture operation invalidates the benchmark measurement"
)]
fn dispatch_panels(
    driver: &Driver,
    endpoints: &mut Endpoints,
    exchange: PanelExchange,
) -> [WindowEvent; 2] {
    let PanelExchange {
        request,
        commands,
        selections,
    } = exchange;
    for (endpoint, commands) in endpoints.iter_mut().zip(commands) {
        endpoint
            .flush_platform(commands)
            .expect("dispatch open panel");
    }
    for (endpoint, paths) in endpoints.iter().zip(selections).rev() {
        driver
            .desktop_panel_reply(endpoint.id(), request, Ok(Some(paths)))
            .expect("complete open panel for its window and request");
    }
    endpoints
        .each_mut()
        .map(|endpoint| next_event(endpoint.as_mut()))
}

#[divan::bench(sample_count = 100, sample_size = PANEL_SAMPLE_SIZE)]
#[expect(
    clippy::expect_used,
    reason = "a failed fixture operation invalidates the benchmark measurement"
)]
fn file_panel_round_trip_pair(bencher: divan::Bencher) {
    with_two_windows(|driver, mut endpoints| {
        let selections = [
            vec![PathBuf::from("/workbench/notes")],
            [
                "/workbench/reference/notes.md",
                "/workbench/reference/checklist.md",
                "/workbench/reference/reading.txt",
            ]
            .map(PathBuf::from)
            .to_vec(),
        ];
        let preflight = RequestId(0);
        assert_eq!(
            dispatch_panels(
                &driver,
                &mut endpoints,
                panel_exchange(preflight, &selections)
            ),
            selections
                .clone()
                .map(|paths| response(preflight, DesktopResponse::Panel(Some(paths))))
        );

        let windows = endpoints.each_ref().map(|endpoint| endpoint.id());
        let mut iteration = 0u64;
        bencher
            .with_inputs(|| {
                // Divan prepares all inputs for a sample before timing it.
                if iteration.is_multiple_of(u64::from(PANEL_SAMPLE_SIZE)) {
                    for window in windows {
                        driver
                            .take_desktop_requests(window)
                            .expect("drain panel trace");
                    }
                }
                iteration += 1;
                panel_exchange(RequestId(iteration), &selections)
            })
            .bench_local_values(|exchange| dispatch_panels(&driver, &mut endpoints, exchange));
    });
}
