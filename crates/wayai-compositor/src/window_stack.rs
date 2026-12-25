use std::sync::atomic::{AtomicU64, Ordering};

use smithay::backend::renderer::utils::with_renderer_surface_state;
use smithay::desktop::Window;
use smithay::reexports::wayland_server::Resource;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Logical, Rectangle};
use smithay::wayland::compositor::with_states;
use smithay::wayland::seat::WaylandFocus;
use smithay::wayland::shell::xdg::XdgToplevelSurfaceData;
use smithay::xwayland::X11Surface;
use wayai_core::{AppId, WindowId};

use crate::client_state::ClientState;
use crate::x11_app::X11App;

/// All toplevel windows. A window joins the stack, on top, once it has drawn its first
/// buffer; until then it waits in `pending`, so the previous app stays on screen instead of
/// an empty one. The last window in the stack is the only visible window.
#[derive(Debug, Default)]
pub struct WindowStack {
    /// Mapped windows, oldest first.
    windows: Vec<Window>,
    /// Windows that have not drawn anything yet.
    pending: Vec<Window>,
    /// X11 override-redirect windows (menus, tooltips), drawn above the visible window.
    overlays: Vec<Window>,
}

impl WindowStack {
    pub fn add_pending(&mut self, window: Window) {
        self.pending.push(window);
    }

    /// Moves the pending window for `surface` onto the stack once it has a buffer: on top,
    /// or at the bottom if `behind` says so (apps launched in the background). Returns
    /// whether the visible window changed.
    pub fn map_if_ready(&mut self, surface: &WlSurface, behind: impl Fn(&Window) -> bool) -> bool {
        let Some(index) = self.pending.iter().position(|w| owns(w, surface)) else {
            return false;
        };
        if !has_buffer(&self.pending[index]) {
            return false;
        }
        let window = self.pending.remove(index);
        if behind(&window) && !self.windows.is_empty() {
            self.windows.insert(0, window);
            return false;
        }
        self.windows.push(window);
        true
    }

    /// Moves all of `app`'s windows to the top, keeping their order. Returns whether the app
    /// has any window on the stack.
    pub fn raise_app(&mut self, app: AppId) -> bool {
        let (mut raised, rest): (Vec<Window>, Vec<Window>) = self
            .windows
            .drain(..)
            .partition(|window| app_of(window) == Some(app));
        let found = !raised.is_empty();
        self.windows = rest;
        self.windows.append(&mut raised);
        found
    }

    /// Moves a window to the top, and above it the dialogs that belong to it. Returns
    /// whether it is on the stack.
    pub fn raise(&mut self, id: WindowId) -> bool {
        let Some(window) = self
            .windows
            .iter()
            .find(|window| id_of(window) == id)
            .cloned()
        else {
            return false;
        };
        let raised: Vec<bool> = self
            .windows
            .iter()
            .map(|other| *other == window || self.belongs_to(other, &window))
            .collect();
        let mut raised = raised.into_iter();
        // Stable, so the dialogs stay in their order. A dialog is always newer than its window.
        self.windows.sort_by_cached_key(|_| raised.next());
        true
    }

    /// Whether `dialog` lies over `window`, directly or over another dialog of it.
    fn belongs_to(&self, dialog: &Window, window: &Window) -> bool {
        let parents = std::iter::successors(self.dialog_parent(dialog), |w| self.dialog_parent(w));
        // An app can claim that two dialogs belong to each other.
        parents
            .take(self.windows.len())
            .any(|parent| parent == *window)
    }

    /// Every mapped window, the topmost last.
    pub fn all(&self) -> &[Window] {
        &self.windows
    }

    /// Forgets the window whose toplevel owns `surface`. Returns whether the stack (rather
    /// than only the pending list) changed.
    pub fn remove(&mut self, surface: &WlSurface) -> bool {
        self.pending.retain(|window| !owns(window, surface));
        let before = self.windows.len();
        self.windows.retain(|window| !owns(window, surface));
        self.windows.len() != before
    }

    pub fn add_overlay(&mut self, window: Window) {
        self.overlays.push(window);
    }

    pub fn overlays(&self) -> &[Window] {
        &self.overlays
    }

    /// The managed X11 window for `surface`, mapped or pending.
    pub fn find_x11(&self, surface: &X11Surface) -> Option<&Window> {
        self.windows
            .iter()
            .chain(&self.pending)
            .find(|window| window.x11_surface() == Some(surface))
    }

    pub fn is_overlay(&self, surface: &X11Surface) -> bool {
        self.overlays
            .iter()
            .any(|window| window.x11_surface() == Some(surface))
    }

    /// Forgets the X11 window, wherever it is. Returns whether anything on screen changed.
    pub fn remove_x11(&mut self, surface: &X11Surface) -> bool {
        let is_other = |window: &Window| window.x11_surface() != Some(surface);
        self.pending.retain(is_other);
        let before = self.windows.len() + self.overlays.len();
        self.windows.retain(is_other);
        self.overlays.retain(is_other);
        self.windows.len() + self.overlays.len() != before
    }

    /// The window, mapped or pending, whose toplevel owns `surface`.
    pub fn find(&self, surface: &WlSurface) -> Option<&Window> {
        self.windows
            .iter()
            .chain(&self.pending)
            .chain(&self.overlays)
            .find(|window| owns(window, surface))
    }

    pub fn visible(&self) -> Option<&Window> {
        self.windows.last()
    }

    /// The windows on screen, the topmost last: the visible one, and below a dialog the
    /// windows it belongs to, which it does not cover.
    pub fn shown(&self) -> Vec<Window> {
        let mut shown: Vec<Window> = self.visible().cloned().into_iter().collect();
        while let Some(parent) = shown.last().and_then(|window| self.dialog_parent(window)) {
            if shown.contains(&parent) {
                break;
            }
            shown.push(parent);
        }
        shown.reverse();
        shown
    }

    fn dialog_parent(&self, window: &Window) -> Option<Window> {
        if !is_dialog(window) {
            return None;
        }
        let parent = window.toplevel()?.parent()?;
        self.windows.iter().find(|w| owns(w, &parent)).cloned()
    }

    /// The app's managed windows, mapped or pending (not X11 menus and tooltips).
    pub fn of_app(&self, app: AppId) -> impl Iterator<Item = &Window> {
        self.windows
            .iter()
            .chain(&self.pending)
            .filter(move |window| app_of(window) == Some(app))
    }

    /// The app's highest window in the stack.
    pub fn topmost_of_app(&self, app: AppId) -> Option<&Window> {
        self.windows
            .iter()
            .rev()
            .find(|window| app_of(window) == Some(app))
    }
}

/// Marks a window that keeps its own size, centred over the window it belongs to, instead of
/// filling the output. Set before its first configure.
struct Dialog;

pub fn mark_dialog(window: &Window) {
    window.user_data().insert_if_missing(|| Dialog);
}

pub fn is_dialog(window: &Window) -> bool {
    window.user_data().get::<Dialog>().is_some()
}

/// The window's id, given to it when it is first asked for.
pub fn id_of(window: &Window) -> WindowId {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let next = || WindowId::new(NEXT.fetch_add(1, Ordering::Relaxed));
    *window.user_data().get_or_insert(next)
}

/// Whether a dialog blocks the window it belongs to, as far as its app says so.
pub fn is_modal(window: &Window) -> bool {
    window.toplevel().is_some_and(|toplevel| {
        with_states(toplevel.wl_surface(), |states| {
            let data = states.data_map.get::<XdgToplevelSurfaceData>();
            data.and_then(|data| data.lock().ok().map(|data| data.modal))
                .unwrap_or(false)
        })
    })
}

/// The desktop file id of a Wayland window, or the class of an X11 one.
pub fn app_id_of(window: &Window) -> Option<String> {
    if let Some(x11) = window.x11_surface() {
        return Some(x11.class()).filter(|class| !class.is_empty());
    }
    let toplevel = window.toplevel()?;
    with_states(toplevel.wl_surface(), |states| {
        let data = states.data_map.get::<XdgToplevelSurfaceData>()?;
        data.lock().ok()?.app_id.clone()
    })
}

fn owns(window: &Window, surface: &WlSurface) -> bool {
    window.wl_surface().as_deref() == Some(surface)
}

fn has_buffer(window: &Window) -> bool {
    window
        .wl_surface()
        .and_then(|surface| with_renderer_surface_state(&surface, |s| s.buffer().is_some()))
        .unwrap_or(false)
}

/// The app a window belongs to: for Wayland windows, the app whose socket the client
/// connected through; for X11 windows, the app recorded when the window was mapped.
pub fn app_of(window: &Window) -> Option<AppId> {
    if window.is_x11() {
        return window.user_data().get::<X11App>()?.0;
    }
    let client = window.toplevel()?.wl_surface().client()?;
    client.get_data::<ClientState>()?.app
}

/// Configures a managed window to cover `area`, as it was when it first appeared: an xdg
/// toplevel gets a configure with the new size (or keeps it for its initial configure, if it
/// has not had one yet), an X11 window gets a `ConfigureNotify` through the window manager.
pub fn fill(window: &Window, area: Rectangle<i32, Logical>) {
    if let Some(x11) = window.x11_surface() {
        if let Err(err) = x11.configure(area) {
            tracing::warn!(%err, "could not resize X11 window");
        }
        return;
    }
    let Some(toplevel) = window.toplevel() else {
        return;
    };
    toplevel.with_pending_state(|state| state.size = Some(area.size));
    if toplevel.is_initial_configure_sent() {
        toplevel.send_pending_configure();
    }
}

pub fn title_of(window: &Window) -> Option<String> {
    if let Some(x11) = window.x11_surface() {
        return Some(x11.title()).filter(|title| !title.is_empty());
    }
    let toplevel = window.toplevel()?;
    with_states(toplevel.wl_surface(), |states| {
        let data = states.data_map.get::<XdgToplevelSurfaceData>()?;
        data.lock().ok()?.title.clone()
    })
}

pub fn size_of(window: &Window) -> Option<(u32, u32)> {
    let size = window.geometry().size;
    Some((u32::try_from(size.w).ok()?, u32::try_from(size.h).ok()?))
}
