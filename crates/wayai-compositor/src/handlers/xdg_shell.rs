use smithay::delegate_xdg_dialog;
use smithay::delegate_xdg_shell;
use smithay::desktop::{PopupKind, Window, find_popup_root_surface, get_popup_toplevel_coords};
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel;
use smithay::reexports::wayland_server::protocol::wl_seat::WlSeat;
use smithay::utils::Serial;
use smithay::wayland::shell::xdg::dialog::XdgDialogHandler;
use smithay::wayland::shell::xdg::{
    PopupSurface, PositionerState, ToplevelSurface, XdgShellHandler, XdgShellState,
};

use smithay::reexports::wayland_server::Resource;

use crate::client_state::ClientState;
use crate::geometry;
use crate::state::State;
use crate::window_stack;

impl XdgShellHandler for State {
    fn xdg_shell_state(&mut self) -> &mut XdgShellState {
        &mut self.xdg_shell_state
    }

    /// A toplevel fills the output, unless it turns out to be a dialog; see
    /// [`State::configure_first`].
    /// The configure itself is sent on the surface's first commit.
    fn new_toplevel(&mut self, surface: ToplevelSurface) {
        let app = surface
            .wl_surface()
            .client()
            .and_then(|client| client.get_data::<ClientState>().and_then(|data| data.app));
        let size = geometry::logical_size(self.resolution_of(app));
        surface.with_pending_state(|state| {
            state.size = Some(size);
            state.states.set(xdg_toplevel::State::Fullscreen);
            state.states.set(xdg_toplevel::State::Activated);
        });
        // Shown once it has drawn; see `WindowStack`.
        self.windows
            .add_pending(Window::new_wayland_window(surface));
    }

    fn toplevel_destroyed(&mut self, surface: ToplevelSurface) {
        if self.windows.remove(surface.wl_surface()) {
            self.show_visible();
        }
    }

    fn new_popup(&mut self, surface: PopupSurface, positioner: PositionerState) {
        surface.with_pending_state(|state| state.positioner = positioner);
        self.keep_on_screen(&surface);
        if let Err(err) = self.popups.track_popup(PopupKind::Xdg(surface)) {
            tracing::warn!(?err, "failed to track popup");
        }
    }

    fn reposition_request(
        &mut self,
        surface: PopupSurface,
        positioner: PositionerState,
        token: u32,
    ) {
        surface.with_pending_state(|state| state.positioner = positioner);
        self.keep_on_screen(&surface);
        surface.send_repositioned(token);
    }

    /// A menu asks for the keyboard. Only popups of windows on screen may grab; others are
    /// closed right away, as the protocol allows.
    fn grab(&mut self, surface: PopupSurface, _seat: WlSeat, _serial: Serial) {
        let root = find_popup_root_surface(&PopupKind::Xdg(surface.clone())).ok();
        let shown = self.shown_surfaces();
        if !root.is_some_and(|root| shown.contains(&root)) {
            surface.send_popup_done();
            return;
        }
        self.popup_grabs.push(surface);
        self.focus_keyboard();
    }

    fn popup_destroyed(&mut self, surface: PopupSurface) {
        self.note_screen_change();
        if self.popup_grabs.remove(surface.wl_surface()) {
            self.focus_keyboard();
        }
    }

    // Windows stay fullscreen at the output size whatever the app asks for.
    fn maximize_request(&mut self, _surface: ToplevelSurface) {}

    fn fullscreen_request(
        &mut self,
        _surface: ToplevelSurface,
        _output: Option<smithay::reexports::wayland_server::protocol::wl_output::WlOutput>,
    ) {
    }
}

impl XdgDialogHandler for State {}

impl State {
    /// Before a toplevel's first configure, when its parent is known: a dialog may choose its
    /// own size, so that the agent sees what it is about.
    pub fn configure_first(&self, window: &Window) {
        let Some(toplevel) = window.toplevel() else {
            return;
        };
        let parent = toplevel.parent();
        let Some(parent) = parent.and_then(|parent| self.windows.find(&parent)) else {
            return;
        };
        window_stack::mark_dialog(window);
        let screen = self.output_rect(window_stack::app_of(parent)).size;
        toplevel.with_pending_state(|state| {
            state.states.unset(xdg_toplevel::State::Fullscreen);
            state.size = None;
            state.bounds = Some(screen);
        });
    }

    /// Places the popup as its positioner allows, moved or flipped to stay on the output.
    fn keep_on_screen(&self, popup: &PopupSurface) {
        let kind = PopupKind::Xdg(popup.clone());
        let root = find_popup_root_surface(&kind).ok();
        let window = root.and_then(|root| self.windows.find(&root));
        let mut screen = self.output_rect(window.and_then(window_stack::app_of));
        // The positioner counts from the popup's parent.
        screen.loc -= window
            .map(|window| self.place_of(window))
            .unwrap_or_default();
        screen.loc -= get_popup_toplevel_coords(&kind);
        popup.with_pending_state(|state| {
            state.geometry = state.positioner.get_unconstrained_geometry(screen);
        });
    }
}

delegate_xdg_shell!(State);
delegate_xdg_dialog!(State);
