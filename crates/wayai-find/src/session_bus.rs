use std::path::Path;
use std::process::{Child, Command, Stdio};

use crate::FindError;
use crate::a11y_bus::{read_address, stop};

/// A private D-Bus session bus for the apps wayai launches. Many apps ask on the bus whether
/// they run already, and then open their window there: on the user's own bus, that would be
/// on the user's screen. What the bus starts belongs to wayai's screen too. Stops when this is
/// dropped.
#[derive(Debug)]
pub struct SessionBus {
    address: String,
    daemon: Child,
}

impl SessionBus {
    /// Starts the bus with its socket in `folder`, for apps on the compositor with this
    /// socket name.
    ///
    /// # Errors
    /// `dbus-daemon` is missing or does not report an address.
    pub fn start(folder: &Path, wayland_display: &str) -> Result<Self, FindError> {
        let socket = folder.join("bus");
        let mut daemon = Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--print-address"])
            .arg(format!("--address=unix:path={}", socket.display()))
            // What it starts gets its environment.
            .env("WAYLAND_DISPLAY", wayland_display)
            .env("XDG_SESSION_TYPE", "wayland")
            .env_remove("DISPLAY")
            .env_remove("DBUS_SESSION_BUS_ADDRESS")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|err| FindError::BusStart(format!("dbus-daemon: {err}")))?;
        match read_address(&mut daemon) {
            Ok(address) => Ok(Self { address, daemon }),
            Err(err) => {
                stop(&mut daemon);
                Err(err)
            }
        }
    }

    /// What launched apps need to find it.
    #[must_use]
    pub fn app_env(&self) -> Vec<(String, String)> {
        vec![("DBUS_SESSION_BUS_ADDRESS".to_owned(), self.address.clone())]
    }
}

impl Drop for SessionBus {
    fn drop(&mut self) {
        stop(&mut self.daemon);
    }
}
