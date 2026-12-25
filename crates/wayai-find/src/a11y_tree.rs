//! Reading the visible app's accessibility tree from the private AT-SPI bus.

use std::time::Duration;

use wayai_core::{Region, Resolution, ScreenPoint, WindowInfo};
use zbus::Connection;
use zbus::zvariant::{OwnedObjectPath, OwnedValue};

use crate::{Element, FindError, Source};

const REGISTRY: &str = "org.a11y.atspi.Registry";
const ROOT: &str = "/org/a11y/atspi/accessible/root";
const ACCESSIBLE: &str = "org.a11y.atspi.Accessible";
const COMPONENT: &str = "org.a11y.atspi.Component";
/// `ATSPI_STATE_SHOWING`: the element is on screen (its ancestors are visible too).
const SHOWING: u32 = 25;
/// `ATSPI_COORD_TYPE_WINDOW`: relative to the element's window.
const WINDOW_COORDS: u32 = 1;
/// Elements visited per app at most, so a huge tree cannot stall the agent.
const MAX_NODES: usize = 5000;
const MAX_DEPTH: usize = 64;
/// A whole lookup gives up after this; an app that hangs must not hang the tool.
const TIMEOUT: Duration = Duration::from_secs(5);

/// One node waiting to be visited.
struct Pending {
    bus: String,
    path: OwnedObjectPath,
    depth: usize,
    in_popup: bool,
    /// Where the window it is in starts on the screen.
    origin: (i32, i32),
}

/// The showing, named elements of the apps in process group `process_group` (a wayai app's
/// pid), within `screen`, on which `windows` are shown. Hidden subtrees (closed menus, other tabs) are skipped.
///
/// # Errors
/// The bus cannot be reached, or the lookup takes longer than five seconds.
pub async fn elements(
    address: &str,
    process_group: u32,
    screen: Resolution,
    windows: &[WindowInfo],
) -> Result<Vec<Element>, FindError> {
    tokio::time::timeout(TIMEOUT, collect(address, process_group, screen, windows))
        .await
        .map_err(|_| FindError::Accessibility("the app took too long to answer".to_owned()))?
}

async fn collect(
    address: &str,
    process_group: u32,
    screen: Resolution,
    windows: &[WindowInfo],
) -> Result<Vec<Element>, FindError> {
    let connection = zbus::connection::Builder::address(address)
        .map_err(failed)?
        .build()
        .await
        .map_err(failed)?;
    let apps: Vec<(String, OwnedObjectPath)> =
        call(&connection, REGISTRY, ROOT, ACCESSIBLE, "GetChildren", &()).await?;
    let mut elements = Vec::new();
    for (bus, path) in apps {
        if group_of_bus(&connection, &bus).await != Some(process_group) {
            continue;
        }
        walk(&connection, bus, path, screen, windows, &mut elements).await;
    }
    Ok(elements)
}

/// Visits an app's showing elements, collecting the named ones.
async fn walk(
    connection: &Connection,
    bus: String,
    path: OwnedObjectPath,
    screen: Resolution,
    windows: &[WindowInfo],
    elements: &mut Vec<Element>,
) {
    let mut stack = vec![Pending {
        bus,
        path,
        depth: 0,
        in_popup: false,
        origin: (0, 0),
    }];
    let mut visited = 0;
    while let Some(mut node) = stack.pop() {
        visited += 1;
        if visited > MAX_NODES || node.depth > MAX_DEPTH {
            break;
        }
        if node.depth > 0 && !is_showing(connection, &node).await {
            continue;
        }
        // An app's children are its windows.
        if node.depth == 1 {
            node.origin = origin(windows, name(connection, &node).await.as_deref());
        }
        let role: String = call(
            connection,
            &node.bus,
            &node.path,
            ACCESSIBLE,
            "GetRoleName",
            &(),
        )
        .await
        .unwrap_or_default();
        let in_popup = node.in_popup || role == "popup menu";
        if let Some(element) = element(connection, &node, &role, in_popup, screen).await {
            elements.push(element);
        }
        let children: Vec<(String, OwnedObjectPath)> = call(
            connection,
            &node.bus,
            &node.path,
            ACCESSIBLE,
            "GetChildren",
            &(),
        )
        .await
        .unwrap_or_default();
        // Reversed, so children are visited in order.
        stack.extend(children.into_iter().rev().map(|(bus, path)| Pending {
            bus,
            path,
            depth: node.depth + 1,
            in_popup,
            origin: node.origin,
        }));
    }
}

/// The node as an element, if it has a name and a visible box on screen.
async fn element(
    connection: &Connection,
    node: &Pending,
    role: &str,
    in_popup: bool,
    screen: Resolution,
) -> Option<Element> {
    let name = name(connection, node).await?;
    if name.trim().is_empty() {
        return None;
    }
    let (x, y, width, height): (i32, i32, i32, i32) = call(
        connection,
        &node.bus,
        &node.path,
        COMPONENT,
        "GetExtents",
        &(WINDOW_COORDS,),
    )
    .await
    .ok()?;
    Some(Element {
        text: name,
        role: Some(role.to_owned()),
        region: clip(
            x.saturating_add(node.origin.0),
            y.saturating_add(node.origin.1),
            width,
            height,
            screen,
        )?,
        in_popup,
        source: Source::Accessibility,
    })
}

/// Where the window with this title starts: the topmost of them, or if none has it, the one
/// the agent types into.
fn origin(windows: &[WindowInfo], title: Option<&str>) -> (i32, i32) {
    let has_title = |window: &&WindowInfo| title.is_some() && window.title.as_deref() == title;
    let titled = windows.iter().rev().find(has_title);
    let window = titled.or_else(|| windows.iter().find(|window| window.active));
    window.map_or((0, 0), |window| (window.x, window.y))
}

async fn is_showing(connection: &Connection, node: &Pending) -> bool {
    let states: Vec<u32> = call(
        connection,
        &node.bus,
        &node.path,
        ACCESSIBLE,
        "GetState",
        &(),
    )
    .await
    .unwrap_or_default();
    states.first().is_some_and(|low| low & (1 << SHOWING) != 0)
}

async fn name(connection: &Connection, node: &Pending) -> Option<String> {
    let value: OwnedValue = call(
        connection,
        &node.bus,
        &node.path,
        "org.freedesktop.DBus.Properties",
        "Get",
        &(ACCESSIBLE, "Name"),
    )
    .await
    .ok()?;
    String::try_from(value).ok()
}

/// The process group of the process behind `bus`: wayai apps run in their own group, whose
/// id is the app's pid.
async fn group_of_bus(connection: &Connection, bus: &str) -> Option<u32> {
    let pid: u32 = call(
        connection,
        "org.freedesktop.DBus",
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "GetConnectionUnixProcessID",
        &(bus,),
    )
    .await
    .ok()?;
    process_group(pid)
}

/// The process group of `pid`, from `/proc/<pid>/stat` (the field after state and ppid).
fn process_group(pid: u32) -> Option<u32> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let after_name = &stat[stat.rfind(')')? + 1..];
    after_name.split_whitespace().nth(2)?.parse().ok()
}

/// The part of the box `(x, y, width, height)` on the screen, if any.
fn clip(x: i32, y: i32, width: i32, height: i32, screen: Resolution) -> Option<Region> {
    let right = x
        .saturating_add(width)
        .min(i32::try_from(screen.width()).ok()?);
    let bottom = y
        .saturating_add(height)
        .min(i32::try_from(screen.height()).ok()?);
    let (left, top) = (x.max(0), y.max(0));
    let size = Resolution::new(
        u32::try_from(right - left).ok()?,
        u32::try_from(bottom - top).ok()?,
    )
    .ok()?;
    let origin = ScreenPoint::new(u32::try_from(left).ok()?, u32::try_from(top).ok()?);
    Some(Region::new(origin, size))
}

async fn call<B, R>(
    connection: &Connection,
    destination: &str,
    path: &str,
    interface: &str,
    method: &str,
    body: &B,
) -> Result<R, FindError>
where
    B: serde::Serialize + zbus::zvariant::DynamicType,
    R: for<'d> zbus::zvariant::DynamicDeserialize<'d>,
{
    let reply = connection
        .call_method(Some(destination), path, Some(interface), method, body)
        .await
        .map_err(failed)?;
    reply.body().deserialize::<R>().map_err(failed)
}

fn failed(err: impl std::fmt::Display) -> FindError {
    FindError::Accessibility(err.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use wayai_core::WindowId;

    #[test]
    fn boxes_are_clipped_to_the_screen() {
        let screen = Resolution::new(100, 50).unwrap();
        let region =
            |x, y, w, h| Region::new(ScreenPoint::new(x, y), Resolution::new(w, h).unwrap());

        assert_eq!(clip(10, 10, 20, 5, screen), Some(region(10, 10, 20, 5)));
        assert_eq!(clip(-5, 40, 20, 20, screen), Some(region(0, 40, 15, 10)));
        assert_eq!(
            clip(0, 0, 0, 0, screen),
            None,
            "an empty box is not visible"
        );
        assert_eq!(clip(200, 0, 10, 10, screen), None);
    }

    #[test]
    fn an_element_counts_from_its_own_window() {
        let window = |title: &str, x, active| WindowInfo {
            id: WindowId::new(1),
            app: None,
            pid: None,
            app_id: None,
            title: Some(title.to_owned()),
            x,
            y: 2 * x,
            width: 10,
            height: 10,
            shown: true,
            active,
        };
        let windows = [window("Editor", 0, false), window("Save As", 30, true)];
        assert_eq!(origin(&windows, Some("Editor")), (0, 0));
        assert_eq!(origin(&windows, Some("Save As")), (30, 60));
        assert_eq!(origin(&windows, Some("Untold")), (30, 60));
        assert_eq!(origin(&[], None), (0, 0));
    }

    #[test]
    fn process_group_reads_proc() {
        let own = std::process::id();
        assert!(process_group(own).is_some());
    }
}
