//! Windows of X11 programs on the screen: a window of the X server's becomes a native window with
//! the compositor's title bar, a menu or tooltip a native popup of the window it belongs to.

use super::wm::{Order, Wish};
use super::{About, ServerConn};
use crate::state::{Role, State};
use ultar_surface::proto::{
    Configure, Request, ResizeEdges, Rights, Role as NativeRole, SurfaceId, WindowState,
};
use wayland_protocols::xwayland::shell::v1::server::{
    xwayland_shell_v1, xwayland_shell_v1::XwaylandShellV1, xwayland_surface_v1,
    xwayland_surface_v1::XwaylandSurfaceV1,
};
use wayland_server::backend::{ClientId, ObjectId};
use wayland_server::protocol::wl_surface::WlSurface;
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource};

/// A window of an X11 program on the screen.
pub struct Shown {
    /// Its native surface.
    pub native: SurfaceId,
    /// The X window.
    pub window: u32,
    /// Its newest native configure; popups have none.
    pub configure: Option<Configure>,
    /// A menu or tooltip.
    popup: bool,
}

impl GlobalDispatch<XwaylandShellV1, ()> for State {
    fn bind(
        _: &mut State,
        _: &DisplayHandle,
        _: &Client,
        resource: New<XwaylandShellV1>,
        _: &(),
        data_init: &mut DataInit<'_, State>,
    ) {
        data_init.init(resource, ());
    }

    fn can_view(client: Client, _: &()) -> bool {
        client.get_data::<ServerConn>().is_some()
    }
}

impl Dispatch<XwaylandShellV1, ()> for State {
    fn request(
        state: &mut State,
        _: &Client,
        shell: &XwaylandShellV1,
        request: xwayland_shell_v1::Request,
        _: &(),
        _: &DisplayHandle,
        data_init: &mut DataInit<'_, State>,
    ) {
        let xwayland_shell_v1::Request::GetXwaylandSurface { id, surface } = request else {
            return;
        };
        let known = state.objects.surfaces.get(&surface.id());
        if known.is_none_or(|s| !matches!(s.role, Role::None)) {
            shell.post_error(xwayland_shell_v1::Error::Role, "the surface has a role");
            return;
        }
        data_init.init(id, surface);
    }
}

impl Dispatch<XwaylandSurfaceV1, WlSurface> for State {
    fn request(
        state: &mut State,
        _: &Client,
        _: &XwaylandSurfaceV1,
        request: xwayland_surface_v1::Request,
        surface: &WlSurface,
        _: &DisplayHandle,
        _: &mut DataInit<'_, State>,
    ) {
        // it counts with the next commit, which is the one that shows the window
        if let xwayland_surface_v1::Request::SetSerial {
            serial_lo,
            serial_hi,
        } = request
        {
            let serial = u64::from(serial_hi) << 32 | u64::from(serial_lo);
            state.x11.surfaces.insert(serial, surface.id());
        }
    }

    fn destroyed(state: &mut State, _: ClientId, _: &XwaylandSurfaceV1, surface: &WlSurface) {
        state.x11.surfaces.retain(|_, id| *id != surface.id());
    }
}

/// A surface without a role was committed: if it is an X window's, that window is shown.
pub fn committed(state: &mut State, id: &ObjectId) {
    let serials = state.x11.surfaces.iter();
    let Some(serial) = serials.filter(|(_, s)| *s == id).map(|(n, _)| *n).max() else {
        return;
    };
    let mut windows = state.x11.windows.iter();
    let window = windows.find(|(_, w)| w.serial == Some(serial));
    if let Some(window) = window.map(|(window, _)| *window) {
        show(state, window);
    }
}

/// The surface of `window`, once the server has made it.
fn surface(state: &State, window: u32) -> Option<ObjectId> {
    let serial = state.x11.windows.get(&window)?.serial?;
    state.x11.surfaces.get(&serial).cloned()
}

/// `window` as it is shown now.
fn shown<'a>(state: &'a mut State, window: u32) -> Option<(ObjectId, &'a mut Shown)> {
    let id = surface(state, window)?;
    match &mut state.objects.surfaces.get_mut(&id)?.role {
        Role::X11(shown) => Some((id, shown)),
        _ => None,
    }
}

/// The window a menu belongs to: the one the program names, else the one the person works in.
fn owner(state: &State, about: &About) -> Option<(SurfaceId, (i32, i32))> {
    let of = |id: &ObjectId| match &state.objects.surfaces.get(id)?.role {
        Role::X11(shown) if !shown.popup => Some((shown.native, shown.window)),
        _ => None,
    };
    let named = about.above.and_then(|w| surface(state, w));
    let used = || state.seat.window_focus.as_ref().and_then(of);
    let pointed = || state.seat.pointer_focus.as_ref().and_then(of);
    let (native, window) = named.as_ref().and_then(of).or_else(used).or_else(pointed)?;
    let at = state.x11.windows.get(&window)?.about.as_ref()?.at;
    Some((native, at))
}

/// Shows `window` as soon as everything is there: what the program says of it, its surface and
/// its picture.
pub fn show(state: &mut State, window: u32) {
    let about = state.x11.windows.get(&window).and_then(|w| w.about.clone());
    let (Some(about), Some(id)) = (about, surface(state, window)) else {
        return;
    };
    let ready = (state.objects.surfaces.get(&id))
        .is_some_and(|s| matches!(s.role, Role::None) && s.content.is_some());
    if !ready {
        return;
    }
    let owner = owner(state, &about).filter(|_| about.over);
    let role = owner.map_or(NativeRole::Toplevel, |(parent, at)| NativeRole::Popup {
        parent,
        x: about.at.0 - at.0,
        y: about.at.1 - at.1,
    });
    if !state.native.room(role) {
        // too many windows or menus at once: this one is not seen
        return;
    }
    let r = state.native.create(role, &about.title);
    let Some(native) = state.native_result(r) else {
        return;
    };
    state.objects.by_native.insert(native, id.clone());
    let popup = owner.is_some();
    if let Some(s) = state.objects.surfaces.get_mut(&id) {
        s.role = Role::X11(Box::new(Shown {
            native,
            window,
            configure: None,
            popup,
        }));
        // a window's picture goes with its first configure, a menu's at once
        s.xdg.committed = popup;
    }
    if popup {
        crate::compositor::present(state, &id, Vec::new());
        return;
    }
    say_limits(state, native, &about);
    if about.bare || about.over {
        say_header(state, native, true);
    }
}

fn say_limits(state: &mut State, native: SurfaceId, about: &About) {
    let limits = Request::SetSizeLimits {
        surface: native,
        min: about.least,
        max: about.most,
    };
    let r = state.native.client.send(&limits);
    state.native_result(r);
}

/// The compositor draws a title bar, or (`own`) does not.
fn say_header(state: &mut State, native: SurfaceId, own: bool) {
    if state.rights.contains(Rights::CLIENT_HEADER) {
        let request = Request::ClientHeader {
            surface: native,
            on: own,
        };
        let r = state.native.client.send(&request);
        state.native_result(r);
    }
}

/// The program said something new of `window`; `before`: what it said until now.
pub fn changed(state: &mut State, window: u32, before: Option<About>) {
    let now = state.x11.windows.get(&window).and_then(|w| w.about.clone());
    let (Some(now), Some(before)) = (now, before) else {
        return show(state, window);
    };
    let Some((id, shown)) = shown(state, window) else {
        return show(state, window);
    };
    let (native, popup) = (shown.native, shown.popup);
    if popup {
        if now.at != before.at {
            // a native popup stays where it opened: it opens anew
            take_down(state, &id);
            show(state, window);
        }
        return;
    }
    if now.title != before.title {
        let r = state.native.set_title(native, &now.title);
        state.native_result(r);
    }
    if (now.least, now.most) != (before.least, before.most) {
        say_limits(state, native, &now);
    }
    if now.bare != before.bare {
        say_header(state, native, now.bare);
    }
}

/// `window` left the X screen.
pub fn hide(state: &mut State, window: u32) {
    if let Some(id) = shown(state, window).map(|(id, _)| id) {
        take_down(state, &id);
    }
}

/// Ends the native window of the surface `id`, which stays the X server's.
pub fn take_down(state: &mut State, id: &ObjectId) {
    let Some(s) = state.objects.surfaces.get_mut(id) else {
        return;
    };
    let Role::X11(shown) = std::mem::take(&mut s.role) else {
        return;
    };
    s.xdg.committed = false;
    state.objects.by_native.remove(&shown.native);
    let r = state.native.destroy(shown.native);
    state.native_result(r);
    state.seat.forget(id);
    crate::textinput::lost(state);
}

/// The person (or the compositor) changed the window's size or state. The size of the first
/// configure is a proposal: X11 programs bring their own.
pub fn configured(state: &mut State, id: &ObjectId, c: Configure) {
    let Some(s) = state.objects.surfaces.get_mut(id) else {
        return;
    };
    let Role::X11(shown) = &mut s.role else {
        return;
    };
    s.xdg.acked = c.serial;
    if shown.popup {
        return;
    }
    let before = shown.configure.replace(c);
    let window = shown.window;
    let known = state
        .x11
        .windows
        .get(&window)
        .and_then(|w| w.about.as_ref());
    let proposal = before.is_none() && c.state == WindowState::Normal;
    let size = (c.width, c.height);
    let resized = !proposal && known.is_some_and(|about| about.size != size);
    if resized {
        state.x11.order(Order::Size(window, size));
    }
    if before.map(|b| b.state) != Some(c.state) {
        state.x11.order(Order::State(window, c.state));
    }
    s.xdg.committed = true;
    crate::output::enter_primary(state, id);
    if !resized {
        // the picture it has is the answer
        crate::compositor::present(state, id, Vec::new());
    }
}

/// A program's wish for `window`; moving and resizing need the press the person still holds.
pub fn wish(state: &mut State, window: u32, wish: Wish) {
    let Some(surface) = shown(state, window).map(|(_, s)| s.native) else {
        return;
    };
    let press = state.serials.fresh_user();
    let request = match (wish, press) {
        (Wish::State(state), _) => Request::SetState { surface, state },
        (Wish::Move, Some(serial)) => Request::Move { surface, serial },
        (Wish::Resize(bits), Some(serial)) => Request::Resize {
            surface,
            serial,
            edges: ResizeEdges(bits),
        },
        _ => return,
    };
    let r = state.native.client.send(&request);
    state.native_result(r);
}

/// The person closes the window of the surface `id`.
pub fn close(state: &State, window: u32) {
    state.x11.order(Order::Close(window));
}

/// The compositor gave the keyboard to a window here, or took it.
pub fn keyboard(state: &State) {
    let focus = state.seat.window_focus.as_ref();
    let to = focus.and_then(|id| match &state.objects.surfaces.get(id)?.role {
        Role::X11(shown) if !shown.popup => Some(shown.window),
        _ => None,
    });
    state.x11.order(Order::Focus(to));
}
