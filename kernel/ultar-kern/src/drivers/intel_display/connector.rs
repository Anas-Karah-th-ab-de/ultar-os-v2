//! Connectors of the running device: hot-plug changes and probing (connection, DPCD, EDID over
//! AUX or GMBUS).

use super::device::{Device, Output};
use super::mmio::Mmio;
use alloc::vec::Vec;
use ultar_intel_display::dp::{aux, dpcd};
use ultar_intel_display::phy::tbt;
use ultar_intel_display::{edid, gmbus, hotplug, modeset, tc, Error};

/// What probing a connector found.
#[derive(Clone, Debug, Default)]
pub struct Probe {
    /// A sink is attached.
    pub connected: bool,
    /// Its EDID (base block + extensions), when it could be read.
    pub edid: Option<Vec<u8>>,
    /// DPCD capabilities (DP sinks).
    pub caps: Option<dpcd::Caps>,
}

impl Device {
    /// The ports a monitor can be plugged into (the built-in panel never comes or goes).
    pub(super) fn sockets(&self) -> Vec<u8> {
        self.outputs.iter().filter(|o| !o.panel).map(|o| o.port).collect()
    }

    /// The wired ports with their wiring.
    pub(super) fn tc_ports(&self) -> Vec<(u8, tc::Wiring)> {
        self.outputs.iter().map(|o| (o.port, o.wiring)).collect()
    }

    /// How the board wires `port` (unknown for a port without an output).
    pub fn wiring_of(&self, port: u8) -> tc::Wiring {
        self.outputs
            .iter()
            .find(|o| o.port == port)
            .map_or(tc::Wiring::Unknown, |o| o.wiring)
    }

    /// Ports whose connection changed since the last call (bit = port index).
    pub fn poll_hotplug(&mut self) -> u32 {
        if !self.plat.is_xelpdp() {
            return 0;
        }
        hotplug::ack(&mut self.mmio);
        let ports = self.sockets();
        let mask = hotplug::live_mask(&mut self.mmio, &ports);
        // a dock taking the place of a monitor on a socket (or the reverse) leaves the mask as
        // it is: the change of the port's mode to or from Thunderbolt is a change too
        let wired = self.tc_ports();
        let modes = tc::live_modes(&mut self.mmio, &wired);
        self.hotplug.update(mask, modes)
    }

    /// What the DisplayPort sink on `port` can do; the built-in panel may have link rates of its own.
    pub(super) fn caps_of(&mut self, port: u8) -> Option<dpcd::Caps> {
        let ver = self.plat.display_ver;
        if self.is_panel(port) {
            modeset::read_panel_caps(&mut self.mmio, port, ver).ok()
        } else {
            modeset::read_caps(&mut self.mmio, port, ver).ok()
        }
    }

    /// Reads connection, DPCD and EDID of output `o`.
    pub fn probe(&mut self, o: Output) -> Probe {
        let ver = self.plat.display_ver;
        if !self.plat.is_xelpdp() {
            return Probe::default();
        }
        let connected = o.panel || hotplug::connected(&mut self.mmio, o.port);
        if !connected {
            return Probe::default();
        }
        let mut pr = Probe {
            connected,
            ..Default::default()
        };
        if o.dp {
            // a Thunderbolt partner (dock) is reached through its tunnel; everything else
            // through the port's PHY, taken as before unless it is held already
            let Ok(route) = tc::connect_for_probe(&mut self.mmio, o.port, o.wiring) else {
                return pr;
            };
            aux::power_on(&mut self.mmio, o.port);
            self.panel_answers(o);
            pr.caps = self.caps_of(o.port);
            if pr.caps.is_some() {
                pr.edid = self.read_edid(|hw, seg, off, buf| {
                    aux::i2c_read(hw, o.port, ver, 0x50, seg, off, buf)
                });
            } else if route == tc::Route::Tunnel && !tbt::selected(&mut self.mmio, o.port) {
                // nothing answers behind the dock and nothing is lit there: the tunnel's AUX
                // side is given back
                tc::release_tunnel(&mut self.mmio, o.port);
            }
        }
        if pr.edid.is_none() && o.hdmi && o.ddc_pin != 0 {
            pr.edid =
                self.read_edid(|hw, _seg, off, buf| gmbus::read(hw, o.ddc_pin, 0x50, off, buf));
        }
        pr
    }

    /// Reads and checks an EDID (base block and the first extension block, if any).
    fn read_edid(
        &mut self,
        mut rd: impl FnMut(&mut Mmio, Option<u8>, u8, &mut [u8]) -> Result<(), Error>,
    ) -> Option<Vec<u8>> {
        let mut base = [0u8; 128];
        rd(&mut self.mmio, None, 0, &mut base).ok()?;
        let ext = edid::check_base(&base).ok()?.min(1);
        let mut all = base.to_vec();
        if ext == 1 {
            let mut e = [0u8; 128];
            rd(&mut self.mmio, None, 128, &mut e).ok()?;
            all.extend_from_slice(&e);
        }
        if base[126] > 1 {
            // only the first extension is read: the image says one extension
            edid::claim_extensions(&mut all[..128], 1);
        }
        edid::parse(&all).ok()?;
        Some(all)
    }
}
