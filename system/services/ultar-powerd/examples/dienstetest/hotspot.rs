//! `--hotspot`: sharing the internet (OFFEN-PLAN 8.1) through the network service on the Ultar
//! kernel. Three cables are played outside (`tools/kern-test/hotspot-e2e.py --dienst`): `eth0` has
//! the internet, `eth1` guests, `eth2` a router of its own. This side sets it on the bus and says
//! where it stands (`HOTSPOT: …`); the script plays the guests and says on the console when to go
//! on.

use crate::setup::Run;
use crate::wait;
use std::time::Duration;
use ultar_bus::messages::net::{
    Hotspot, HotspotPassword, HotspotPhase, HotspotProblem, HotspotSettings, LinkState, NetOutcome,
    NetState, SetHotspot, SetIpv4,
};
use ultar_bus::{Client, Topic};

const CALL: Duration = Duration::from_secs(30);

/// What a topic says last, once it is `ok`.
fn latest<T: Topic>(client: &Client, what: &str, ok: impl Fn(&T) -> bool) -> Result<T, String> {
    let sub = client
        .subscribe::<T>()
        .map_err(|e| format!("{what}: {e}"))?;
    wait(what, || {
        let mut last = None;
        while let Ok(Some(v)) = sub.try_recv() {
            last = Some(v);
        }
        last.filter(|v| ok(v))
    })
}

fn set(settings: &Client, on: bool, card: &str, lan: bool) -> Result<(), String> {
    let set = SetHotspot {
        on,
        settings: Some(HotspotSettings {
            interface: Some(card.into()),
            lan,
            ..HotspotSettings::default()
        }),
        password: None,
    };
    let reply = settings.call(&set, CALL).map_err(|e| e.to_string())?;
    let done = reply.outcome == NetOutcome::Done;
    done.then_some(())
        .ok_or(format!("{set:?}: {:?}", reply.outcome))
}

/// The script has looked: the next line of the console.
fn go_on() -> Result<(), String> {
    let mut line = String::new();
    std::io::stdin()
        .read_line(&mut line)
        .map_err(|e| e.to_string())?;
    (line.trim() == "weiter")
        .then_some(())
        .ok_or(format!("console: {line:?}"))
}

fn is(phase: HotspotPhase) -> impl Fn(&Hotspot) -> bool {
    move |h| h.phase == phase
}

/// The checks.
pub fn check(run: &Run) -> Result<(), String> {
    let settings = run.client("app.settings")?;
    latest::<NetState>(&settings, "two cables with an address", |s| {
        let up = |l: &&ultar_bus::messages::net::NetLink| l.state == LinkState::Connected;
        s.ethernet.iter().filter(up).count() == 2
    })?;
    // a cable with a router of its own: this device is no second one there
    set(&settings, true, "eth2", false)?;
    let now = latest(&settings, "the router at eth2", is(HotspotPhase::Waiting))?;
    if now.problem != Some(HotspotProblem::OtherRouter) {
        return Err(format!("a cable with a router: {now:?}"));
    }
    println!("HOTSPOT: fremd");
    go_on()?;
    set(&settings, true, "eth1", false)?;
    let now = latest(&settings, "the hotspot is on", is(HotspotPhase::On))?;
    let (card, address) = (
        now.interface.unwrap_or_default(),
        now.address.unwrap_or_default(),
    );
    println!("HOTSPOT: an {card} {address}");
    let now = latest::<Hotspot>(&settings, "two guests", |h| h.guests.len() == 2)?;
    let names = now
        .guests
        .iter()
        .map(|g| g.name.clone().unwrap_or_default());
    println!("HOTSPOT: gaeste {}", names.collect::<Vec<_>>().join(","));
    // its address is the one the guests know: nobody gives it another meanwhile
    let other = SetIpv4 {
        interface: "eth1".into(),
        config: ultar_bus::messages::net::Ipv4Config::Dhcp,
    };
    let reply = settings.call(&other, CALL).map_err(|e| e.to_string())?;
    if reply.outcome != NetOutcome::Failed {
        return Err(format!(
            "another address for the guests' card: {:?}",
            reply.outcome
        ));
    }
    go_on()?;
    set(&settings, true, "eth1", true)?;
    // (the answer says that it is kept, the topic that the kernel has it)
    latest::<Hotspot>(&settings, "the home as well", |h| h.settings.lan)?;
    println!("HOTSPOT: lan");
    go_on()?;
    set(&settings, false, "eth1", true)?;
    latest(&settings, "the hotspot is off", is(HotspotPhase::Off))?;
    println!("HOTSPOT: aus");
    go_on()?;
    let made = settings
        .call(&HotspotPassword {}, CALL)
        .map_err(|e| e.to_string())?;
    let length = made.password.map_or(0, |p| p.len());
    (length >= 8)
        .then_some(())
        .ok_or(format!("a password of {length}"))
}
