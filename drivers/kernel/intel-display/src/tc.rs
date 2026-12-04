//! The mode of a Type-C port on display 14 and what follows from it. A Type-C port is, at any
//! moment, in one of these:
//!
//! * **legacy** – its PHY is wired to a fixed DP/HDMI socket; the PCH hot-plug pin sees the sink;
//! * **DP-alt** – a USB-C partner in DisplayPort alternate mode; the display engine takes the PHY;
//! * **Thunderbolt** – a DisplayPort tunnel through a USB4/Thunderbolt dock: the PHY stays with
//!   the Thunderbolt controller, the display engine sends its stream and its AUX messages to that
//!   controller and takes its link clock from the Thunderbolt PLL;
//! * disconnected.
//!
//! This module chooses the mode from the live status, connects a port for AUX and a mode set on
//! the matching route, follows mode changes for the hot-plug path and says what becomes of a lit
//! port. The Thunderbolt route is a branch of its own: with no Thunderbolt partner every function
//! here ends in the PHY path that existed before (`modeset::tc_connect`).
//!
//! Sources: the choice of the mode (highest of legacy > DP-alt > Thunderbolt in the live status,
//! the PCH pin only on a legacy-wired port) is Linux' `intel_tc.c` (MIT; the 5.10 copy on the
//! build server was read: `tc_port_live_status_mask`, `intel_tc_port_get_target_mode`). The
//! display-14 connect flow (`xelpdp_tc_phy_connect`: in Thunderbolt mode no TCSS power request and
//! no PHY ownership) was written from memory of newer Linux, see the ASSUMPTION notes below.

use crate::dp::aux;
use crate::error::Result;
use crate::hotplug::{self, TcLive};
use crate::hw::Hw;
use crate::modeset;
use crate::phy::cx0::BOTH_LANES;
use crate::phy::tbt;
use crate::regs::port;

/// Number of Type-C ports of display 14.
pub const TC_PORTS: usize = 4;

/// How the board wires a Type-C port (from the VBT).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Wiring {
    /// Not known (no VBT, or one too old to say): the PCH pin counts, as it always did.
    #[default]
    Unknown,
    /// A fixed DP/HDMI socket.
    Legacy,
    /// A USB-C socket (DP-alt and, with a Thunderbolt controller, tunnels).
    TypeC,
}

/// The mode of a Type-C port.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TcMode {
    /// Nothing attached.
    #[default]
    Disconnected,
    /// A DisplayPort tunnel of the Thunderbolt controller.
    Tbt,
    /// DisplayPort alternate mode.
    DpAlt,
    /// A sink on a fixed socket.
    Legacy,
}

impl TcMode {
    /// Short name for reports.
    pub const fn name(self) -> &'static str {
        match self {
            TcMode::Disconnected => "none",
            TcMode::Tbt => "tbt",
            TcMode::DpAlt => "dp-alt",
            TcMode::Legacy => "legacy",
        }
    }
}

/// The mode a live status means: legacy before DP-alt before Thunderbolt (Linux takes the highest
/// bit of its live mask in that order). On a port the board wires as USB-C the PCH pin is not
/// looked at (it is not connected to anything there).
pub const fn mode_of(live: TcLive, wiring: Wiring) -> TcMode {
    if live.legacy && !matches!(wiring, Wiring::TypeC) {
        TcMode::Legacy
    } else if live.dp_alt {
        TcMode::DpAlt
    } else if live.tbt {
        TcMode::Tbt
    } else {
        TcMode::Disconnected
    }
}

/// The mode of port `p` now. Ports A/B have one mode only: a sink on their socket or none.
pub fn live_mode<H: Hw>(hw: &mut H, p: u8, wiring: Wiring) -> TcMode {
    if port::is_tc(p) {
        mode_of(hotplug::tc_live(hw, p), wiring)
    } else if hotplug::connected(hw, p) {
        TcMode::Legacy
    } else {
        TcMode::Disconnected
    }
}

/// The modes of the Type-C ports among `ports` (index = Type-C index; others stay disconnected).
pub fn live_modes<H: Hw>(hw: &mut H, ports: &[(u8, Wiring)]) -> [TcMode; TC_PORTS] {
    let mut modes = [TcMode::Disconnected; TC_PORTS];
    for &(p, wiring) in ports.iter().filter(|(p, _)| port::is_tc(*p)) {
        modes[port::tc_index(p) as usize] = live_mode(hw, p, wiring);
    }
    modes
}

/// The way from the display engine to the sink of a connected port.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    /// Through the port's own PHY, whose lanes `owned` (mask) the display engine holds.
    Phy {
        /// PHY lanes held.
        owned: u8,
    },
    /// Through the Thunderbolt controller (no PHY lane is held or programmed).
    Tunnel,
}

impl Route {
    /// PHY lanes the display engine holds on this route.
    pub const fn owned(self) -> u8 {
        match self {
            Route::Phy { owned } => owned,
            Route::Tunnel => 0,
        }
    }
}

/// Thunderbolt mode: the PHY is left to the Thunderbolt controller, the AUX channel is routed to
/// it and powered. Nothing waits here; a tunnel that does not answer shows as an AUX time-out.
///
/// ASSUMPTION (from memory of Linux' `intel_tc.c`/`intel_display_power_well.c` for display 14, not
/// checked against a source or hardware): there is no separate "TC cold" power well on Meteor
/// Lake / Arrow Lake – the port is held out of the TC-cold state by the AUX power request, which
/// stays up from here until [`release_tunnel`].
fn connect_tunnel<H: Hw>(hw: &mut H, p: u8) -> Route {
    let phy_bits = port::BUF1_TC_PHY_OWNERSHIP | port::BUF1_TCSS_POWER_REQUEST;
    if hw.read(port::buf_ctl1(p)) & phy_bits != 0 {
        // left from a DP-alt session on this port
        hw.rmw(port::buf_ctl1(p), phy_bits, 0);
    }
    aux::set_tunnel(hw, p, true);
    aux::power_on(hw, p);
    Route::Tunnel
}

/// Connects port `p` for a mode set: in Thunderbolt mode through the tunnel, in every other case
/// exactly as before (TCSS power, PHY ready, ownership – with their time limits).
pub fn connect<H: Hw>(hw: &mut H, p: u8, wiring: Wiring) -> Result<Route> {
    if !port::is_tc(p) {
        return Ok(Route::Phy { owned: BOTH_LANES });
    }
    if live_mode(hw, p, wiring) == TcMode::Tbt {
        return Ok(connect_tunnel(hw, p));
    }
    aux::set_tunnel(hw, p, false);
    modeset::tc_connect(hw, p).map(|owned| Route::Phy { owned })
}

/// Connects port `p` for AUX only (probing a connector): as [`connect`], but a PHY the display
/// engine holds already is left as it is.
pub fn connect_for_probe<H: Hw>(hw: &mut H, p: u8, wiring: Wiring) -> Result<Route> {
    if !port::is_tc(p) {
        return Ok(Route::Phy { owned: BOTH_LANES });
    }
    if live_mode(hw, p, wiring) == TcMode::Tbt {
        return Ok(connect_tunnel(hw, p));
    }
    aux::set_tunnel(hw, p, false);
    if hw.read(port::buf_ctl1(p)) & port::BUF1_TC_PHY_OWNERSHIP != 0 {
        return Ok(Route::Phy { owned: BOTH_LANES });
    }
    modeset::tc_connect(hw, p).map(|owned| Route::Phy { owned })
}

/// Gives the tunnel side of port `p` back: AUX routing to the PHY again and the AUX power request
/// (which held the port out of TC-cold) dropped. Does nothing on a port that is not routed to the
/// Thunderbolt controller.
pub fn release_tunnel<H: Hw>(hw: &mut H, p: u8) {
    if port::is_tc(p) && aux::is_tunnel(hw, p) {
        aux::set_tunnel(hw, p, false);
        aux::power_off(hw, p);
    }
}

/// Follows the modes of the Type-C ports between two looks of the hot-plug path.
#[derive(Clone, Copy, Debug, Default)]
pub struct ModeTracker {
    last: Option<[TcMode; TC_PORTS]>,
}

impl ModeTracker {
    /// Feeds the modes of now; returns the ports (bit = port index) that went into or out of
    /// Thunderbolt mode since the last call (0 on the first). Other changes show in the
    /// connection mask (`hotplug::Tracker`), as before.
    pub fn update(&mut self, now: [TcMode; TC_PORTS]) -> u32 {
        let changed = self.last.map_or(0, |last| {
            (0..TC_PORTS)
                .filter(|&i| last[i] != now[i] && (last[i] == TcMode::Tbt || now[i] == TcMode::Tbt))
                .fold(0, |m, i| m | 1 << (port::PORT_TC1 as usize + i))
        });
        self.last = Some(now);
        changed
    }
}

/// What the hot-plug path remembers between two looks at the ports: who was connected and the
/// modes of the Type-C ports.
#[derive(Clone, Copy, Debug, Default)]
pub struct PortWatch {
    connection: hotplug::Tracker,
    modes: ModeTracker,
}

impl PortWatch {
    /// Feeds the live connection mask and the Type-C modes; returns the ports (bit = port index)
    /// whose connection changed or that went into or out of Thunderbolt mode (0 on the first
    /// call).
    pub fn update(&mut self, mask: u32, modes: [TcMode; TC_PORTS]) -> u32 {
        self.connection.update(mask) | self.modes.update(modes)
    }
}

/// What becomes of a lit port after a hot-plug change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fate {
    /// The sink is still there on the same route.
    Keep,
    /// The sink is gone.
    Gone,
    /// A sink answers on the other route (dock instead of monitor or the reverse): the link has
    /// to be taken down and built again.
    Rerouted,
}

/// The fate of a port lit through the tunnel (`lit_tunnel`) or its PHY, from whether the old
/// criterion sees a sink (`connected`, any live bit) and the mode now. A port lit through its PHY
/// is judged as before and only a Thunderbolt partner makes a difference.
pub const fn fate(lit_tunnel: bool, connected: bool, mode: TcMode) -> Fate {
    match (lit_tunnel, mode) {
        (true, TcMode::Tbt) => Fate::Keep,
        (true, TcMode::Disconnected) => Fate::Gone,
        (true, _) => Fate::Rerouted,
        (false, TcMode::Tbt) => Fate::Rerouted,
        (false, _) if connected => Fate::Keep,
        (false, _) => Fate::Gone,
    }
}

/// [`fate`] of lit port `p` from the registers.
pub fn lit_fate<H: Hw>(hw: &mut H, p: u8, wiring: Wiring) -> Fate {
    let lit_tunnel = tbt::selected(hw, p);
    let connected = hotplug::connected(hw, p);
    fate(lit_tunnel, connected, live_mode(hw, p, wiring))
}

#[cfg(test)]
#[path = "tc_tests.rs"]
mod tests;
