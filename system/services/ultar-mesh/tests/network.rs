//! Two devices as two runtimes with real sockets and the real encrypted channel.
mod common;
use common::net::{addr, dev, dir, has, jobs_dir, linked, pair, paired, until};
use std::net::SocketAddr;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use ultar_bus::messages::mesh::{
    Activity, Capability, DeviceKind, OfferState, Right, SendOutcome,
};
use ultar_mesh::compute::{Job, LOCAL};
use ultar_mesh::net::{Net, NetEvent, ANNOUNCE_EVERY};
use ultar_mesh::node::Effect;
use ultar_mesh::secure::Keys;
use ultar_svckit::testkit::free_port;

#[test]
fn a_document_continues_on_the_other_device_over_the_network() {
    let d = dir("handoff");
    let mut phone = dev(&d, "phone", DeviceKind::Phone, None);
    let mut pc = dev(&d, "pc", DeviceKind::Desktop, None);
    pair(&mut phone, &mut pc);

    let content: Vec<u8> = (0..1_500_000u32).map(|i| (i % 253) as u8).collect();
    let source = d.join("report.txt");
    std::fs::write(&source, &content).unwrap();
    phone.rt.node.set_activity(Some(Activity {
        app: "editor".into(),
        title: "report.txt".into(),
        uri: Some(format!("file://{}#line=40", source.display())),
        file: Some(source.to_str().unwrap().to_owned()),
    }));
    let (outcome, effects) = phone.rt.node.send(None, Instant::now());
    assert!(
        matches!(outcome, SendOutcome::Offered { .. }),
        "{outcome:?}"
    );
    phone.rt.apply(effects);
    until(&mut [&mut phone, &mut pc], "asked", |d| {
        d[1].host.iter().any(|e| matches!(e, Effect::Incoming(_)))
    });
    let offer = pc.host.iter().find_map(|e| match e {
        Effect::Incoming(i) => Some(i.offer),
        _ => None,
    });
    assert!(
        !d.join("inbox-pc").exists(),
        "nothing arrives before the person accepts"
    );
    let (ok, effects) = pc.rt.node.answer(offer.unwrap(), true, Instant::now());
    assert!(ok);
    let left = pc.rt.apply(effects);
    pc.host.extend(left);
    until(&mut [&mut phone, &mut pc], "arrived", |d| {
        d[1].host.iter().any(|e| matches!(e, Effect::Open { .. }))
    });
    let (offer, app, uri) = pc
        .host
        .iter()
        .find_map(|e| match e {
            Effect::Open { offer, app, uri } => Some((*offer, app.clone(), uri.clone().unwrap())),
            _ => None,
        })
        .unwrap();
    let arrived = d.join("inbox-pc").join("report.txt");
    assert_eq!(app, "editor");
    assert_eq!(uri, format!("file://{}#line=40", arrived.display()));
    assert_eq!(std::fs::read(&arrived).unwrap(), content);
    let effects = pc.rt.node.opened(offer, true);
    pc.rt.apply(effects);
    until(&mut [&mut phone, &mut pc], "opened", |d| {
        has(d[0], OfferState::Opened)
    });
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn pairing_survives_a_restart_and_a_switched_off_device_is_unreachable() {
    let d = dir("restart");
    let mut phone = dev(&d, "phone", DeviceKind::Phone, None);
    let mut pc = dev(&d, "pc", DeviceKind::Desktop, None);
    pair(&mut phone, &mut pc);
    let effects = pc.rt.set_enabled(false);
    pc.host.extend(effects);
    pc.net.stop();
    until(&mut [&mut phone], "gone", |d| {
        d[0].rt
            .node
            .state()
            .peers
            .iter()
            .all(|p| p.paired && !p.reachable)
    });
    // Files greys out a device that keeps files and is away: it must still be said to keep them.
    let away = phone.rt.node.state().peers.remove(0);
    assert!(away.capabilities.contains(&Capability::Files), "{away:?}");
    // The computer starts again with the same key and the same trust file: no code needed.
    let keys = pc.keys.clone();
    drop(pc);
    let mut pc = dev(&d, "pc", DeviceKind::Desktop, Some(keys));
    phone.net.connect(addr(&pc));
    until(&mut [&mut phone, &mut pc], "back", |d| {
        paired(d[0], d[1]) && paired(d[1], d[0])
    });
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn jobs_run_on_the_other_device_only_with_its_permission() {
    let d = dir("compute");
    let mut phone = dev(&d, "phone", DeviceKind::Phone, None);
    let mut pc = dev(&d, "pc", DeviceKind::Desktop, None);
    pair(&mut phone, &mut pc);
    let jobs = |tag: &str| -> Vec<Job> {
        (0..6)
            .map(|i| Job {
                id: format!("{tag}{i}"),
                program: "square".into(),
                args: vec![i.to_string()],
            })
            .collect()
    };
    // Not allowed yet: the computer refuses, the phone does the work itself.
    assert!(phone.rt.compute(jobs("a")));
    assert!(!phone.rt.compute(jobs("x")), "one run at a time");
    let mut results = None;
    let end = Instant::now() + Duration::from_secs(60);
    while results.is_none() {
        until(&mut [&mut phone, &mut pc], "step", |_| true);
        results = phone.rt.computed();
        assert!(Instant::now() < end, "timeout: refused run");
        std::thread::sleep(Duration::from_millis(20));
    }
    let results = results.unwrap();
    assert_eq!(results.len(), 6);
    assert!(results.iter().all(|r| r.by == LOCAL), "{results:?}");
    // Allowed: the computer does it.
    let phone_id = phone.rt.node.id().to_owned();
    let mut rights = ultar_mesh::trust::DEFAULT_RIGHTS.to_vec();
    rights.push(Right::Compute);
    assert!(pc.rt.node.set_rights(&phone_id, &rights).0);
    assert!(pc.rt.lends_to(&phone_id));
    assert!(phone.rt.compute(jobs("b")));
    let mut results = None;
    let end = Instant::now() + Duration::from_secs(60);
    while results.is_none() {
        until(&mut [&mut phone, &mut pc], "step", |_| true);
        results = phone.rt.computed();
        assert!(Instant::now() < end, "timeout: lent run");
        std::thread::sleep(Duration::from_millis(20));
    }
    let results = results.unwrap();
    let outputs: Vec<&str> = results.iter().map(|r| r.output.trim()).collect();
    assert_eq!(outputs, ["0", "1", "4", "9", "16", "25"]);
    assert!(
        results.iter().all(|r| r.by == pc.rt.node.id()),
        "{results:?}"
    );
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn a_program_outside_the_jobs_folder_never_runs() {
    use ultar_mesh::runtime::job_program;
    let d = dir("jobs");
    let jobs = jobs_dir(&d);
    assert!(job_program(Some(&jobs), "square").is_some());
    for bad in [
        "sh",
        "/bin/sh",
        "../square",
        "./square",
        "",
        ".hidden",
        "a b",
    ] {
        assert!(job_program(Some(&jobs), bad).is_none(), "{bad}");
    }
    assert!(job_program(None, "square").is_none());
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn two_devices_find_each_other_by_their_announcements() {
    use std::net::UdpSocket;
    use ultar_mesh::net::Announcing;
    let d = dir("announce");
    let port = |_: u8| {
        UdpSocket::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port()
    };
    let (udp_a, udp_b) = (port(0), port(1));
    let mut a = dev(&d, "a", DeviceKind::Phone, None);
    let mut b = dev(&d, "b", DeviceKind::Desktop, None);
    let bind: SocketAddr = "127.0.0.1:0".parse().unwrap();
    let to = |udp: u16| -> SocketAddr { format!("127.0.0.1:{udp}").parse().unwrap() };
    let (ta, tb) = (a.tx.clone(), b.tx.clone());
    a.net = Net::start(
        a.keys.clone(),
        bind,
        Some(Announcing {
            port: udp_a,
            to: to(udp_b),
        }),
        ta,
    )
    .unwrap();
    b.net = Net::start(
        b.keys.clone(),
        bind,
        Some(Announcing {
            port: udp_b,
            to: to(udp_a),
        }),
        tb,
    )
    .unwrap();
    // Nobody connects by hand: the announcements do it, and only one channel is opened.
    until(&mut [&mut a, &mut b], "found", |d| {
        linked(d[0], d[1]) && linked(d[1], d[0])
    });
    assert_eq!(a.rt.node.state().peers.len(), 1);
    std::fs::remove_dir_all(d).unwrap();
}

/// Two devices that know each other's address dial each other at about the same time
/// (OFFEN-PLAN 7.28, helper test `together.rs`): two channels open, A (the phone dialed)
/// and B (the computer dialed). Here the phone takes A first and B second, the computer
/// the other way round – before, each kept the newer channel and closed the other one, so
/// both were closed and nobody dialed again. Now both keep the channel opened by the device
/// with the smaller id, and a known address is dialed again while no channel to it is open.
#[test]
fn two_devices_that_dial_each_other_at_once_keep_one_channel() {
    let d = dir("both-dial");
    let mut phone = dev(&d, "phone", DeviceKind::Phone, None);
    let mut pc = dev(&d, "pc", DeviceKind::Desktop, None);
    let wait = Duration::from_secs(20);
    phone.net.connect(addr(&pc));
    let a = (
        phone.rx.recv_timeout(wait).unwrap(),
        pc.rx.recv_timeout(wait).unwrap(),
    );
    pc.net.connect(addr(&phone));
    let b = (
        phone.rx.recv_timeout(wait).unwrap(),
        pc.rx.recv_timeout(wait).unwrap(),
    );
    for (device, order) in [(&mut phone, [a.0, b.0]), (&mut pc, [b.1, a.1])] {
        for up in order {
            let left = device.rt.handle(up, Instant::now());
            device.host.extend(left);
        }
    }
    // no further dial from the test (`pair` would dial once more)
    until(&mut [&mut phone, &mut pc], "link", |d| {
        linked(d[0], d[1]) && linked(d[1], d[0])
    });
    let code = pc.rt.node.pair_begin(Instant::now()).code;
    let pc_id = pc.rt.node.id().to_owned();
    let (ok, effects) = phone.rt.node.pair_join(&pc_id, &code);
    assert!(ok);
    phone.rt.apply(effects);
    // and it stays one channel
    std::thread::sleep(Duration::from_secs(3));
    until(&mut [&mut phone, &mut pc], "still paired", |d| {
        paired(d[0], d[1]) && paired(d[1], d[0])
    });
    std::fs::remove_dir_all(d).unwrap();
}

/// Two devices that know each other's address: the first one's dial comes too early, so the
/// second one opens the channel. When the first dials again, that channel stays – a call or a
/// remote view runs over it – and no second one comes into being at either end.
#[test]
fn a_late_dial_to_a_linked_device_leaves_the_channel_alone() {
    let here = |port| SocketAddr::from(([127, 0, 0, 1], port));
    let (a, b) = (free_port(), free_port());
    let start = |own, other| {
        let (events, arrived) = mpsc::channel();
        let net = Net::start(Keys::generate().unwrap(), here(own), None, events).unwrap();
        net.connect(here(other));
        (net, arrived)
    };
    let (_first, at_first) = start(a, b);
    std::thread::sleep(Duration::from_millis(200));
    let (_second, at_second) = start(b, a);
    let (mut up, mut down) = ([0, 0], [0, 0]);
    let mut kept = Vec::new();
    let end = Instant::now() + 3 * ANNOUNCE_EVERY;
    while Instant::now() < end {
        for (i, arrived) in [&at_first, &at_second].into_iter().enumerate() {
            match arrived.recv_timeout(Duration::from_millis(20)) {
                Ok(NetEvent::Up { sender, .. }) => {
                    up[i] += 1;
                    kept.push(sender);
                }
                Ok(NetEvent::Down { .. }) => down[i] += 1,
                _ => {}
            }
        }
    }
    assert_eq!((up, down), ([1, 1], [0, 0]), "channels opened and ended");
}

/// The account service withdraws this device's binding (signed out, removed from the
/// account): the standing channel ends at once, and the paired device that kept the
/// device key does not take the device back without one (`OFFEN-PLAN.md` 6.3b).
#[test]
fn a_withdrawn_binding_ends_the_standing_channel() {
    use ed25519_dalek::{Signer, SigningKey};
    let d = dir("withdrawn");
    let mut phone = dev(&d, "phone", DeviceKind::Phone, None);
    let mut pc = dev(&d, "pc", DeviceKind::Desktop, None);
    // the phone's device key vouches for its mesh key, in the file the account service keeps
    let device = SigningKey::from_bytes(&[10; 32]);
    // it holds for 30 days (6.3b: at most 90)
    let end = ultar_mesh::binding::now() + 30 * 24 * 3600;
    let message = ultar_cloud::identity::mesh_binding_message(
        &device.verifying_key().to_bytes(),
        &<[u8; 32]>::try_from(phone.keys.public.as_slice()).unwrap(),
        end,
    );
    let binding = ultar_mesh::binding::Binding {
        device: device.verifying_key().to_bytes(),
        proof: device.sign(&message).to_bytes(),
        until: Some(end),
    };
    let file = d.join("binding-phone");
    std::fs::write(&file, format!("{}\n", binding.line())).unwrap();
    phone.rt.set_binding_file(Some(file.clone()));
    pair(&mut phone, &mut pc);
    // a few looks later nothing changed: the channel stands
    let still = Instant::now() + Duration::from_secs(3);
    until(&mut [&mut phone, &mut pc], "still linked", |_| {
        Instant::now() > still
    });
    assert!(paired(&pc, &phone) && paired(&phone, &pc));
    std::fs::remove_file(&file).unwrap();
    until(&mut [&mut phone, &mut pc], "channel ended", |d| {
        !linked(d[1], d[0])
    });
    // linking again: the PC kept the phone's device key and refuses it without a binding
    phone.net.connect(addr(&pc));
    let wait = Instant::now() + Duration::from_secs(3);
    until(&mut [&mut phone, &mut pc], "a while", |_| {
        Instant::now() > wait
    });
    assert!(!paired(&pc, &phone), "refused without a binding");
    std::fs::remove_dir_all(d).unwrap();
}
