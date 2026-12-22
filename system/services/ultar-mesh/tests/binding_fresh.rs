//! The device key signs each channel of the mesh (OFFEN-PLAN 6.3b): once a device showed that it
//! signs its channels, a channel with its mesh key and binding but without that signature – as a
//! copy of its keys on another machine would have – is not paired.
mod common;
use common::{key, World};
use ed25519_dalek::{Signer, SigningKey};
use ultar_bus::messages::mesh::DeviceKind;
use ultar_cloud::identity::mesh_binding_message;
use ultar_cloud::DeviceHome;
use ultar_mesh::binding::Binding;
use ultar_mesh::node::Effect;
use ultar_mesh::wire::Frame;

const PC: (DeviceKind, &[&str]) = (DeviceKind::Desktop, &["editor"]);
const PHONE: (DeviceKind, &[&str]) = (DeviceKind::Phone, &["editor"]);
const MONTH: u64 = 30 * 24 * 60 * 60;

fn binding(seed: u8, mesh_key: &[u8; 32]) -> Binding {
    let until = ultar_mesh::binding::now() + MONTH;
    let device = SigningKey::from_bytes(&[seed; 32]);
    let public = device.verifying_key().to_bytes();
    let message = mesh_binding_message(&public, mesh_key, until);
    Binding {
        device: public,
        proof: device.sign(&message).to_bytes(),
        until: Some(until),
    }
}

fn write_binding(home: &DeviceHome, file: &std::path::Path, mesh_key: &[u8; 32]) {
    let until = ultar_mesh::binding::now() + MONTH;
    let line = home.mesh_binding(mesh_key, until).unwrap().unwrap();
    std::fs::write(file, line).unwrap();
}

fn relink(w: &mut World, a: usize, b: usize) {
    let (ia, ib) = (w.id(a), w.id(b));
    let ea = w.nodes[a].link_down(&ib);
    let eb = w.nodes[b].link_down(&ia);
    w.run(a, ea);
    w.run(b, eb);
    w.link(a, b);
}

fn heard(w: &mut World, from: usize, to: usize) -> bool {
    let job = Frame::Job {
        id: "j".into(),
        program: "p".into(),
        args: Vec::new(),
    };
    let sender = w.id(from);
    !w.nodes[to].frame(&sender, job, w.now).is_empty()
}

fn bound_pair(tag: &str) -> World {
    let mut w = World::new(tag, &[PHONE, PC]);
    w.nodes[0].set_binding(Some(binding(10, &key(0))));
    w.nodes[1].set_binding(Some(binding(11, &key(1))));
    w.link(0, 1);
    w.pair(0, 1, None);
    assert!(w.paired(0, 1) && w.paired(1, 0));
    w
}

/// The device key's signature over a channel's handshake hash (the layout of `ultar-cloud`).
fn channel_proof(seed: u8, hash: &[u8; 32]) -> String {
    let device = SigningKey::from_bytes(&[seed; 32]);
    let public = device.verifying_key().to_bytes();
    let message = ultar_cloud::identity::mesh_channel_message(&public, hash);
    ultar_mesh::device::encode(&device.sign(&message).to_bytes())
}

/// 6.3b, against a copy of the keys: once a device signed one of its channels with its device
/// key, every later channel must be signed – a channel with the right mesh key and binding but
/// without that signature, or with the signature of another channel, is not paired.
#[test]
fn once_a_device_signs_its_channels_an_unsigned_or_copied_one_is_refused() {
    let mut w = bound_pair("bind-fresh");
    let (phone, pc) = (w.id(0), w.id(1));
    let (h1, h2) = ([0x11; 32], [0x22; 32]);
    // the phone presents a binding: it is asked to sign this channel
    let prove = w.nodes[0].set_link_hash(&pc, h1);
    assert!(matches!(prove, Some(Effect::Prove { ref peer, hash }) if *peer == pc && hash == h1));
    w.nodes[1].set_link_hash(&phone, h1);
    // counter-check: before any signature the PC takes it as before
    assert!(w.paired(1, 0) && !w.nodes[1].wants_fresh(&phone));
    let fresh = Frame::Fresh {
        proof: channel_proof(10, &h1),
    };
    w.nodes[1].frame(&phone, fresh, w.now);
    assert!(w.paired(1, 0) && w.nodes[1].wants_fresh(&phone));
    // a new channel without the signature: not paired
    relink(&mut w, 0, 1);
    w.nodes[1].set_link_hash(&phone, h2);
    assert!(!w.paired(1, 0) && !heard(&mut w, 0, 1));
    // the signature of the earlier channel (copied): still not
    let old = Frame::Fresh {
        proof: channel_proof(10, &h1),
    };
    w.nodes[1].frame(&phone, old, w.now);
    assert!(!w.paired(1, 0));
    // another device key's signature of this channel: not either
    let foreign = Frame::Fresh {
        proof: channel_proof(99, &h2),
    };
    w.nodes[1].frame(&phone, foreign, w.now);
    assert!(!w.paired(1, 0));
    // the right one: paired again
    let right = Frame::Fresh {
        proof: channel_proof(10, &h2),
    };
    w.nodes[1].frame(&phone, right, w.now);
    assert!(w.paired(1, 0) && heard(&mut w, 0, 1));
}

/// Over real sockets: both ends know the same handshake hash; the phone's runtime asks for it to
/// be signed, the account service's signature makes the PC keep its channels signed, and a later
/// channel that is not signed is not paired.
#[test]
fn a_real_channel_is_signed_over_its_handshake_hash() {
    use common::net::{addr, dev, dir, linked, pair, paired, until};
    let d = dir("binding-fresh");
    let file = d.join("phone.binding");
    let home = DeviceHome::new(d.join("phone-device"));
    home.key_store().unwrap();
    let mut pc = dev(&d, "pc", DeviceKind::Desktop, None);
    let mut phone = dev(&d, "phone", DeviceKind::Phone, None);
    let mesh_key = <[u8; 32]>::try_from(phone.keys.public.as_slice()).unwrap();
    write_binding(&home, &file, &mesh_key);
    phone.rt.set_binding_file(Some(file.clone()));
    pair(&mut phone, &mut pc);
    let pc_id = pc.rt.node.id().to_owned();
    let hash = phone
        .host
        .iter()
        .rev()
        .find_map(|e| match e {
            Effect::Prove { peer, hash } if *peer == pc_id => Some(*hash),
            _ => None,
        })
        .expect("the phone asks to sign its channel");
    let proof = home.mesh_channel_proof(&hash).unwrap().unwrap();
    assert!(phone
        .rt
        .prove(&pc_id, &hash, &ultar_mesh::device::encode(&proof)));
    assert!(!phone.rt.prove(&pc_id, &[0; 32], "x"), "another channel");
    let phone_id = phone.rt.node.id().to_owned();
    until(&mut [&mut phone, &mut pc], "signed", |d| {
        d[1].rt.node.wants_fresh(&phone_id)
    });
    assert!(paired(&pc, &phone));
    // the phone comes back on a new channel and does not sign it: the PC refuses it
    let keys = phone.keys.clone();
    phone.rt.set_enabled(false);
    phone.net.stop();
    until(&mut [&mut pc], "phone gone", |d| {
        d[0].rt.node.state().peers.iter().all(|p| !p.reachable)
    });
    let mut phone = dev(&d, "phone", DeviceKind::Phone, Some(keys));
    phone.rt.set_binding_file(Some(file));
    phone.net.connect(addr(&pc));
    until(&mut [&mut phone, &mut pc], "link again", |d| {
        linked(d[1], d[0])
    });
    assert!(!paired(&pc, &phone), "an unsigned channel");
    std::fs::remove_dir_all(d).unwrap();
}
