//! Devices in different networks: they meet through a relay that follows the server's
//! rules, pair with a code and carry a file through it. The relay enters a mesh key only
//! with the binding of a device key of the account (`docs/archiv/DEVICE-IDENTITY.md` §4.1).
mod common;
use common::net::{dev, dir, linked, paired, until};
use common::relay::{self as stand_in, bind, device_key, login};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use ultar_bus::messages::mesh::{DeviceKind, SendOutcome};
use ultar_mesh::node::Effect;
use ultar_mesh::relay::{Relay, State};

fn wait_for(what: &str, done: impl Fn() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < Duration::from_secs(20), "never: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The phone sends a file to the PC it is paired with, through whatever links them.
fn hand_over(d: &Path, phone: &mut common::net::Dev, pc: &mut common::net::Dev) {
    let pc_id = pc.rt.node.id().to_owned();
    let content: Vec<u8> = (0..400_000u32).map(|i| (i % 241) as u8).collect();
    let source = d.join("far.bin");
    std::fs::write(&source, &content).unwrap();
    let (outcome, effects) =
        phone
            .rt
            .node
            .send_file(&pc_id, source.to_str().unwrap(), Instant::now());
    assert!(
        matches!(outcome, SendOutcome::Offered { .. }),
        "{outcome:?}"
    );
    phone.rt.apply(effects);
    until(&mut [&mut *phone, &mut *pc], "asked", |d| {
        d[1].host.iter().any(|e| matches!(e, Effect::Incoming(_)))
    });
    let offer = pc.host.iter().find_map(|e| match e {
        Effect::Incoming(i) => Some(i.offer),
        _ => None,
    });
    let (_, effects) = pc.rt.node.answer(offer.unwrap(), true, Instant::now());
    let left = pc.rt.apply(effects);
    pc.host.extend(left);
    until(&mut [&mut *phone, &mut *pc], "arrived", |d| {
        d[1].host.iter().any(|e| matches!(e, Effect::Open { .. }))
    });
    assert_eq!(
        std::fs::read(d.join("inbox-pc").join("far.bin")).unwrap(),
        content
    );
}

#[test]
fn devices_in_different_networks_meet_through_the_relay_and_hand_a_file_over() {
    let d = dir("relay");
    let relay = stand_in::start(vec![device_key(1), device_key(2)]);
    let url = relay.url.clone();
    let mut phone = dev(&d, "phone", DeviceKind::Phone, None);
    let mut pc = dev(&d, "pc", DeviceKind::Desktop, None);
    let mut stranger = dev(&d, "stranger", DeviceKind::Desktop, None);
    let mut thief = dev(&d, "thief", DeviceKind::Desktop, None);
    let bound = [
        bind(&d, "phone", 1, &phone.keys.public),
        bind(&d, "pc", 2, &pc.keys.public),
        bind(&d, "stranger", 3, &stranger.keys.public),
        // The relay token was taken; the thief's own device key is not one of the account.
        bind(&d, "thief", 4, &thief.keys.public),
    ];
    let [for_phone, for_pc, for_stranger, for_thief] = bound.map(Some);
    phone.net.use_relay(login(&url, "good", "phone", for_phone));
    pc.net.use_relay(login(&url, "good", "pc", for_pc));
    stranger
        .net
        .use_relay(login(&url, "stolen", "stranger", for_stranger));
    thief.net.use_relay(login(&url, "good", "thief", for_thief));
    // Nobody knows anybody's address: the relay is the only way.
    until(
        &mut [&mut phone, &mut pc, &mut stranger, &mut thief],
        "met",
        |d| linked(d[0], d[1]) && linked(d[1], d[0]),
    );
    assert_eq!(phone.net.relay_state(), Some(State::Online));
    wait_for("refusals", || {
        stranger.net.relay_state() == Some(State::TokenRefused)
            && thief.net.relay_state() == Some(State::BindingRefused)
    });
    assert!(
        stranger.rt.node.state().peers.is_empty(),
        "a wrong token meets nobody"
    );
    assert!(
        thief.rt.node.state().peers.is_empty(),
        "the token without a device key of the account meets nobody"
    );
    // Met is not trusted: the code is still needed.
    assert!(!paired(&phone, &pc));
    let code = pc.rt.node.pair_begin(Instant::now()).code;
    let pc_id = pc.rt.node.id().to_owned();
    let (_, effects) = phone.rt.node.pair_join(&pc_id, &code);
    phone.rt.apply(effects);
    until(&mut [&mut phone, &mut pc], "paired", |d| {
        paired(d[0], d[1]) && paired(d[1], d[0])
    });

    hand_over(&d, &mut phone, &mut pc);
    std::fs::remove_dir_all(d).unwrap();
}

fn relay_of(url: &str, binding: Option<PathBuf>, key: &[u8]) -> std::sync::Arc<Relay> {
    let (incoming, _arriving) = std::sync::mpsc::channel();
    Relay::start(login(url, "good", "pc", binding), key.to_vec(), incoming)
}

#[test]
fn without_a_binding_the_device_does_not_sign_in_and_says_why() {
    let d = dir("relay-unbound");
    let relay = stand_in::start(vec![device_key(1)]);
    let key = [7u8; 32];
    let file = d.join("mesh.binding");
    let none = relay_of(&relay.url, None, &key);
    let missing = relay_of(&relay.url, Some(file.clone()), &key);
    // A binding for another mesh key is none for this one.
    let other = relay_of(&relay.url, Some(bind(&d, "other", 1, &[8; 32])), &key);
    wait_for("the reason", || {
        [&none, &missing, &other]
            .iter()
            .all(|r| r.state() == State::NoBinding)
    });
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(relay.logins.load(Ordering::SeqCst), 0, "nothing was sent");
    // The account service writes the binding after sign-in: the relay follows by itself.
    std::fs::rename(bind(&d, "late", 1, &key), &file).unwrap();
    wait_for("signed in", || missing.state() == State::Online);
    assert_eq!(relay.logins.load(Ordering::SeqCst), 1);
    assert_eq!(none.state(), State::NoBinding);
    for r in [none, missing, other] {
        r.stop();
    }
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn a_refused_binding_is_not_tried_again_until_it_changes() {
    let d = dir("relay-refused");
    let relay = stand_in::start(vec![device_key(1)]);
    let key = [7u8; 32];
    // A device key the account does not know (removed device, or a taken token).
    let file = bind(&d, "mesh", 9, &key);
    let client = relay_of(&relay.url, Some(file.clone()), &key);
    wait_for("refused", || client.state() == State::BindingRefused);
    // The plain pauses (1 s, 2 s, …) would have asked again by now.
    std::thread::sleep(Duration::from_millis(4500));
    assert_eq!(relay.logins.load(Ordering::SeqCst), 1, "asked once");
    assert_eq!(client.state(), State::BindingRefused);
    // A new binding (the device was added to the account again) is presented at once.
    std::fs::rename(bind(&d, "fresh", 1, &key), &file).unwrap();
    wait_for("signed in", || client.state() == State::Online);
    assert_eq!(relay.logins.load(Ordering::SeqCst), 2);
    client.stop();
    std::fs::remove_dir_all(d).unwrap();
}
