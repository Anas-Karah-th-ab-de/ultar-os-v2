//! A network with two access points in the air of `core_fakes`: the first gets weak.

use crate::wifi::core::fakes::{ap, rsn_psk, Rig};
use crate::wifi::core::Command;
use ultar_bus::messages::net::{JoinOutcome, WifiPhase};

const PASS: &str = "correct horse battery";

/// Connected to `home` through access point 1, which is heard with `dbm` from now on; access point
/// 9 carries the same name.
fn walk(tag: &str, dbm: i8, other_mbm: i32) -> Rig {
    let mut r = Rig::new(tag);
    r.core.command(Command::Roaming(true), r.now);
    assert_eq!(r.join("home", Some(PASS), true), JoinOutcome::Connected);
    r.run(2_000);
    assert_eq!(at(&r), Some(1));
    let mut a = r.air.lock().unwrap();
    a.dbm = Some(dbm);
    a.aps[0].bss.signal_mbm = i32::from(dbm) * 100;
    a.aps
        .push(ap(9, b"home", other_mbm, Some(PASS), Some(rsn_psk())));
    drop(a);
    r
}

/// The access point of the connection.
fn at(r: &Rig) -> Option<u8> {
    r.core.air().map(|a| a.bssid[5])
}

fn scans(r: &Rig) -> usize {
    r.air.lock().unwrap().scans.count
}

#[test]
fn a_weak_connection_moves_to_the_better_access_point_and_keeps_its_address() {
    let mut r = walk("roam", -78, -5500);
    let address = r.core.status().address;
    assert!(address.is_some());
    let taken = r.net.lock().unwrap().taken;
    r.run(8_000);
    assert_eq!(
        (at(&r), r.core.status().phase),
        (Some(9), WifiPhase::Connected)
    );
    assert_eq!(r.core.status().address, address);
    assert_eq!(
        r.net.lock().unwrap().taken,
        taken,
        "the address was never gone"
    );
    // the new one is good: nobody looks around any more
    r.air.lock().unwrap().dbm = Some(-55);
    r.run(40_000);
    let looked = scans(&r);
    r.run(600_000);
    assert_eq!((scans(&r), at(&r)), (looked, Some(9)));
}

#[test]
fn without_the_setting_or_the_need_it_stays_and_looks_around_seldom() {
    let mut r = walk("roam-off", -78, -5500);
    r.core.command(Command::Roaming(false), r.now);
    let looked = scans(&r);
    r.run(120_000);
    assert_eq!((at(&r), scans(&r)), (Some(1), looked));
    // strong enough
    let mut r = walk("roam-strong", -60, -4000);
    let looked = scans(&r);
    r.run(120_000);
    assert_eq!((at(&r), scans(&r)), (Some(1), looked));
    // weak, but the other one is hardly better: the pauses between two looks grow
    let mut r = walk("roam-same", -78, -7300);
    let looked = scans(&r);
    r.run(600_000);
    assert_eq!(at(&r), Some(1));
    assert!(
        (3..=8).contains(&(scans(&r) - looked)),
        "{}",
        scans(&r) - looked
    );
}

#[test]
fn a_faster_band_is_better_a_network_without_a_password_never() {
    let mut r = walk("roam-fast", -72, -6900);
    r.air.lock().unwrap().aps.last_mut().unwrap().bss.freq_mhz = 5180;
    r.run(15_000);
    assert_eq!(at(&r), Some(9), "3 dB more, and 5 GHz");
    let mut r = walk("roam-twin", -78, -9000);
    let mut a = r.air.lock().unwrap();
    a.aps.pop();
    a.aps.push(ap(9, b"home", -3000, None, None));
    drop(a);
    r.run(60_000);
    assert_eq!(
        at(&r),
        Some(1),
        "the same name does not make it the same network"
    );
}

#[test]
fn one_that_does_not_take_this_device_is_left_alone_and_the_way_back_is_short() {
    let mut r = walk("roam-refused", -78, -5500);
    r.air.lock().unwrap().aps.last_mut().unwrap().pass = Some("another password");
    r.run(30_000);
    assert_eq!(
        (at(&r), r.core.status().phase),
        (Some(1), WifiPhase::Connected)
    );
    let tried = r.air.lock().unwrap().connects;
    r.run(300_000);
    assert_eq!(
        (at(&r), r.air.lock().unwrap().connects),
        (Some(1), tried),
        "not again so soon"
    );
    r.run(600_000);
    assert!(
        r.air.lock().unwrap().connects > tried,
        "later it may be another one"
    );
    assert_eq!(at(&r), Some(1));
}
