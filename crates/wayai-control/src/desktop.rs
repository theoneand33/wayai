//! Reports the windows and who drives, as they change.

use std::sync::Arc;
use std::time::Duration;

use serde::Serialize;
use tokio::sync::watch;
use wayai_core::{Command, CommandSink, DriveControl, WindowInfo, request};

/// How often to look for changes.
const INTERVAL: Duration = Duration::from_millis(16);

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Desktop {
    /// Counts the reports.
    pub number: u64,
    /// The topmost last.
    pub windows: Vec<Window>,
    /// Whether a person has the pointer and the keyboard.
    pub driven: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Window {
    pub id: u64,
    pub pid: Option<u32>,
    pub app_id: String,
    pub title: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub shown: bool,
    pub active: bool,
}

fn window(info: WindowInfo) -> Window {
    Window {
        id: info.id.get(),
        pid: info.pid,
        app_id: info.app_id.unwrap_or_default(),
        title: info.title.unwrap_or_default(),
        x: info.x,
        y: info.y,
        width: info.width,
        height: info.height,
        shown: info.shown,
        active: info.active,
    }
}

/// Follows the desktop until the compositor is gone or nobody listens any more.
pub fn follow(sink: Arc<dyn CommandSink>, drive: Arc<DriveControl>) -> watch::Receiver<Desktop> {
    let (reports, desktop) = watch::channel(Desktop::default());
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(INTERVAL);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        while !reports.is_closed() {
            ticker.tick().await;
            let Ok(windows) = request(sink.as_ref(), Command::ListWindows).await else {
                return;
            };
            let windows: Vec<Window> = windows.into_iter().map(window).collect();
            let driven = drive.is_driven();
            reports.send_if_modified(|last| {
                let is_new = last.number == 0 || last.windows != windows || last.driven != driven;
                if is_new {
                    *last = Desktop {
                        number: last.number + 1,
                        windows,
                        driven,
                    };
                }
                is_new
            });
        }
    });
    desktop
}
