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
use ultar_mesh::channel::SIGN_AGAIN;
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
fn signed(seed: u8, hash: &[u8; 32]) -> [u8; 64] {
    let device = SigningKey::from_bytes(&[seed; 32]);
    let public = device.verifying_key().to_bytes();
    let message = ultar_cloud::identity::mesh_channel_message(&public, hash);
    device.sign(&message).to_bytes()
}

/// The same as a frame of the mesh carries it.
fn channel_proof(seed: u8, hash: &[u8; 32]) -> String {
    ultar_mesh::device::encode(&signed(seed, hash))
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

/// The account service writes its signatures in base64url, the frames of the mesh carry the
/// standard alphabet: every one of them arrives whole, also from a device that still sends the
/// account service's text. Read in the wrong alphabet 14 of 15 were refused: a device that had
/// signed one of its channels was a stranger on nearly every later one.
#[test]
fn every_signature_of_the_account_service_counts() {
    let mut w = bound_pair("bind-text");
    let (phone, pc) = (w.id(0), w.id(1));
    let once = Frame::Fresh {
        proof: channel_proof(10, &[0xFF; 32]),
    };
    w.nodes[1].set_link_hash(&phone, [0xFF; 32]);
    w.nodes[1].frame(&phone, once, w.now);
    assert!(w.nodes[1].wants_fresh(&phone));
    for i in 0..48 {
        let hash = [i; 32];
        relink(&mut w, 0, 1);
        w.nodes[0].set_link_hash(&pc, hash);
        w.nodes[1].set_link_hash(&phone, hash);
        assert!(!w.paired(1, 0), "not signed yet");
        let proof = ultar_cloud::identity::encode(&signed(10, &hash));
        let sent = w.nodes[0].fresh_frame(&pc, &hash, &proof).unwrap();
        let older = Frame::Fresh { proof };
        w.nodes[1].frame(&phone, if i % 2 == 0 { sent } else { older }, w.now);
        assert!(w.paired(1, 0), "signature {i}");
    }
}

/// The account service was busy or just starting when the channel opened: its signature is asked
/// for again until it went out on this very channel – before, the other device refused this one
/// until the channel ended for another reason.
#[test]
fn a_channel_that_is_not_signed_yet_is_asked_for_again() {
    let mut w = bound_pair("bind-again");
    let pc = w.id(1);
    let (h1, h2) = ([0x33; 32], [0x44; 32]);
    w.nodes[0].set_link_hash(&pc, h1);
    let start = w.now;
    let asked = |w: &mut World, waits: f32, wanted: [u8; 32]| {
        let effects = w.nodes[0].tick(start + SIGN_AGAIN.mul_f32(waits));
        let prove = |e: &&Effect| matches!(e, Effect::Prove { hash, .. } if *hash == wanted);
        effects.iter().filter(prove).count()
    };
    assert_eq!(asked(&mut w, 0.0, h1), 0, "asked when the channel opened");
    assert_eq!(asked(&mut w, 0.9, h1), 0);
    assert_eq!(asked(&mut w, 1.0, h1), 1);
    assert_eq!(asked(&mut w, 1.1, h1), 0, "one question at a time");
    assert_eq!(asked(&mut w, 2.0, h1), 1, "until it is signed");
    // no answer, or the answer for an earlier channel, is no signature
    assert!(w.nodes[0].fresh_frame(&pc, &h1, "").is_none());
    let proof = channel_proof(10, &h1);
    assert!(w.nodes[0].fresh_frame(&pc, &h2, &proof).is_none());
    assert!(w.nodes[0].fresh_frame(&pc, &h1, &proof[1..]).is_none());
    assert_eq!(asked(&mut w, 3.0, h1), 1);
    assert!(w.nodes[0].fresh_frame(&pc, &h1, &proof).is_some());
    assert_eq!(asked(&mut w, 9.0, h1), 0, "signed");
    // the next channel is signed on its own
    relink(&mut w, 0, 1);
    w.nodes[0].set_link_hash(&pc, h2);
    assert_eq!(asked(&mut w, 10.0, h2), 0);
    assert_eq!(asked(&mut w, 11.0, h2), 1);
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
    // as the account service writes it (`account.mesh_proof`)
    let proof = ultar_cloud::identity::encode(&proof);
    assert!(phone.rt.prove(&pc_id, &hash, &proof));
    let other = phone.rt.prove(&pc_id, &[0; 32], &proof);
    assert!(!other, "another channel");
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
