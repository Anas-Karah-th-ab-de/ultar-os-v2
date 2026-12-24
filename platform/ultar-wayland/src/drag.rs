//! Drag and drop: within the app's windows, and between them and the windows of other apps.
//!
//! The compositor says which window the pointer is over while something is dragged
//! (`ultar_surface::proto::drag`). What moves between windows of this app goes straight from
//! its source to its reader through a pipe: every type, nothing of it leaves the cell. With
//! another app only the types are known during the drag; the data goes through the compositor
//! after the person let go, to that one window.

use crate::input::{self, pos};
use crate::seat::of_client;
use crate::state::{Role, State};
use crate::transfers::{self, Want};
use crate::types;
use std::os::fd::{AsFd, OwnedFd};
use ultar_surface::proto::{DragEvent, Request, SurfaceId, TransferId};
use wayland_server::backend::ObjectId;
use wayland_server::protocol::{
    wl_data_device::WlDataDevice, wl_data_device_manager::DndAction, wl_data_offer,
    wl_data_offer::WlDataOffer, wl_data_source::WlDataSource, wl_surface::WlSurface,
};
use wayland_server::{Resource, WEnum};

/// The one type of a drag that is for the app's own windows only (it moves something of its own,
/// with data or without): no other app takes it.
const OWN_ONLY: &str = "application/x-ultar-within-app";
/// Reads the app may ask for before something is dropped.
const MAX_EARLY_READS: usize = 8;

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

/// Whose data is dragged.
enum From {
    /// This app's; `None`: it moves something of its own and needs no data.
    App(Option<WlDataSource>),
    /// Another app's.
    Other {
        /// The types it offers (the compositor's names).
        mimes: Vec<String>,
        /// What the app wants to read, once it is dropped here.
        reads: Vec<(String, OwnedFd)>,
    },
}

/// A drag: from its start until the reader is done with the drop.
struct Drag {
    from: From,
    /// The window of this app it is over.
    on: Option<SurfaceId>,
    /// The data devices of that window's connection with their offers.
    over: Vec<(WlDataDevice, Option<WlDataOffer>)>,
    /// The reader takes a type.
    accepted: bool,
    /// What both sides agreed on.
    action: DndAction,
    /// What the compositor heard last about the window it is over.
    told: Option<bool>,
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
    /// The transfer with which another app reads what was dropped on it.
    read_by: Option<TransferId>,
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
    let native = press.map_or(0, |p| state.serials.native(p.serial));
    if native == 0 || state.drags.active.is_some() {
        if let Some(s) = source {
            s.cancelled();
        }
        return;
    }
    // the compositor draws its own pointer: the picture is accepted and not shown
    if let Some(s) = icon.and_then(|i| state.objects.surfaces.get_mut(&i.id())) {
        if matches!(s.role, Role::None) {
            s.role = Role::Cursor;
        }
    }
    if let Some(old) = state.drags.dropped.take() {
        old.end(true);
    }
    let drag = Drag::new(From::App(source));
    let types = drag.source().filter(|_| {
        // another app gets a copy: what may only be moved stays with the app
        allowed(state, &drag).contains(DndAction::Copy)
    });
    let types = types.and_then(|s| state.clipboard.sources.get(&s.id()));
    let mut mimes = types.map_or_else(Vec::new, |t| types::for_others(t));
    if mimes.is_empty() {
        mimes.push(OWN_ONLY.to_owned());
    }
    input::pointer_leave_current(state);
    state.drags.active = Some(drag);
    let serial = native;
    let request = Request::StartDrag { serial, mimes };
    let r = state.native.client.send(&request);
    state.native_result(r);
}

impl Drag {
    fn new(from: From) -> Drag {
        Drag {
            from,
            on: None,
            over: Vec::new(),
            accepted: false,
            action: DndAction::empty(),
            told: None,
        }
    }

    /// The app's source, if the data is its own.
    fn source(&self) -> Option<&WlDataSource> {
        match &self.from {
            From::App(source) => source.as_ref().filter(|s| s.is_alive()),
            From::Other { .. } => None,
        }
    }

    fn has_offer(&self, offer: &ObjectId) -> bool {
        let same = |o: &Option<WlDataOffer>| o.as_ref().is_some_and(|o| &o.id() == offer);
        self.over.iter().any(|(_, o)| same(o))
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
        if let Some(s) = self.source().filter(|s| s.version() >= 3) {
            s.action(action);
        }
    }

    /// Whether a release here is a drop: the reader takes it, and (since version 3) both agreed
    /// on what happens. Without data the app itself decides.
    fn takes(&self) -> bool {
        let asks = match &self.from {
            From::App(None) => return true,
            From::App(Some(source)) => source.version() >= 3,
            From::Other { .. } => true,
        };
        let new = |o: &WlDataOffer| o.version() >= 3;
        let newer = self.over.iter().any(|(_, o)| o.as_ref().is_some_and(new));
        self.accepted && (!(asks && newer) || !self.action.is_empty())
    }

    /// The source learns that it is over.
    fn end(self, cancelled: bool) {
        let Some(source) = self.source() else {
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
        self.on = None;
        self.told = None;
        self.accepted = false;
        self.action = DndAction::empty();
    }

    /// The source learns what another app's window says: it takes a copy, or nothing.
    fn elsewhere(&mut self, taken: bool, first: Option<String>) {
        if !self.over.is_empty() {
            return;
        }
        let action = if taken {
            DndAction::Copy
        } else {
            DndAction::empty()
        };
        self.action = action;
        if let Some(s) = self.source() {
            s.target(first.filter(|_| taken));
            if s.version() >= 3 {
                s.action(action);
            }
        }
    }
}

/// What the compositor says about a drag.
pub fn heard(state: &mut State, event: DragEvent) {
    match event {
        DragEvent::Enter {
            surface,
            x,
            y,
            mimes,
            ..
        } => {
            leave(state);
            entered(state, surface, (x, y), mimes);
        }
        DragEvent::Motion { x, y, surface } => {
            let Some((_, _, (ox, oy))) = input::target(state, surface) else {
                return;
            };
            let time = state.now_ms();
            for (device, _) in state.drags.active.iter().flat_map(|d| &d.over) {
                device.motion(time, pos(x, ox), pos(y, oy));
            }
        }
        DragEvent::Leave { .. } => leave(state),
        DragEvent::Taken { taken } => {
            let source = state.drags.active.as_ref().and_then(|d| d.source());
            let types = source.and_then(|s| state.clipboard.sources.get(&s.id()));
            let first = types.and_then(|t| t.first().cloned());
            if let Some(d) = &mut state.drags.active {
                d.elsewhere(taken, first);
            }
        }
        DragEvent::Ended { dropped } => ended(state, dropped),
        DragEvent::Read { transfer } => state.drags.read_by = Some(transfer),
    }
}

/// The drag left the app's window; another app's is over for this one.
fn leave(state: &mut State) {
    if let Some(d) = &mut state.drags.active {
        d.leave();
    }
    let other = |d: &mut Drag| matches!(d.from, From::Other { .. });
    state.drags.active.take_if(other);
}

fn entered(state: &mut State, native: SurfaceId, (x, y): (i32, i32), mimes: Vec<String>) {
    let Some((_, wl, (ox, oy))) = input::target(state, native) else {
        return;
    };
    let mut drag = state.drags.active.take().unwrap_or_else(|| {
        let reads = Vec::new();
        Drag::new(From::Other { mimes, reads })
    });
    drag.on = Some(native);
    enter(state, &mut drag, &wl, (pos(x, ox), pos(y, oy)));
    state.drags.active = Some(drag);
    tell(state);
}

fn enter(state: &mut State, drag: &mut Drag, wl: &WlSurface, (x, y): (f64, f64)) {
    let serial = state.serials.next(0);
    let types = match &drag.from {
        From::App(None) => None,
        From::App(Some(source)) => state.clipboard.sources.get(&source.id()).cloned(),
        From::Other { mimes, .. } => Some(types::for_app(mimes)),
    };
    let allowed = allowed(state, drag);
    for device in of_client(&state.clipboard.devices, wl) {
        let mut offer = None;
        if let Some(types) = &types {
            let Some(client) = device.client() else {
                continue;
            };
            let version = device.version();
            let made = client.create_resource::<WlDataOffer, (), State>(&state.dh, version, ());
            let Ok(made) = made else {
                continue;
            };
            device.data_offer(&made);
            for t in types {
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

/// What the other side of a drag allows: a source of the app what it said (one from before
/// version 3 knows only copying), another app a copy.
fn allowed(state: &State, drag: &Drag) -> DndAction {
    match drag.source() {
        Some(source) if source.version() >= 3 => {
            let said = state.drags.allowed.get(&source.id());
            said.copied().unwrap_or(DndAction::empty())
        }
        _ => DndAction::Copy,
    }
}

/// Tells the compositor whether the app takes the drag where it is, when that changed.
fn tell(state: &mut State) {
    let Some(d) = &mut state.drags.active else {
        return;
    };
    let takes = d.takes();
    let Some(surface) = d.on.filter(|_| d.told != Some(takes)) else {
        return;
    };
    d.told = Some(takes);
    let accept = takes;
    let answer = Request::AcceptDrag { surface, accept };
    let r = state.native.client.send(&answer);
    state.native_result(r);
}

/// The app's own drag is over. Dropped on a window of this app it goes on with [`dropped`].
fn ended(state: &mut State, let_go: bool) {
    state.drags.press = None;
    let Some(mut drag) = state.drags.active.take() else {
        return;
    };
    if !let_go {
        drag.leave();
        drag.end(true);
    } else if drag.on.is_some() {
        state.drags.active = Some(drag);
    } else if let Some(s) = drag.source() {
        // another app has it: it reads now, or never
        if s.version() >= 3 {
            s.dnd_drop_performed();
        }
        state.drags.dropped = Some(drag);
    }
}

/// Something was let go over a window of the app.
pub fn dropped(state: &mut State) {
    let Some(mut drag) = state.drags.active.take() else {
        return;
    };
    if drag.over.is_empty() || !drag.takes() {
        drag.leave();
        drag.end(true);
        return;
    }
    for (device, _) in &drag.over {
        device.drop();
    }
    if let Some(s) = drag.source().filter(|s| s.version() >= 3) {
        s.dnd_drop_performed();
    }
    let reads = match &mut drag.from {
        From::App(None) => return,
        From::App(_) => Vec::new(),
        From::Other { reads, .. } => std::mem::take(reads),
    };
    // the data is read now, with the button up; `finish` or the end of the offer closes it
    state.drags.dropped = Some(drag);
    for (mime, fd) in reads {
        read_other(state, mime, fd);
    }
}

/// Reads what another app's drag dropped here. The compositor gives a drop once.
fn read_other(state: &mut State, mime: String, fd: OwnedFd) {
    let Some(Drag {
        from: From::Other { mimes, .. },
        ..
    }) = &mut state.drags.dropped
    else {
        return;
    };
    if mimes.contains(&mime) {
        mimes.clear();
        transfers::read(state, Want::Drop, &mime, fd);
    }
}

/// A button went up: no drag starts from its press any more.
pub fn released(state: &mut State, button: u16) {
    state.drags.press.take_if(|p| p.button == button);
}

/// A request on an offer of a drag; gives the request back when the offer is the clipboard's.
pub fn offer(
    state: &mut State,
    offer: &WlDataOffer,
    request: wl_data_offer::Request,
) -> Option<wl_data_offer::Request> {
    let id = offer.id();
    let mine = |d: &Option<Drag>| d.as_ref().is_some_and(|d| d.has_offer(&id));
    let (active, dropped) = (mine(&state.drags.active), mine(&state.drags.dropped));
    let slot = match (active, dropped) {
        (true, _) => &mut state.drags.active,
        (_, true) => &mut state.drags.dropped,
        _ => return Some(request),
    };
    match request {
        wl_data_offer::Request::Finish => {
            if let Some(d) = slot.take_if(|_| dropped && !active) {
                d.end(false);
            }
        }
        wl_data_offer::Request::Accept { mime_type, .. } => {
            if let Some(d) = slot {
                accept(d, mime_type, &state.clipboard);
            }
        }
        wl_data_offer::Request::Receive { mime_type, fd } => {
            receive(state, !active, mime_type, fd);
        }
        wl_data_offer::Request::SetActions {
            dnd_actions: WEnum::Value(wanted),
            preferred_action: WEnum::Value(best),
        } => {
            if let Some(mut d) = slot.take() {
                let from = allowed(state, &d);
                d.agree(from, wanted, best);
                if active {
                    state.drags.active = Some(d);
                } else {
                    state.drags.dropped = Some(d);
                }
            }
        }
        _ => {}
    }
    tell(state);
    None
}

/// The reader takes `mime`, or nothing.
fn accept(drag: &mut Drag, mime: Option<String>, clipboard: &crate::data::Clipboard) {
    if let From::Other { mimes, .. } = &drag.from {
        drag.accepted = mime.is_some_and(|m| mimes.iter().any(|o| o == types::native(&m)));
        return;
    }
    let Some(source) = drag.source() else {
        return;
    };
    let types = clipboard.sources.get(&source.id());
    let taken = mime.filter(|m| types.is_some_and(|t| t.contains(m)));
    source.target(taken.clone());
    drag.accepted = taken.is_some();
}

/// The reader wants the data: the app's own from its source at once, another app's once it is
/// dropped.
fn receive(state: &mut State, let_go: bool, mime: String, fd: OwnedFd) {
    let slot = if let_go {
        &mut state.drags.dropped
    } else {
        &mut state.drags.active
    };
    let Some(drag) = slot else {
        return;
    };
    if let Some(source) = drag.source() {
        let types = state.clipboard.sources.get(&source.id());
        if types.is_some_and(|t| t.contains(&mime)) {
            source.send(mime, fd.as_fd());
        }
        return;
    }
    let mime = types::native(&mime).to_owned();
    if let_go {
        read_other(state, mime, fd);
    } else if let From::Other { reads, .. } = &mut drag.from {
        if reads.len() < MAX_EARLY_READS {
            reads.push((mime, fd));
        }
    }
}

/// The source another app reads with `transfer` when it asks for what was dropped on it
/// (`Some(None)`: the source is gone); `None`: it asks for the clipboard.
pub fn read_by(state: &State, transfer: TransferId) -> Option<Option<WlDataSource>> {
    let dragged = state.drags.read_by == Some(transfer);
    let source = |d: &Drag| d.source().cloned();
    dragged.then(|| state.drags.dropped.as_ref().and_then(source))
}

/// A transfer to another app is over: with it the drop it read.
pub fn read_done(state: &mut State, transfer: TransferId, whole: bool) {
    if state.drags.read_by.take_if(|t| *t == transfer).is_none() {
        return;
    }
    if let Some(d) = state.drags.dropped.take() {
        d.end(!whole);
    }
}

/// An offer is gone: a drop its reader did not finish is over.
pub fn offer_gone(state: &mut State, offer: &ObjectId) {
    if let Some(d) = state.drags.dropped.take_if(|d| d.has_offer(offer)) {
        // before version 3 there is no `finish`: the end of the offer is the end of the reading
        let old = d.source().is_some_and(|s| s.version() < 3);
        d.end(!old);
    }
}

/// A source is gone: so is its drag. The compositor's goes on until the button is up; whoever it
/// is dropped on then reads nothing.
pub fn source_gone(state: &mut State, source: &ObjectId) {
    state.drags.allowed.remove(source);
    let of = |d: &mut Drag| matches!(&d.from, From::App(Some(s)) if &s.id() == source);
    if let Some(mut d) = state.drags.active.take_if(of) {
        d.leave();
    }
    state.drags.dropped.take_if(of);
}
