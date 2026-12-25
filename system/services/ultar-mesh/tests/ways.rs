//! The ways to a device and what becomes of them: a device that starts again or whose network went
//! is met again from both ends, at the relay and in the local network, and a device that came home
//! is reached directly again – unless something runs over the relay.
mod common;
use common::net::{addr, dev, dir, pair, paired, until, Dev};
use common::relay::{bind, device_key, login, start, StandIn};
use std::net::{SocketAddr, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use ultar_bus::messages::mesh::{DeviceKind, SendOutcome};
use ultar_mesh::net::{Announcing, Net};
use ultar_mesh::node::Effect;
use ultar_mesh::secure::Keys;
use ultar_svckit::testkit::free_port;

/// Two devices of one account. The first one has the smaller id: it is the one that dials.
struct Pair {
    dir: PathBuf,
    relay: StandIn,
    first: Dev,
    second: Dev,
}

fn at_relay(d: &Path, relay: &StandIn, name: &str, seed: u8, device: &mut Dev) {
    let binding = bind(d, name, seed, &device.keys.public);
    let login = login(&relay.url, "good", name, Some(binding));
    device.net.use_relay(login);
}

fn sorted_keys() -> (Keys, Keys) {
    let (a, b) = (Keys::generate().unwrap(), Keys::generate().unwrap());
    let id = |keys: &Keys| ultar_mesh::device::id_of(&keys.public);
    if id(&a) < id(&b) {
        (a, b)
    } else {
        (b, a)
    }
}

/// Both are at the relay and coupled; the first one listens for announcements on `heard`.
fn coupled_at_the_relay(tag: &str, heard: u16) -> Pair {
    let dir = dir(tag);
    let relay = start(vec![device_key(1), device_key(2)]);
    let (one, two) = sorted_keys();
    let mut first = dev(&dir, "first", DeviceKind::Desktop, Some(one));
    let mut second = dev(&dir, "second", DeviceKind::Phone, Some(two));
    let nobody = UdpSocket::bind("127.0.0.1:0").unwrap();
    let announce = Announcing {
        port: heard,
        to: nobody.local_addr().unwrap(),
    };
    let bind_to: SocketAddr = "127.0.0.1:0".parse().unwrap();
    let events = first.tx.clone();
    first.net = Net::start(first.keys.clone(), bind_to, Some(announce), events).unwrap();
    at_relay(&dir, &relay, "first", 1, &mut first);
    at_relay(&dir, &relay, "second", 2, &mut second);
    until(&mut [&mut first, &mut second], "met", |d| {
        common::net::linked(d[0], d[1]) && common::net::linked(d[1], d[0])
    });
    let code = second.rt.node.pair_begin(Instant::now()).code;
    let id = second.rt.node.id().to_owned();
    let (ok, effects) = first.rt.node.pair_join(&id, &code);
    assert!(ok);
    first.rt.apply(effects);
    until(&mut [&mut first, &mut second], "coupled", both);
    assert_eq!(relayed(&first, &second), [true, true]);
    Pair {
        dir,
        relay,
        first,
        second,
    }
}

fn both(d: &[&mut Dev]) -> bool {
    paired(d[0], d[1]) && paired(d[1], d[0])
}

/// The two are coupled, and still are a moment later: a channel that one of them gives up again at
/// once is none.
fn coupled(first: &mut Dev, second: &mut Dev) {
    until(&mut [first, second], "coupled at both ends", both);
    let end = Instant::now() + Duration::from_secs(1);
    until(&mut [first, second], "a moment later", |_| {
        Instant::now() >= end
    });
    assert!(both(&[first, second]), "the channel did not last");
}

/// Whether each of the two says that it reaches the other one through the relay.
fn relayed(a: &Dev, b: &Dev) -> [bool; 2] {
    let says = |x: &Dev, y: &Dev| {
        let peers = x.rt.node.relayed_peers();
        peers.iter().any(|p| p == y.rt.node.id())
    };
    [says(a, b), says(b, a)]
}

/// The second device's process ends (`cut`: with its network, so nobody is told) and starts again;
/// the first one, whose turn it is to dial, keeps running.
fn comes_back(tag: &str, cut: bool) {
    let Pair {
        dir,
        relay,
        mut first,
        second,
    } = coupled_at_the_relay(tag, free_port());
    if cut {
        relay.cut(&second.keys.public);
    }
    let keys = second.keys.clone();
    drop(second);
    let mut second = dev(&dir, "second", DeviceKind::Phone, Some(keys));
    at_relay(&dir, &relay, "second", 2, &mut second);
    coupled(&mut first, &mut second);
    std::fs::remove_dir_all(dir).unwrap();
}

/// The first device was told that the second one left the relay – not that their channel is over –
/// and took it for connected: it did not dial, and the second one stayed alone.
#[test]
fn a_device_that_starts_again_is_met_again_at_the_relay() {
    comes_back("ways-restart", false);
}

/// The second device's network went, so for the relay it never left: its new connection takes the
/// place of the old one. The first device sees no difference and does not dial; the second one,
/// left alone, does.
#[test]
fn a_device_whose_network_went_is_met_again_at_the_relay() {
    comes_back("ways-cut", true);
}

/// The same in the local network: the old connection of the second device ended without a word.
#[test]
fn a_device_whose_network_went_is_met_again_in_the_local_network() {
    let d = dir("ways-local");
    let (one, two) = sorted_keys();
    let mut first = dev(&d, "first", DeviceKind::Desktop, Some(one));
    let mut second = dev(&d, "second", DeviceKind::Phone, Some(two));
    pair(&mut first, &mut second);
    // longer than two devices that dial each other at once can be apart
    std::thread::sleep(Duration::from_secs(4));
    let keys = second.keys.clone();
    // its sockets stay open and nobody reads them
    std::mem::forget(second);
    let mut second = dev(&d, "second", DeviceKind::Phone, Some(keys));
    second.net.connect(addr(&first));
    coupled(&mut first, &mut second);
    std::fs::remove_dir_all(d).unwrap();
}

/// The first device hears the second one in the local network, as its announcement says it there.
fn hears(heard: u16, second: &Dev) {
    let text = serde_json::json!({
        "mesh": ultar_mesh::wire::VERSION,
        "id": second.rt.node.id(),
        "port": second.net.port(),
    });
    let from = UdpSocket::bind("127.0.0.1:0").unwrap();
    let to = SocketAddr::from(([127, 0, 0, 1], heard));
    from.send_to(text.to_string().as_bytes(), to).unwrap();
}

#[test]
fn a_device_that_came_home_is_reached_directly_again() {
    let heard = free_port();
    let Pair {
        dir,
        relay,
        mut first,
        mut second,
    } = coupled_at_the_relay("ways-home", heard);
    hears(heard, &second);
    until(&mut [&mut first, &mut second], "directly", |d| {
        both(d) && relayed(d[0], d[1]) == [false, false]
    });
    // and it stays there, although both are at the relay still
    let end = Instant::now() + Duration::from_secs(5);
    until(&mut [&mut first, &mut second], "later", |_| {
        Instant::now() >= end
    });
    assert!(both(&[&mut first, &mut second]));
    assert_eq!(relayed(&first, &second), [false, false]);
    drop(relay);
    std::fs::remove_dir_all(dir).unwrap();
}

/// A file waits for the second person's Yes: moving the channel would end the offer.
#[test]
fn what_runs_over_the_relay_is_not_ended_by_coming_home() {
    let heard = free_port();
    let Pair {
        dir,
        relay,
        mut first,
        mut second,
    } = coupled_at_the_relay("ways-busy", heard);
    let file = dir.join("letter.txt");
    std::fs::write(&file, "from outside").unwrap();
    let to = second.rt.node.id().to_owned();
    let path = file.to_str().unwrap();
    let (outcome, effects) = first.rt.node.send_file(&to, path, Instant::now());
    assert!(
        matches!(outcome, SendOutcome::Offered { .. }),
        "{outcome:?}"
    );
    first.rt.apply(effects);
    let offer = |d: &Dev| {
        d.host.iter().find_map(|e| match e {
            Effect::Incoming(i) => Some(i.offer),
            _ => None,
        })
    };
    until(&mut [&mut first, &mut second], "asked", |d| {
        offer(d[1]).is_some()
    });
    hears(heard, &second);
    let end = Instant::now() + Duration::from_secs(2);
    until(&mut [&mut first, &mut second], "heard", |_| {
        Instant::now() >= end
    });
    assert_eq!(relayed(&first, &second), [true, true], "the way stays");
    let offer = offer(&second).unwrap();
    let (_, effects) = second.rt.node.answer(offer, true, Instant::now());
    let left = second.rt.apply(effects);
    second.host.extend(left);
    until(&mut [&mut first, &mut second], "arrived", |d| {
        d[1].host.iter().any(|e| matches!(e, Effect::Open { .. }))
    });
    drop(relay);
    std::fs::remove_dir_all(dir).unwrap();
}

/// The relay ends a connection it hears nothing from for 90 s: a device nobody writes to was signed
/// out and in again all the time, and each time every question that waited over it was lost.
#[test]
fn a_quiet_device_tells_the_relay_that_it_is_still_there() {
    let d = dir("ways-quiet");
    let relay = start(vec![device_key(1)]);
    let mut device = dev(&d, "quiet", DeviceKind::Phone, None);
    at_relay(&d, &relay, "quiet", 1, &mut device);
    let began = Instant::now();
    while relay.pings.load(Ordering::SeqCst) == 0 {
        assert!(began.elapsed() < Duration::from_secs(60), "no word");
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(relay.logins.load(Ordering::SeqCst), 1);
    std::fs::remove_dir_all(d).unwrap();
}
