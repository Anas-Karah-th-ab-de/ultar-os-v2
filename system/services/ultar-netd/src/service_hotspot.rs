//! The hotspot ([`crate::hotspot`]) in the service: its calls, and what it needs to know of the
//! network around the device.

use super::NetService;
use crate::calls::WifiSide;
use crate::hotspot::air::Radio;
use crate::hotspot::{share_of, Scene};
use crate::names::Upstream;
use crate::wifi::host::Plan;
use crate::wifi::Command;
use std::sync::Arc;
use std::time::Instant;
use ultar_bus::messages::net::{HotspotPassword, HotspotPasswordReply, NetOutcome, SetHotspot};
use ultar_bus::IncomingRequest;
use ultar_hal_linux::net::{Interface, Share};
use ultar_service::log::{Level, Record};
use ultar_svckit::Bus;

/// Whether the devices behind `i` are guests: their card is no network this device is in.
pub(super) fn guests(i: &Interface) -> bool {
    share_of(i) != Share::No
}

impl Radio for WifiSide {
    fn on(&self) -> bool {
        self.radio_on() != Some(false)
    }

    fn host(&self, number: u64, plan: Option<Plan>) {
        self.send(Command::Host(number, plan));
    }
}

impl NetService {
    /// Guests that come and go are said at once.
    pub(super) fn start_hotspot(&mut self, bus: &Bus<'_, Self>) {
        let poster = bus.poster();
        self.hotspot.tell(Arc::new(move || {
            let _ = poster.post(Box::new(|svc: &mut NetService, bus| svc.publish(bus)));
        }));
    }

    /// `net.set_hotspot`.
    pub(super) fn set_hotspot(&mut self, c: SetHotspot) -> NetOutcome {
        self.hotspot.set(c, &self.interfaces.list())
    }

    /// `net.hotspot_password`.
    pub(super) fn hotspot_password(&mut self, request: IncomingRequest) {
        let password = self.hotspot.password();
        let _ = request.respond::<HotspotPassword>(|_| Ok(HotspotPasswordReply { password }));
    }

    /// The hotspot goes on as the network around it is now.
    pub(super) fn follow_hotspot(
        &mut self,
        list: &[Interface],
        internet: Option<&str>,
        bus: &Bus<'_, Self>,
    ) {
        let names = Upstream {
            servers: self.sockets(&self.wifi.servers()),
            from: None,
        };
        let scene = Scene {
            kernel: &self.interfaces,
            radio: &self.wifi,
            list,
            internet,
            names,
            now: Instant::now(),
        };
        self.hotspot.step(&scene);
        if let Some(state) = self.hotspot.changed(&scene, internet.is_some()) {
            let word = match state.phase {
                ultar_bus::messages::net::HotspotPhase::Off => "off",
                ultar_bus::messages::net::HotspotPhase::Starting => "starting",
                ultar_bus::messages::net::HotspotPhase::On => "on",
                ultar_bus::messages::net::HotspotPhase::Waiting => "waiting",
            };
            bus.log(Record::new(Level::Info, "netd.hotspot").word("phase", word));
            bus.retain(&state);
        }
    }
}
