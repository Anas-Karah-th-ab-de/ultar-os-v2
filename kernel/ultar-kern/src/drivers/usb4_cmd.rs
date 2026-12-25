//! Console command `usb4`, `/proc/ultar/usb4` and the self test USB4TEST.

use super::usb4::{start, stop, with_domains};
use crate::kprintln;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use ultar_usb4::chan::Cfg;
use ultar_usb4::ctl::Space;
use ultar_usb4::regs::kind;
use ultar_usb4::report;
use ultar_usb4::router::Router;
use ultar_usb4::Route;

/// `/proc/ultar/usb4`.
pub fn text() -> String {
    let mut s = String::new();
    with_domains(|doms| {
        for d in doms.iter_mut() {
            s += &format!("domain {} {} rings={} ", d.pci.id(), d.model, d.rings);
            match (&mut d.run, &d.error) {
                (Some((chan, cm)), _) => {
                    s += "state=running\n";
                    s += &cm.report(chan);
                }
                (None, Some(e)) => s += &format!("state=failed ({e})\n"),
                (None, None) => s += "state=stopped (usb4 start)\n",
            }
        }
    });
    if s.is_empty() {
        s += "no USB4 host interface\n";
    }
    s + &super::usb4_consent::text()
}

fn parse(s: &str) -> Option<u64> {
    let s = s.trim_start_matches("0x");
    u64::from_str_radix(s, 16).ok()
}

/// `usb4 lesen <domain> <route> <r|a|p> <adapter> <offset> [n]` (numbers hex).
fn lesen(args: &[&str]) {
    let (Some(dn), Some(route), Some(sp), Some(port), Some(off)) = (
        args.first().and_then(|a| parse(a)),
        args.get(1).and_then(|a| parse(a)),
        args.get(2),
        args.get(3).and_then(|a| parse(a)),
        args.get(4).and_then(|a| parse(a)),
    ) else {
        kprintln!("usb4 lesen <domain> <route> <r|a|p> <adapter> <offset> [n]");
        return;
    };
    let n = args.get(5).and_then(|a| parse(a)).unwrap_or(1).min(60) as usize;
    let space = match *sp {
        "r" => Space::Router,
        "p" => Space::Path,
        _ => Space::Adapter,
    };
    with_domains(|doms| {
        let Some((chan, _)) = doms.get_mut(dn as usize).and_then(|d| d.run.as_mut()) else {
            kprintln!("usb4: domain {dn} not running");
            return;
        };
        match chan.read(Route(route), space, port as u8, off as u16, n) {
            Ok(v) => {
                for (i, w) in v.iter().enumerate() {
                    kprintln!("{:#06x}: {w:#010x}", off as usize + i);
                }
            }
            Err(e) => kprintln!("usb4: {e}"),
        }
    });
}

/// `usb4 pcie an|fragen|aus`, `usb4 ja|nein <id>` (ids as `usb4` shows them).
fn consent(what: &str, arg: Option<&str>) {
    let line = match (what, arg) {
        ("pcie", Some("an")) => String::from("pcie all"),
        ("pcie", Some("aus")) => String::from("pcie off"),
        ("pcie", _) => String::from("pcie ask"),
        (yes, id) => format!("{} {}", if yes == "ja" { "allow" } else { "forbid" }, id.unwrap_or("-")),
    };
    match super::usb4_consent::control(&line, true) {
        Ok(()) => kprintln!("usb4: {line}"),
        Err(-16) => kprintln!("usb4: in use, nothing changed"),
        Err(e) => kprintln!("usb4: {line}: {e}"),
    }
}

/// Console command.
pub fn befehl(args: &[&str]) {
    match args.first().copied() {
        None | Some("status") => crate::kprint!("{}", text()),
        Some("start") => start().iter().for_each(|l| kprintln!("usb4: {l}")),
        Some("stop") => {
            stop();
            kprintln!("usb4: stopped");
        }
        Some(what @ ("pcie" | "ja" | "nein")) => consent(what, args.get(1).copied()),
        Some("lesen") => lesen(&args[1..]),
        Some(_) => kprintln!("usb4 [status|start|stop|pcie an|fragen|aus|ja <id>|nein <id>|lesen ...]"),
    }
}

/// Failed checks, collected.
struct Report {
    fails: Vec<String>,
}

impl Report {
    fn check(&mut self, ok: bool, what: &str, detail: &str) {
        kprintln!(
            "USB4TEST: {} {what}{}{detail}",
            if ok { "ok  " } else { "FAIL" },
            if detail.is_empty() { "" } else { ": " }
        );
        if !ok {
            self.fails.push(String::from(what));
        }
    }
}

fn check_host(r: &mut Report, chan: &mut impl Cfg, pci_device: u16) {
    let host = match Router::read(chan, Route::HOST) {
        Ok(h) => h,
        Err(e) => return r.check(false, "host router answers over ring 0", &format!("{e}")),
    };
    r.check(
        true,
        "host router answers over ring 0",
        &format!("{:04x}:{:04x}", host.vendor, host.device),
    );
    r.check(
        host.vendor == 0x8087 && host.device == pci_device,
        "router id matches the host interface",
        "",
    );
    let up = host.adapter(host.upstream).map(|a| a.kind);
    r.check(
        up == Some(kind::NHI),
        "upstream adapter is the host interface",
        &format!("adapter {}", host.upstream),
    );
    let ports: Vec<u8> = host.downstream_ports().map(|a| a.num).collect();
    r.check(!ports.is_empty(), "USB4 ports found", &format!("{ports:?}"));
    for p in ports {
        match host.lane_state(chan, p) {
            Ok(s) => kprintln!("USB4TEST: note: port {p} lane {s:?}"),
            Err(e) => r.check(false, "lane state readable", &format!("port {p}: {e}")),
        }
    }
    if matches!(pci_device, 0x7ec2 | 0x7ec3) {
        // the layout read under Ubuntu on the Beelink (docs/archiv/integration/usb4.md, section 1)
        let want = "1:lane,2:lane,3:lane,4:lane,5:dp-in,6:dp-in,7:nhi,8:pcie-down,9:pcie-down,12:usb3-down,13:usb3-down";
        let have: Vec<String> = host
            .adapters
            .iter()
            .map(|a| format!("{}:{}", a.num, report::kind_name(a.kind)))
            .collect();
        let have = have.join(",");
        r.check(
            have == want,
            "adapter layout of the Beelink host router",
            &have,
        );
    }
    let count = |k| host.of_kind(k).count();
    kprintln!(
        "USB4TEST: note: dp-in {} pcie-down {} usb3-down {}",
        count(kind::DP_IN),
        count(kind::PCIE_DOWN),
        count(kind::USB3_DOWN)
    );
}

/// USB4TEST - starts every domain and checks the host router over the driver's own rings. Ends
/// with `USB4TEST: ALLES OK` or `USB4TEST: FEHLER (<list>)`.
pub fn selftest() {
    let mut r = Report { fails: Vec::new() };
    let lines = start();
    if lines.is_empty() {
        kprintln!("USB4TEST: no USB4 host interface");
        return;
    }
    for l in &lines {
        kprintln!("USB4TEST: note: {l}");
    }
    with_domains(|doms| {
        for d in doms.iter_mut() {
            let id = d.pci.device;
            match d.run.as_mut() {
                Some((chan, _)) => check_host(&mut r, chan, id),
                None => r.check(false, "domain running", d.error.as_deref().unwrap_or("")),
            }
        }
    });
    if r.fails.is_empty() {
        kprintln!("USB4TEST: ALLES OK");
    } else {
        kprintln!("USB4TEST: FEHLER ({})", r.fails.join("; "));
    }
}
