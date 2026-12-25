//! End-to-end: stopping a compositor.

mod support;

use std::sync::mpsc;
use std::thread;

/// Enough that a stop which can get lost does.
const TRIES: usize = 300;

#[test]
fn a_compositor_that_is_stopped_right_after_its_start_stops() {
    // Regression: the event loop forgets a stop that comes before it runs.
    let (stopped, all_stopped) = mpsc::channel();
    thread::spawn(move || {
        for _ in 0..TRIES {
            let compositor = support::compositor_with_renderer(
                64,
                48,
                wayai_compositor::RendererChoice::Software,
            );
            // Another handle must not keep it running.
            let _handle = compositor.handle().clone();
            compositor.shutdown().expect("it stops without an error");
        }
        let _ = stopped.send(());
    });
    all_stopped
        .recv_timeout(support::TIMEOUT)
        .expect("every compositor stops");
}
