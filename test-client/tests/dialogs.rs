//! End-to-end: a dialog keeps its size and lies over the window it belongs to, so that the
//! agent sees what it is about.

mod support;

use support::ClientProcess;
use test_client::event::ClientEvent;
use test_client::pattern;
use wayai_compositor::RunningCompositor;
use wayai_core::{InputAction, MouseButton, ScreenPoint, WindowInfo};

fn with_dialog(width: u32, height: u32) -> (RunningCompositor, ClientProcess) {
    let compositor = support::compositor(width, height);
    let client = ClientProcess::launch_with(compositor.socket_name(), &["--dialog"]);
    client.wait_for(|e| matches!(e, ClientEvent::DialogDrew { .. }));
    support::wait_for_screenshot(compositor.handle(), |shot| {
        shot.pixel(width / 2, height / 2) == Some(pattern::DIALOG)
    });
    (compositor, client)
}

fn place(window: &WindowInfo) -> (i32, i32, u32, u32) {
    (window.x, window.y, window.width, window.height)
}

#[test]
fn a_dialog_lies_in_the_middle_of_its_window() {
    let (compositor, _client) = with_dialog(320, 200);

    let shot = support::screenshot(compositor.handle());
    assert_eq!(shot.pixel(100, 60), Some(pattern::DIALOG));
    assert_eq!(shot.pixel(219, 139), Some(pattern::DIALOG));
    assert_eq!(shot.pixel(99, 60), Some(pattern::TOP_LEFT));
    assert_eq!(shot.pixel(220, 139), Some(pattern::BOTTOM_RIGHT));

    let windows = support::list_windows(compositor.handle());
    let [window, dialog] = windows.as_slice() else {
        panic!("two windows are on screen: {windows:#?}");
    };
    assert_eq!(place(window), (0, 0, 320, 200));
    assert_eq!(place(dialog), (100, 60, 120, 80));
    assert_eq!(window.app_id.as_deref(), Some("wayai.test-client"));
    assert!(dialog.active && !window.active, "the dialog has the keys");
}

#[test]
fn a_dialog_is_never_larger_than_the_screen() {
    let (compositor, client) = with_dialog(100, 60);
    client.wait_for(|e| {
        matches!(
            e,
            ClientEvent::DialogDrew {
                width: 100,
                height: 60
            }
        )
    });
    drop(compositor);
}

#[test]
fn a_click_beside_a_dialog_gives_its_window_the_keys() {
    let (compositor, client) = with_dialog(320, 200);

    let at = ScreenPoint::new(20, 30);
    let button = MouseButton::Left;
    support::input(compositor.handle(), InputAction::Click { at, button }).unwrap();

    client.wait_for(|e| {
        matches!(e, ClientEvent::Button { pressed: true, x, y, .. } if (*x, *y) == (20.0, 30.0))
    });
    let windows = support::list_windows(compositor.handle());
    let active: Vec<bool> = windows.iter().map(|window| window.active).collect();
    assert_eq!(active, [true, false]);
}
