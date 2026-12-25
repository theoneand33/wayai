use crate::{AppId, WindowId};

/// A window, with its place in output pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowInfo {
    pub id: WindowId,
    /// The launched app it belongs to, if known.
    pub app: Option<AppId>,
    /// The process that drew it, if known.
    pub pid: Option<u32>,
    /// The desktop file id (Wayland) or window class (X11).
    pub app_id: Option<String>,
    pub title: Option<String>,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    /// Whether it is on screen. The others wait behind it.
    pub shown: bool,
    /// Whether it gets the agent's keys.
    pub active: bool,
}
