//! Drag and drop inside one window of the app: tabs, files in a list, a piece of text. The person
//! holds the button on that window, so the compositor keeps sending the pointer's way to it; the
//! bridge makes the drag of it (`wl_data_device.enter/motion/leave/drop`) and hands the data's pipe
//! from the app's source to the app's reader – nothing of it leaves the cell, every type may travel.
//!
//! Between windows and to other apps nothing is dragged: the compositor tells neither the source
//! nor a target what happens before the button is released (docs/archiv/integration/ultar-wayland.md).

use crate::seat::of_client;
use crate::state::{Role, State};
use std::os::fd::{AsFd, OwnedFd};
use wayland_server::backend::ObjectId;
use wayland_server::protocol::{
    wl_data_device::WlDataDevice, wl_data_device_manager::DndAction, wl_data_offer,
    wl_data_offer::WlDataOffer, wl_data_source::WlDataSource, wl_surface::WlSurface,
};
use wayland_server::{Resource, WEnum};

/// The press a drag may start from.
#[derive(Clone)]
pub struct Press {
    /// The window it is held on.
    pub window: ObjectId,
    /// Its Wayland serial.
    pub serial: u32,
    /// The button.
    pub button: u16,
}

/// A drag: from its start until the reader is done with the drop.
pub struct Drag {
    /// Where the data comes from; `None`: the app moves something of its own and needs no data.
    source: Option<WlDataSource>,
    /// The window the button is held on.
    window: ObjectId,
    /// The button that ends it.
    button: u16,
    /// Whom it is over: the data devices of the window's connection with their offers.
    over: Vec<(WlDataDevice, Option<WlDataOffer>)>,
    /// The reader takes a type.
    accepted: bool,
    /// What both sides agreed on.
    action: DndAction,
}

/// The drag and the drop being read.
#[derive(Default)]
pub struct Drags {
    /// The button is held down on a window.
    pub press: Option<Press>,
    /// Actions each source allows.
    pub allowed: std::collections::HashMap<ObjectId, DndAction>,
    /// The button is still held.
    active: Option<Drag>,
    /// Dropped, not yet finished by its reader.
    dropped: Option<Drag>,
}

/// `wl_data_device.start_drag`.
pub fn start(
    state: &mut State,
    source: Option<WlDataSource>,
    origin: &WlSurface,
    icon: Option<WlSurface>,
    serial: u32,
) {
    let press = state.drags.press.clone().filter(|p| {
        let held_by = state.objects.surfaces.get(&p.window).map(|s| &s.client);
        let asked_by = state.objects.surfaces.get(&origin.id()).map(|s| &s.client);
        p.serial == serial && held_by.is_some() && held_by == asked_by
    });
    let Some(press) = press.filter(|_| state.drags.active.is_none()) else {
        if let Some(s) = source {
            s.cancelled();
        }
        return;
    };
    // the compositor draws its own pointer: the picture is accepted and not shown
    if let Some(s) = icon.and_then(|i| state.objects.surfaces.get_mut(&i.id())) {
        if matches!(s.role, Role::None) {
            s.role = Role::Cursor;
        }
    }
    if let Some(old) = state.drags.dropped.take() {
        old.end(true);
    }
    crate::input::pointer_leave_current(state);
    state.drags.active = Some(Drag {
        source,
        window: press.window,
        button: press.button,
        over: Vec::new(),
        accepted: false,
        action: DndAction::empty(),
    });
}

impl Drag {
    fn has_offer(&self, offer: &WlDataOffer) -> bool {
        self.over.iter().any(|(_, o)| o.as_ref() == Some(offer))
    }

    /// The reader said what it wants: the action both sides allow, its favourite first.
    fn agree(&mut self, from: DndAction, wanted: DndAction, favourite: DndAction) {
        let both = from & wanted;
        let action = [favourite, DndAction::Copy, DndAction::Move, DndAction::Ask]
            .into_iter()
            .find(|a| !a.is_empty() && both.contains(*a))
            .unwrap_or(DndAction::empty());
        if action == self.action {
            return;
        }
        self.action = action;
        for offer in self.over.iter().filter_map(|(_, o)| o.as_ref()) {
            if offer.version() >= 3 {
                offer.action(action);
            }
        }
        if let Some(s) = self.source.as_ref().filter(|s| s.version() >= 3) {
            s.action(action);
        }
    }

    /// Whether a release here is a drop: the reader takes it, and (since version 3) both agreed
    /// on what happens. Without a source the app itself decides.
    fn takes(&self) -> bool {
        let Some(source) = &self.source else {
            return true;
        };
        let new = |o: &WlDataOffer| o.version() >= 3;
        let newer = self.over.iter().any(|(_, o)| o.as_ref().is_some_and(new));
        let asks = source.version() >= 3 && newer;
        self.accepted && (!asks || !self.action.is_empty())
    }

    /// The source learns that it is over.
    fn end(self, cancelled: bool) {
        let Some(source) = self.source.filter(Resource::is_alive) else {
            return;
        };
        if cancelled {
            source.cancelled();
        } else if source.version() >= 3 {
            source.dnd_finished();
        }
    }

    fn leave(&mut self) {
        for (device, _) in self.over.drain(..) {
            device.leave();
        }
        self.accepted = false;
        self.action = DndAction::empty();
    }
}

/// Whether the drag takes the pointer on `window` (any other window ends it).
pub fn holds(state: &mut State, window: &ObjectId) -> bool {
    match &state.drags.active {
        Some(d) if &d.window == window => true,
        Some(_) => {
            cancel(state);
            false
        }
        None => false,
    }
}

/// The pointer moved with the button held; `x`, `y` in the window's surface.
pub fn motion(state: &mut State, wl: &WlSurface, x: f64, y: f64) {
    let Some(mut drag) = state.drags.active.take() else {
        return;
    };
    if !inside(state, &drag.window, x, y) {
        drag.leave();
    } else if drag.over.is_empty() {
        enter(state, &mut drag, wl, x, y);
    } else {
        let time = state.now_ms();
        for (device, _) in &drag.over {
            device.motion(time, x, y);
        }
    }
    state.drags.active = Some(drag);
}

/// Whether a point of the surface lies in the window (its geometry: without the shadow).
fn inside(state: &State, window: &ObjectId, x: f64, y: f64) -> bool {
    let Some(s) = state.objects.surfaces.get(window) else {
        return false;
    };
    let (x0, y0, w, h) = match (&s.xdg.geometry, &s.content) {
        (Some(g), _) => (g.x, g.y, g.width, g.height),
        (None, Some(c)) => {
            let scale = c.scale.max(1) as u32;
            let shown = s.view.of(c);
            (0, 0, shown.width / scale, shown.height / scale)
        }
        (None, None) => return false,
    };
    let (dx, dy) = (x - f64::from(x0), y - f64::from(y0));
    dx >= 0.0 && dy >= 0.0 && dx < f64::from(w) && dy < f64::from(h)
}

fn enter(state: &mut State, drag: &mut Drag, wl: &WlSurface, x: f64, y: f64) {
    let serial = state.serials.next(0);
    let from = drag.source.as_ref().map(Resource::id);
    let types = from.as_ref().and_then(|id| state.clipboard.sources.get(id));
    let types = types.cloned().unwrap_or_default();
    let allowed = drag.source.as_ref().map(|s| allowed(state, s));
    for device in of_client(&state.clipboard.devices, wl) {
        let mut offer = None;
        if let Some(allowed) = allowed {
            let Some(client) = device.client() else {
                continue;
            };
            let version = device.version();
            let made = client.create_resource::<WlDataOffer, (), State>(&state.dh, version, ());
            let Ok(made) = made else {
                continue;
            };
            device.data_offer(&made);
            for t in &types {
                made.offer(t.clone());
            }
            if made.version() >= 3 {
                made.source_actions(allowed);
            }
            offer = Some(made);
        }
        device.enter(serial, wl, x, y, offer.as_ref());
        drag.over.push((device, offer));
    }
}

/// What a source allows; one from before version 3 knows only copying.
fn allowed(state: &State, source: &WlDataSource) -> DndAction {
    if source.version() < 3 {
        return DndAction::Copy;
    }
    state
        .drags
        .allowed
        .get(&source.id())
        .copied()
        .unwrap_or(DndAction::empty())
}

/// A button went up: `true` when it ended the drag.
pub fn released(state: &mut State, button: u16) -> bool {
    if state
        .drags
        .press
        .as_ref()
        .is_some_and(|p| p.button == button)
    {
        state.drags.press = None;
    }
    let Some(mut drag) = state.drags.active.take_if(|d| d.button == button) else {
        return false;
    };
    if drag.over.is_empty() || !drag.takes() {
        drag.leave();
        drag.end(true);
        return true;
    }
    for (device, _) in &drag.over {
        device.drop();
    }
    if let Some(s) = drag.source.as_ref().filter(|s| s.version() >= 3) {
        s.dnd_drop_performed();
    }
    // the data is read now, with the button up; `finish` or the end of the offer closes it
    if drag.source.is_some() {
        state.drags.dropped = Some(drag);
    }
    true
}

/// Ends the drag without a drop (Escape, the window or the source is gone, the pointer taken).
pub fn cancel(state: &mut State) -> bool {
    let Some(mut drag) = state.drags.active.take() else {
        return false;
    };
    drag.leave();
    drag.end(true);
    true
}

/// A request on an offer of a drag; gives the request back when the offer is the clipboard's.
pub fn offer(
    state: &mut State,
    offer: &WlDataOffer,
    request: wl_data_offer::Request,
) -> Option<wl_data_offer::Request> {
    let mine = |d: &Option<Drag>| d.as_ref().is_some_and(|d| d.has_offer(offer));
    let (active, dropped) = (mine(&state.drags.active), mine(&state.drags.dropped));
    if !active && !dropped {
        return Some(request);
    }
    if matches!(request, wl_data_offer::Request::Finish) {
        if let Some(d) = state.drags.dropped.take_if(|_| dropped) {
            d.end(false);
        }
        return None;
    }
    let slot = if active {
        &state.drags.active
    } else {
        &state.drags.dropped
    };
    let source = slot
        .as_ref()
        .and_then(|d| d.source.clone())
        .filter(Resource::is_alive)?;
    let types = state.clipboard.sources.get(&source.id());
    let has = |t: &String| types.is_some_and(|l| l.contains(t));
    match request {
        wl_data_offer::Request::Accept { mime_type, .. } => {
            let taken = mime_type.filter(has);
            source.target(taken.clone());
            if let Some(d) = &mut state.drags.active {
                d.accepted = taken.is_some();
            }
        }
        wl_data_offer::Request::Receive { mime_type, fd } if has(&mime_type) => {
            hand_over(&source, mime_type, fd);
        }
        wl_data_offer::Request::SetActions {
            dnd_actions,
            preferred_action,
        } => {
            let (WEnum::Value(wanted), WEnum::Value(best)) = (dnd_actions, preferred_action) else {
                return None;
            };
            let from = allowed(state, &source);
            let slot = if active {
                &mut state.drags.active
            } else {
                &mut state.drags.dropped
            };
            if let Some(d) = slot {
                d.agree(from, wanted, best);
            }
        }
        _ => {}
    }
    None
}

fn hand_over(source: &WlDataSource, mime: String, fd: OwnedFd) {
    source.send(mime, fd.as_fd());
}

/// An offer is gone: a drop its reader did not finish is over.
pub fn offer_gone(state: &mut State, offer: &ObjectId) {
    let of = |d: &mut Drag| {
        d.over
            .iter()
            .any(|(_, o)| o.as_ref().is_some_and(|o| &o.id() == offer))
    };
    if let Some(d) = state.drags.dropped.take_if(of) {
        // before version 3 there is no `finish`: the end of the offer is the end of the reading
        let old = d.source.as_ref().is_some_and(|s| s.version() < 3);
        d.end(!old);
    }
}

/// A source is gone: so is its drag.
pub fn source_gone(state: &mut State, source: &ObjectId) {
    state.drags.allowed.remove(source);
    let of = |d: &mut Drag| d.source.as_ref().is_some_and(|s| &s.id() == source);
    if let Some(mut d) = state.drags.active.take_if(of) {
        d.leave();
    }
    state.drags.dropped.take_if(of);
}
