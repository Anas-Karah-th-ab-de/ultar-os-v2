//! The mesh key bound to the device identity: what is kept at pairing, what is refused
//! afterwards, and what stays as it was for devices without a device key.
mod common;
use common::{key, World};
use ed25519_dalek::{Signer, SigningKey};
use std::collections::BTreeMap;
use std::time::Instant;
use ultar_bus::messages::mesh::{DeviceKind, Right};
use ultar_cloud::identity::mesh_binding_message;
use ultar_cloud::{DeviceHome, KeyStore};
use ultar_mesh::binding::Binding;
use ultar_mesh::device::{default_capabilities, id_of};
use ultar_mesh::node::{Config, Effect, Node};
use ultar_mesh::trust::Trust;
use ultar_mesh::wire::Frame;

const PC: (DeviceKind, &[&str]) = (DeviceKind::Desktop, &["editor"]);
const PHONE: (DeviceKind, &[&str]) = (DeviceKind::Phone, &["editor"]);

/// The binding the device key of `seed` signs for `mesh_key`, made with the signing
/// side's own layout (`ultar-cloud`).
fn binding(seed: u8, mesh_key: &[u8; 32]) -> Binding {
    let device = SigningKey::from_bytes(&[seed; 32]);
    let public = device.verifying_key().to_bytes();
    let message = mesh_binding_message(&public, mesh_key);
    Binding {
        device: public,
        proof: device.sign(&message).to_bytes(),
    }
}

fn relink(w: &mut World, a: usize, b: usize) {
    let (ia, ib) = (w.id(a), w.id(b));
    let ea = w.nodes[a].link_down(&ib);
    let eb = w.nodes[b].link_down(&ia);
    w.run(a, ea);
    w.run(b, eb);
    w.link(a, b);
}

/// `true` when `to` treats a frame of `from` as one of a paired device (a job is refused
/// with an answer; a stranger gets none).
fn heard(w: &mut World, from: usize, to: usize) -> bool {
    let job = Frame::Job {
        id: "j".into(),
        program: "p".into(),
        args: Vec::new(),
    };
    let sender = w.id(from);
    !w.nodes[to].frame(&sender, job, w.now).is_empty()
}

/// Phone (0) and PC (1), both with a device key, paired by code.
fn bound_pair(tag: &str) -> World {
    let mut w = World::new(tag, &[PHONE, PC]);
    w.nodes[0].set_binding(Some(binding(10, &key(0))));
    w.nodes[1].set_binding(Some(binding(11, &key(1))));
    w.link(0, 1);
    w.pair(0, 1, None);
    assert!(w.paired(0, 1) && w.paired(1, 0));
    w
}

#[test]
fn a_valid_binding_is_accepted_and_kept_at_pairing() {
    // nobody is refused while the bindings hold
    let w = bound_pair("bind-none-refused");
    assert!(w.nodes[0].refused_peers().is_empty() && w.nodes[1].refused_peers().is_empty());
    let mut w = bound_pair("bind-ok");
    assert!(heard(&mut w, 0, 1) && heard(&mut w, 1, 0));
    // the same device keys again: accepted on every later link
    relink(&mut w, 0, 1);
    assert!(w.paired(0, 1) && w.paired(1, 0));
    assert!(heard(&mut w, 0, 1) && heard(&mut w, 1, 0));
}

#[test]
fn a_missing_binding_is_refused_once_a_device_key_is_kept() {
    let mut w = bound_pair("bind-missing");
    // the phone was reset: its device key and with it the binding are gone
    w.nodes[0].set_binding(None);
    relink(&mut w, 0, 1);
    assert!(!w.paired(1, 0), "the PC kept the phone's device key");
    // it is named as refused (`mesh.relay`), not just as "not paired" (6.3c)
    assert_eq!(w.nodes[1].refused_peers(), vec![w.id(0)]);
    assert!(!heard(&mut w, 0, 1));
    // and nothing of the PC goes to it
    assert!(w.nodes[1].targets().is_empty());
    // the phone still holds the PC's binding, but the PC does not answer it
    assert!(w.paired(0, 1));
}

#[test]
fn another_device_key_is_refused_until_paired_anew() {
    let mut w = bound_pair("bind-foreign");
    // signed in again after a reset: a new device key, validly bound to the same mesh key
    w.nodes[0].set_binding(Some(binding(99, &key(0))));
    relink(&mut w, 0, 1);
    assert!(!w.paired(1, 0) && !heard(&mut w, 0, 1));
    // pairing anew with the code keeps the new device key
    assert_eq!(w.nodes[1].refused_peers(), vec![w.id(0)]);
    w.pair(0, 1, None);
    assert!(w.paired(1, 0) && heard(&mut w, 0, 1));
    assert!(
        w.nodes[1].refused_peers().is_empty(),
        "paired anew: no longer refused"
    );
    relink(&mut w, 0, 1);
    assert!(w.paired(1, 0) && heard(&mut w, 0, 1));
    // the old device key is not accepted any more
    w.nodes[0].set_binding(Some(binding(10, &key(0))));
    relink(&mut w, 0, 1);
    assert!(!w.paired(1, 0));
}

#[test]
fn a_binding_for_another_mesh_key_is_refused() {
    let mut w = bound_pair("bind-swapped");
    w.nodes[0].set_binding(None);
    relink(&mut w, 0, 1);
    let phone = w.id(0);
    // the right device key, but its statement names another mesh key (copied from
    // another channel): it does not hold for this channel's static key
    let copied = binding(10, &key(7)).frame();
    w.nodes[1].frame(&phone, copied, w.now);
    assert!(!w.paired(1, 0) && !heard(&mut w, 0, 1));
    // the PC's own binding presented by the phone
    let theirs = binding(11, &key(1)).frame();
    w.nodes[1].frame(&phone, theirs, w.now);
    assert!(!w.paired(1, 0) && !heard(&mut w, 0, 1));
    // the right one is still accepted afterwards
    let right = binding(10, &key(0)).frame();
    w.nodes[1].frame(&phone, right, w.now);
    assert!(w.paired(1, 0) && heard(&mut w, 0, 1));
}

#[test]
fn a_cut_or_changed_binding_is_refused_and_ends_what_was_accepted() {
    let mut w = bound_pair("bind-cut");
    let phone = w.id(0);
    let Frame::Bind { device, proof } = binding(10, &key(0)).frame() else {
        panic!("not a bind frame");
    };
    let mut flipped = binding(10, &key(0));
    flipped.proof[0] ^= 0x80;
    let bad = [
        Frame::Bind {
            device: device.clone(),
            proof: proof[..proof.len() - 4].to_owned(),
        },
        Frame::Bind {
            device: device[..device.len() - 1].to_owned(),
            proof: proof.clone(),
        },
        Frame::Bind {
            device: device.clone(),
            proof: String::new(),
        },
        Frame::Bind {
            device: "not base64 !".to_owned(),
            proof: proof.clone(),
        },
        flipped.frame(),
    ];
    for frame in bad {
        // accepted before: a bad binding on the same link takes that away
        let good = binding(10, &key(0)).frame();
        w.nodes[1].frame(&phone, good, w.now);
        assert!(w.paired(1, 0));
        let effects = w.nodes[1].frame(&phone, frame.clone(), w.now);
        assert!(effects.contains(&Effect::Changed));
        assert!(!w.paired(1, 0) && !heard(&mut w, 0, 1), "{frame:?}");
    }
}

#[test]
fn devices_without_a_device_key_pair_and_link_as_before() {
    let mut w = World::new("bind-none", &[PHONE, PC]);
    let (phone, pc) = (w.id(0), w.id(1));
    let up = w.nodes[0].link_up(&pc, &key(1));
    assert!(!up
        .iter()
        .any(|e| matches!(e, Effect::Send(_, Frame::Bind { .. }))));
    w.run(0, up);
    let up = w.nodes[1].link_up(&phone, &key(0));
    w.run(1, up);
    w.pair(0, 1, None);
    assert!(w.paired(0, 1) && w.paired(1, 0));
    relink(&mut w, 0, 1);
    assert!(w.paired(0, 1) && w.paired(1, 0));
    assert!(heard(&mut w, 0, 1) && heard(&mut w, 1, 0));
    // one side with an account, the other without: both still accept each other
    w.nodes[0].set_binding(Some(binding(10, &key(0))));
    relink(&mut w, 0, 1);
    assert!(w.paired(0, 1) && w.paired(1, 0));
    assert!(heard(&mut w, 0, 1) && heard(&mut w, 1, 0));
}

#[test]
fn a_stranger_is_not_told_the_device_key() {
    let mut w = World::new("bind-stranger", &[PHONE, PC]);
    w.nodes[0].set_binding(Some(binding(10, &key(0))));
    let pc = w.id(1);
    let up = w.nodes[0].link_up(&pc, &key(1));
    assert!(up
        .iter()
        .any(|e| matches!(e, Effect::Send(_, Frame::Hello { .. }))));
    assert!(!up
        .iter()
        .any(|e| matches!(e, Effect::Send(_, Frame::Bind { .. }))));
    // and a stranger's valid binding makes it no paired device
    let mut w = World::new("bind-stranger-2", &[PHONE, PC]);
    w.link(0, 1);
    let phone = w.id(0);
    w.nodes[1].frame(&phone, binding(10, &key(0)).frame(), w.now);
    assert!(!w.paired(1, 0) && !heard(&mut w, 0, 1));
    assert!(
        w.nodes[1].refused_peers().is_empty(),
        "a stranger is no refused pairing"
    );
}

#[test]
fn a_binding_that_is_not_for_the_own_mesh_key_is_not_presented() {
    let mut w = bound_pair("bind-own");
    // the file was written for another mesh key (a state folder that was replaced)
    w.nodes[0].set_binding(Some(binding(10, &key(5))));
    let pc = w.id(1);
    w.nodes[0].link_down(&pc);
    let up = w.nodes[0].link_up(&pc, &key(1));
    assert!(!up
        .iter()
        .any(|e| matches!(e, Effect::Send(_, Frame::Bind { .. }))));
}

fn config(dir: &std::path::Path) -> Config {
    Config {
        name: "pc".into(),
        kind: DeviceKind::Desktop,
        capabilities: default_capabilities(DeviceKind::Desktop),
        apps: Vec::new(),
        inbox: dir.join("inbox"),
        share: Vec::new(),
        remote_view: false,
    }
}

#[test]
fn an_older_pairing_keeps_working_and_keeps_the_device_key_at_first_sight() {
    let dir = std::env::temp_dir().join(format!("mesh-bind-old-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // The file of the paired devices exactly as versions before the binding wrote it.
    let (file, phone_key) = (dir.join("peers"), key(0));
    let phone = id_of(&phone_key);
    let old: BTreeMap<String, (Vec<u8>, String, String, Vec<Right>)> = BTreeMap::from([(
        phone.clone(),
        (
            phone_key.to_vec(),
            "Phone".to_owned(),
            "phone".to_owned(),
            vec![Right::Handoff, Right::Files],
        ),
    )]);
    ultar_svckit::store::save(&file, &old).unwrap();
    let before = std::fs::read(&file).unwrap();
    let now = Instant::now();
    let paired = |node: &Node| node.state().peers.iter().any(|p| p.id == phone && p.paired);
    let job = || Frame::Job {
        id: "j".into(),
        program: "p".into(),
        args: Vec::new(),
    };

    let mut pc = Node::new(config(&dir), &key(1), Trust::open(&file));
    // no binding yet: accepted as before
    pc.link_up(&phone, &phone_key);
    assert!(paired(&pc) && !pc.frame(&phone, job(), now).is_empty());
    assert!(!dir.join("peers.bound").exists());
    // the first valid binding is kept
    pc.frame(&phone, binding(10, &phone_key).frame(), now);
    assert!(paired(&pc) && dir.join("peers.bound").exists());
    assert_eq!(std::fs::read(&file).unwrap(), before, "old file untouched");

    // after a restart the kept key is required
    let mut pc = Node::new(config(&dir), &key(1), Trust::open(&file));
    pc.link_up(&phone, &phone_key);
    assert!(!paired(&pc) && pc.frame(&phone, job(), now).is_empty());
    pc.frame(&phone, binding(99, &phone_key).frame(), now);
    assert!(!paired(&pc), "another device key");
    pc.frame(&phone, binding(10, &phone_key).frame(), now);
    assert!(paired(&pc) && !pc.frame(&phone, job(), now).is_empty());
    // unreachable, it is still listed as paired
    pc.link_down(&phone);
    assert!(paired(&pc));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_account_services_file_is_what_the_mesh_accepts() {
    let dir = std::env::temp_dir().join(format!("mesh-bind-file-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let home = DeviceHome::new(dir.join("device"));
    let device = home.key_store().unwrap().public_key().unwrap();
    let file = dir.join("mesh.binding");
    std::fs::write(&file, home.mesh_binding(&key(0)).unwrap().unwrap()).unwrap();
    let read = Binding::read(&file, &key(0)).unwrap();
    assert_eq!(read.device, device);
    assert_eq!(Binding::read(&file, &key(1)), None);
    // a node presents it, and the other side keeps exactly this device key
    let mut w = World::new("bind-file-world", &[PHONE, PC]);
    w.nodes[0].set_binding(Some(read));
    w.link(0, 1);
    w.pair(0, 1, None);
    w.nodes[0].set_binding(Some(binding(10, &key(0))));
    relink(&mut w, 0, 1);
    assert!(!w.paired(1, 0));
    w.nodes[0].set_binding(Binding::read(&file, &key(0)));
    relink(&mut w, 0, 1);
    assert!(w.paired(1, 0));
    std::fs::remove_dir_all(dir).unwrap();
}

/// Over real sockets and the real encrypted channel: the binding file of the account
/// service is read before a link, holds for the channel's static key, and its withdrawal
/// (the device was reset) makes the other device refuse.
#[test]
fn the_binding_travels_in_the_encrypted_channel_and_its_withdrawal_is_refused() {
    use common::net::{addr, dev, dir, linked, pair, paired, until, Dev};
    // Switching the mesh off closes the channels, as on a device that goes away.
    fn hang_up(mut dev: Dev) -> ultar_mesh::secure::Keys {
        dev.rt.set_enabled(false);
        dev.net.stop();
        dev.keys
    }
    let d = dir("binding");
    let file = d.join("phone.binding");
    let home = DeviceHome::new(d.join("phone-device"));
    home.key_store().unwrap();
    let mut pc = dev(&d, "pc", DeviceKind::Desktop, None);
    let mut phone = dev(&d, "phone", DeviceKind::Phone, None);
    let mesh_key = <[u8; 32]>::try_from(phone.keys.public.as_slice()).unwrap();
    std::fs::write(&file, home.mesh_binding(&mesh_key).unwrap().unwrap()).unwrap();
    phone.rt.set_binding_file(Some(file.clone()));
    pair(&mut phone, &mut pc);
    let keys = hang_up(phone);
    until(&mut [&mut pc], "phone gone", |d| {
        d[0].rt.node.state().peers.iter().all(|p| !p.reachable)
    });

    // The phone was reset: the account service withdrew the file.
    std::fs::remove_file(&file).unwrap();
    let mut phone = dev(&d, "phone", DeviceKind::Phone, Some(keys));
    phone.rt.set_binding_file(Some(file.clone()));
    phone.net.connect(addr(&pc));
    until(&mut [&mut phone, &mut pc], "link again", |d| {
        linked(d[0], d[1]) && linked(d[1], d[0])
    });
    let end = Instant::now() + std::time::Duration::from_millis(300);
    until(&mut [&mut phone, &mut pc], "settle", |_| {
        Instant::now() > end
    });
    assert!(!paired(&pc, &phone), "the kept device key is missing");
    assert!(pc.rt.node.targets().is_empty());
    let keys = hang_up(phone);
    until(&mut [&mut pc], "phone gone again", |d| {
        d[0].rt.node.state().peers.iter().all(|p| !p.reachable)
    });

    // The same device key again (the file is back): accepted without pairing anew.
    std::fs::write(&file, home.mesh_binding(&mesh_key).unwrap().unwrap()).unwrap();
    let mut phone = dev(&d, "phone", DeviceKind::Phone, Some(keys));
    phone.rt.set_binding_file(Some(file));
    phone.net.connect(addr(&pc));
    until(&mut [&mut phone, &mut pc], "accepted again", |d| {
        paired(d[1], d[0]) && paired(d[0], d[1])
    });
    std::fs::remove_dir_all(d).unwrap();
}
