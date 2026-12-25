//! Hidden networks (probed for by name) and "connect automatically" per saved network,
//! against the access point of `core_fakes`.

use super::fakes::*;
use super::*;
use std::sync::mpsc::channel;
use ultar_hal_netlink::nl80211::WifiEvent;

/// The rig's air with a hidden WPA2 network "attic" next to the others.
fn with_attic(tag: &str) -> Rig {
    let r = Rig::new(tag);
    let mut a = ap(9, b"attic", -4500, Some("attic-password"), Some(rsn_psk()));
    a.hidden = true;
    r.air.lock().unwrap().aps.push(a);
    r
}

fn join_hidden(r: &mut Rig, ssid: &str, security: Security, pass: Option<&str>) -> JoinOutcome {
    let (tx, rx) = channel();
    r.core.command(
        Command::JoinHidden {
            ssid: ssid.as_bytes().to_vec(),
            security,
            secret: pass.map(|p| Zeroizing::new(p.to_owned())),
            remember: true,
            reply: Box::new(move |o| tx.send(o).unwrap()),
        },
        r.now,
    );
    r.wait(&rx)
}

fn choices(r: &mut Rig) -> Vec<(Vec<u8>, Choice)> {
    let (tx, rx) = channel();
    let reply = Box::new(move |l| tx.send(l).unwrap());
    r.core.command(Command::Saved(reply), r.now);
    rx.recv().unwrap()
}

fn set_auto(r: &mut Rig, ssid: &str, on: bool) -> NetOutcome {
    let (tx, rx) = channel();
    let reply = Box::new(move |o| tx.send(o).unwrap());
    r.core
        .command(Command::SetAuto(ssid.as_bytes().to_vec(), on, reply), r.now);
    rx.recv().unwrap()
}

#[test]
fn a_hidden_network_is_joined_by_name_and_probed_for_again() {
    let mut r = with_attic("hidden");
    // a broadcast scan does not see it
    let pass = Some("attic-password");
    assert_eq!(r.join("attic", pass, true), JoinOutcome::NotFound);
    assert!(r.air.lock().unwrap().scans.probed.is_empty());
    // by name: the scan probes for it, the handshake runs, it is saved as hidden
    let joined = join_hidden(&mut r, "attic", Security::Wpa2Personal, pass);
    assert_eq!(joined, JoinOutcome::Connected);
    assert_eq!(r.air.lock().unwrap().scans.probed, vec![b"attic".to_vec()]);
    let hidden = Choice {
        auto_connect: true,
        hidden: true,
    };
    assert_eq!(choices(&mut r), vec![(b"attic".to_vec(), hidden)]);
    // the link drops (the last scan is old by then): reconnecting probes for the name again
    r.run(11_000);
    r.air.lock().unwrap().scans.probed.clear();
    let gone = WifiEvent::Disconnected {
        ifindex: 3,
        reason: 4,
    };
    r.air.lock().unwrap().events.push_back(gone);
    r.run(3_000);
    assert_eq!(r.core.status().phase, WifiPhase::Connected);
    assert_eq!(r.air.lock().unwrap().scans.probed, vec![b"attic".to_vec()]);
}

#[test]
fn a_hidden_network_of_another_security_is_not_joined() {
    let mut r = with_attic("hidden-open");
    let open = join_hidden(&mut r, "attic", Security::Open, None);
    assert_eq!(open, JoinOutcome::PasswordNeeded, "secured, not open");
    assert_eq!(r.air.lock().unwrap().connects, 0);
    let wrong = join_hidden(&mut r, "nowhere", Security::Wpa2Personal, Some("12345678"));
    assert_eq!(wrong, JoinOutcome::NotFound);
}

#[test]
fn a_saved_network_without_automatic_connection_waits_to_be_asked() {
    let mut r = Rig::new("manual");
    let pass = Some("correct horse battery");
    assert_eq!(r.join("home", pass, true), JoinOutcome::Connected);
    assert_eq!(set_auto(&mut r, "home", false), NetOutcome::Done);
    assert_eq!(set_auto(&mut r, "unknown", false), NetOutcome::Failed);
    // after a restart it is not joined by itself
    let mut again = Rig::open(r.dir.clone(), r.air.clone());
    let c = again.air.lock().unwrap().connects;
    again.run(20_000);
    assert_eq!(again.air.lock().unwrap().connects, c, "not joined");
    assert_eq!(again.core.status().phase, WifiPhase::Disconnected);
    // asked by hand it still joins with the saved key
    assert_eq!(again.join("home", None, false), JoinOutcome::Connected);
    // switched on again: joined by itself after the next drop
    assert_eq!(set_auto(&mut again, "home", true), NetOutcome::Done);
    let gone = WifiEvent::Disconnected {
        ifindex: 3,
        reason: 4,
    };
    again.air.lock().unwrap().events.push_back(gone);
    again.run(3_000);
    assert_eq!(again.core.status().phase, WifiPhase::Connected);
    std::mem::forget(r);
}
