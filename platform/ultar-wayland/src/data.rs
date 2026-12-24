//! The clipboard between the app and the compositor: `wl_data_device_manager`,
//! `wl_data_source`, `wl_data_device`, `wl_data_offer`. Text, pictures, HTML, links and what
//! else an app offers (`types.rs`); the data itself flows in `transfers.rs`. The same objects
//! carry drag and drop (`drag.rs`).

use crate::limits::{MAX_INPUT_OBJECTS, MAX_MIME_LEN, MAX_SOURCE_MIMES};
use crate::seat::of_client;
use crate::state::State;
use crate::transfers::{self, Want};
use crate::types;
use std::collections::HashMap;
use std::os::fd::OwnedFd;
use ultar_surface::proto::Request;
use wayland_server::backend::{ClientId, ObjectId};
use wayland_server::protocol::{
    wl_data_device, wl_data_device::WlDataDevice, wl_data_device_manager,
    wl_data_device_manager::WlDataDeviceManager, wl_data_offer, wl_data_offer::WlDataOffer,
    wl_data_source, wl_data_source::WlDataSource, wl_surface::WlSurface,
};
use wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, WEnum,
};

/// Version of `wl_data_device_manager` offered.
pub const VERSION: u32 = 3;

/// Clipboard state.
#[derive(Default)]
pub struct Clipboard {
    /// Data devices of all connections.
    pub devices: Vec<WlDataDevice>,
    /// Types each data source offers.
    pub sources: HashMap<ObjectId, Vec<String>>,
    /// The app's current selection.
    pub selection: Option<WlDataSource>,
    /// Types the compositor's clipboard offers.
    pub native_mimes: Vec<String>,
}

impl GlobalDispatch<WlDataDeviceManager, ()> for State {
    fn bind(
        _: &mut State,
        _: &DisplayHandle,
        _: &Client,
        resource: New<WlDataDeviceManager>,
        _: &(),
        data_init: &mut DataInit<'_, State>,
    ) {
        data_init.init(resource, ());
    }
}

impl Dispatch<WlDataDeviceManager, ()> for State {
    fn request(
        state: &mut State,
        client: &Client,
        _: &WlDataDeviceManager,
        request: wl_data_device_manager::Request,
        _: &(),
        _: &DisplayHandle,
        data_init: &mut DataInit<'_, State>,
    ) {
        state.clipboard.devices.retain(Resource::is_alive);
        let full = state.clipboard.sources.len() >= MAX_INPUT_OBJECTS
            || state.clipboard.devices.len() >= MAX_INPUT_OBJECTS;
        match request {
            _ if full => crate::state::refuse(
                &state.dh,
                client,
                crate::state::NO_MEMORY,
                "too many data objects",
            ),
            wl_data_device_manager::Request::CreateDataSource { id } => {
                let s = data_init.init(id, ());
                state.clipboard.sources.insert(s.id(), Vec::new());
            }
            wl_data_device_manager::Request::GetDataDevice { id, .. } => {
                let d = data_init.init(id, ());
                state.clipboard.devices.push(d);
            }
            _ => {}
        }
    }
}

impl Dispatch<WlDataSource, ()> for State {
    fn request(
        state: &mut State,
        _: &Client,
        source: &WlDataSource,
        request: wl_data_source::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, State>,
    ) {
        match request {
            wl_data_source::Request::Offer { mime_type } => {
                let Some(list) = state.clipboard.sources.get_mut(&source.id()) else {
                    return;
                };
                if list.len() < MAX_SOURCE_MIMES && mime_type.len() <= MAX_MIME_LEN {
                    list.push(mime_type);
                }
            }
            wl_data_source::Request::SetActions {
                dnd_actions: WEnum::Value(actions),
            } => {
                state.drags.allowed.insert(source.id(), actions);
            }
            _ => {}
        }
    }

    fn destroyed(state: &mut State, _: ClientId, resource: &WlDataSource, _: &()) {
        state.clipboard.sources.remove(&resource.id());
        crate::drag::source_gone(state, &resource.id());
        if state.clipboard.selection.as_ref().map(Resource::id) == Some(resource.id()) {
            state.clipboard.selection = None;
        }
    }
}

impl Dispatch<WlDataDevice, ()> for State {
    fn request(
        state: &mut State,
        _: &Client,
        _: &WlDataDevice,
        request: wl_data_device::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, State>,
    ) {
        match request {
            wl_data_device::Request::SetSelection { source, .. } => set_selection(state, source),
            wl_data_device::Request::StartDrag {
                source,
                origin,
                icon,
                serial,
            } => crate::drag::start(state, source, &origin, icon, serial),
            _ => {}
        }
    }
}

fn set_selection(state: &mut State, source: Option<WlDataSource>) {
    let Some(source) = source else {
        return;
    };
    let offered = state.clipboard.sources.get(&source.id());
    let mimes = offered.map_or_else(Vec::new, |t| types::for_others(t));
    if mimes.is_empty() {
        source.cancelled();
        return;
    }
    // The compositor wants the focus and a fresh user action (else it would
    // end the connection): without them the copy is refused here. Apps
    // name the serial of any recent event, so the newest press is used.
    // Apps name the serial of any recent event (wl-copy: keyboard enter),
    // so the client's serial is not checked; the newest press is used.
    let (Some(native), true) = (
        state.serials.fresh_user(),
        state.seat.window_focus.is_some(),
    ) else {
        source.cancelled();
        return;
    };
    state.x11.copied = None;
    offer_to_others(state, Some(source), native, mimes);
}

/// The compositor's clipboard is the app's now; what the app copied before is no longer asked
/// for.
fn offer_to_others(
    state: &mut State,
    source: Option<WlDataSource>,
    serial: u32,
    mimes: Vec<String>,
) {
    if let Some(old) = std::mem::replace(&mut state.clipboard.selection, source) {
        if old.is_alive() {
            old.cancelled();
        }
    }
    let r = (state.native.client).send(&Request::SetSelection { serial, mimes });
    state.native_result(r);
}

/// An X11 program copied something of these `types` (its names): others are offered it, by the
/// same rule as for every copy.
pub fn x11_copied(state: &mut State, types: Vec<String>) {
    let mut mimes = types::for_others(&types);
    let press = state.serials.fresh_user();
    let (Some(serial), true, false) =
        (press, state.seat.window_focus.is_some(), mimes.is_empty())
    else {
        return;
    };
    mimes.truncate(ultar_surface::proto::MAX_MIMES - 1);
    mimes.push(crate::x11::OWN_COPY.to_owned());
    state.x11.copied = Some(types);
    offer_to_others(state, None, serial, mimes);
}

impl Dispatch<WlDataOffer, ()> for State {
    fn request(
        state: &mut State,
        _: &Client,
        offer: &WlDataOffer,
        request: wl_data_offer::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, State>,
    ) {
        let request = crate::drag::offer(state, offer, request);
        if let Some(wl_data_offer::Request::Receive { mime_type, fd }) = request {
            receive(state, &mime_type, fd);
        }
    }

    fn destroyed(state: &mut State, _: ClientId, offer: &WlDataOffer, _: &()) {
        crate::drag::offer_gone(state, &offer.id());
    }
}

/// The app reads `mime` of the compositor's clipboard into `fd`; not allowed, it reads nothing.
pub fn receive(state: &mut State, mime: &str, fd: OwnedFd) {
    let mime = types::native(mime);
    if !state.clipboard.native_mimes.iter().any(|m| m == mime) {
        return;
    }
    // Same rule as for copying: focus and a fresh press (Ctrl+V, a click).
    if let (Some(serial), true) = (
        state.serials.fresh_user(),
        state.seat.window_focus.is_some(),
    ) {
        transfers::read(state, Want::Selection(serial), mime, fd);
    }
}

/// The compositor's clipboard changed.
pub fn native_offer(state: &mut State, mut mimes: Vec<String>) {
    state.x11.offered(&mimes);
    mimes.retain(|m| m != crate::x11::OWN_COPY);
    state.clipboard.native_mimes = mimes;
    if let Some(focus) = state
        .seat
        .key_focus
        .clone()
        .and_then(|f| state.objects.surfaces.get(&f).map(|s| s.wl.clone()))
    {
        focus_changed(state, &focus);
    }
}

/// The keyboard went to `wl`: its connection learns the clipboard.
pub fn focus_changed(state: &mut State, wl: &WlSurface) {
    let offered = types::for_app(&state.clipboard.native_mimes);
    for device in of_client(&state.clipboard.devices, wl) {
        let Some(client) = device.client() else {
            continue;
        };
        if offered.is_empty() {
            device.selection(None);
            continue;
        }
        let Ok(offer) =
            client.create_resource::<WlDataOffer, (), State>(&state.dh, device.version(), ())
        else {
            continue;
        };
        device.data_offer(&offer);
        for m in &offered {
            offer.offer(m.clone());
        }
        device.selection(Some(&offer));
    }
}
