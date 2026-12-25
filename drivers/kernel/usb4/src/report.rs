//! A readable state of one domain (for `/proc/ultar/usb4` and the console).

use crate::chan::Cfg;
use crate::cm::Cm;
use crate::regs::{kind, lane};
use alloc::format;
use alloc::string::String;
use core::fmt::Write;

/// Name of an adapter type.
pub fn kind_name(k: u32) -> &'static str {
    match k {
        kind::LANE => "lane",
        kind::NHI => "nhi",
        kind::DP_IN => "dp-in",
        kind::DP_OUT => "dp-out",
        kind::PCIE_DOWN => "pcie-down",
        kind::PCIE_UP => "pcie-up",
        kind::USB3_DOWN => "usb3-down",
        kind::USB3_UP => "usb3-up",
        _ => "other",
    }
}

fn state_name(s: lane::State) -> &'static str {
    match s {
        lane::State::Disabled => "disabled",
        lane::State::Training => "training",
        lane::State::Up => "up",
        lane::State::LowPower => "low-power",
        lane::State::Unplugged => "unplugged",
        lane::State::Other(_) => "other",
    }
}

impl Cm {
    /// Routers with their USB4 ports (live lane states), tunnels, then the recent log.
    pub fn report(&self, c: &mut impl Cfg) -> String {
        let mut s = String::new();
        for r in self.routers.values() {
            let _ = writeln!(
                s,
                "router {} {:04x}:{:04x} usb4={}.{} upstream={} id={:016x} adapters={}",
                r.route,
                r.vendor,
                r.device,
                r.usb4v >> 4,
                r.usb4v & 0xf,
                r.upstream,
                r.uid,
                r.adapters
                    .iter()
                    .map(|a| format!("{}:{}", a.num, kind_name(a.kind)))
                    .collect::<alloc::vec::Vec<_>>()
                    .join(",")
            );
            for p in r.downstream_ports() {
                let st = r.lane_state(c, p.num).map_or("?", state_name);
                let _ = writeln!(s, "  port {} lane={st}", p.num);
            }
        }
        for t in &self.tunnels {
            let on = if t.active { "on" } else { "off" };
            let _ = writeln!(
                s,
                "tunnel {} {}:{} -> {}:{} {on}",
                t.kind.name(),
                t.src.0,
                t.src.1,
                t.dst.0,
                t.dst.1
            );
        }
        for w in self.waiting() {
            let _ = writeln!(
                s,
                "pcie-waits {} {:016x} {:04x}:{:04x} {}",
                w.route, w.uid, w.vendor, w.device, w.name
            );
        }
        for l in &self.log {
            let _ = writeln!(s, "log {l}");
        }
        s
    }
}
