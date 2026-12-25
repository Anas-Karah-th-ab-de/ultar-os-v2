//! Device test of the access point (OFFEN-PLAN 4.3f, 8.1): puts a network in the air for a while,
//! as root and past the network service, and says what the card makes of it.
//!
//! `zugangspunkt <card> <seconds> [name] [password]` (without them "Ultar-Probe" and a test password
//! that is printed: who joins reaches nothing, there is no address and no way out). While it runs
//! any other device that lists the Wi-Fi networks around shows it; one that joins is a guest here.
//!
//! Lines `ZUGANGSPUNKT: …`, the last one `ZUGANGSPUNKT: ALLES OK` or `ZUGANGSPUNKT: FEHLER …`.

use std::time::{Duration, Instant};
use ultar_bus::messages::auth::Secret;
use ultar_bus::messages::net::HotspotBand;
use ultar_hal_netlink::nl80211::{Bss, Nl80211, WifiEvent};
use ultar_hal_netlink::WLAN_TEXT;
use ultar_netd::wifi::host::{HostDriver, NoHost, Plan, Point};

fn say(what: &str) {
    println!("ZUGANGSPUNKT: {what}");
}

fn text(line: &str) -> Option<String> {
    let all = std::fs::read_to_string(WLAN_TEXT).ok()?;
    all.lines().find(|l| l.starts_with(line)).map(str::to_owned)
}

/// Channel and signal (dBm) of a network.
fn place(b: &Bss) -> (u8, i8) {
    let channel = match b.freq_mhz {
        2484 => 14,
        f @ 2412..=2472 => (f - 2407) / 5,
        f => f.saturating_sub(5000) / 5,
    };
    (
        u8::try_from(channel).unwrap_or(0),
        i8::try_from(b.signal_mbm / 100).unwrap_or(i8::MIN),
    )
}

/// Networks around, from a search of this card as a station.
fn search(card: &str) -> Result<Vec<(u8, i8)>, String> {
    let mut radio = Nl80211::open().map_err(|e| format!("nl80211: {e:?}"))?;
    let (wlan, _) = HostDriver::card(&mut radio, card).map_err(|e| format!("{card}: {e:?}"))?;
    let end = Instant::now() + Duration::from_secs(25);
    let mut asked = false;
    while Instant::now() < end {
        // (the network service may be looking just now: its answer is as good)
        asked |= !asked && radio.trigger_scan(wlan.index).is_ok();
        while let Ok(Some(e)) = radio.next_event(None) {
            if matches!(e, WifiEvent::ScanDone(i) if i == wlan.index) {
                let seen = radio
                    .scan_results(wlan.index)
                    .map_err(|e| format!("{e:?}"))?;
                return Ok(seen.iter().map(place).collect());
            }
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    Err("no search came to an end".into())
}

/// The network of `plan`, begun as soon as the card is free.
fn begin(plan: &Plan, near: &[(u8, i8)], now: &dyn Fn() -> u64) -> Result<Point, String> {
    for _ in 0..60 {
        let radio = Nl80211::open().map_err(|e| format!("nl80211: {e:?}"))?;
        match Point::begin(Box::new(radio), plan.clone(), near, now()) {
            Err(NoHost::Busy) => std::thread::sleep(Duration::from_millis(500)),
            made => return made.map_err(|e| format!("no network: {e:?}")),
        }
    }
    Err("the card is busy all the time".into())
}

fn run(card: &str, seconds: u64, plan: &Plan) -> Result<(), String> {
    let around = search(card)?;
    say(&format!("{} networks around", around.len()));
    let start = Instant::now();
    let now = move || start.elapsed().as_millis() as u64;
    let mut point = begin(plan, &around, &now)?;
    let name = &plan.ssid;
    say(&format!(
        "on: \"{name}\", channel {}, password {}",
        point.channel(),
        plan.password.expose()
    ));
    let mut guests = Vec::new();
    while now() < seconds * 1000 {
        point.tick(now());
        if point.over() {
            return Err(format!(
                "the network ended after {} s: {:?}",
                now() / 1000,
                text("state")
            ));
        }
        let open = point.open();
        if open != guests {
            say(&format!("guests {open:02x?}"));
            guests = open;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    // (on Linux there is no such file: tools/geraet-netz/zugangspunkt-hwsim.py)
    if std::path::Path::new(WLAN_TEXT).exists() {
        let state = text("state access point").ok_or("the driver knows of no access point")?;
        say(&state);
        text("guest data").iter().for_each(|l| say(l));
    }
    point.end();
    let after = search(card)?;
    say(&format!("a station again: {} networks around", after.len()));
    match after.is_empty() && !around.is_empty() {
        true => Err("the card hears nothing any more".into()),
        false => Ok(()),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some(card), Some(Ok(seconds))) = (args.first(), args.get(1).map(|s| s.parse())) else {
        eprintln!("usage: zugangspunkt <card> <seconds> [name] [password]");
        std::process::exit(2);
    };
    let or = |i: usize, other: &str| args.get(i).cloned().unwrap_or_else(|| other.to_owned());
    let plan = Plan {
        interface: card.clone(),
        ssid: or(2, "Ultar-Probe"),
        password: Secret::new(or(3, "probe-ohne-inhalt")),
        band: HotspotBand::Auto,
    };
    match run(card, seconds, &plan) {
        Ok(()) => say("ALLES OK"),
        Err(e) => {
            say(&format!("FEHLER {e}"));
            std::process::exit(1);
        }
    }
}
