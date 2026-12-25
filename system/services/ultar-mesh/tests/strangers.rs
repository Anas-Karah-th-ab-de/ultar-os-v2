//! What anybody in the local network can do whom this device is not paired with: ask to be paired –
//! and nothing that takes the mesh from the devices of the person.
mod common;
use common::net::{addr, dev, dir, pair, paired, until, Dev};
use std::io::{ErrorKind, Read};
use std::net::TcpStream;
use std::time::{Duration, Instant};
use ultar_bus::messages::mesh::DeviceKind;
use ultar_mesh::secure::{self, Channel, Keys};
use ultar_mesh::ways::{STRANGERS, STRANGE_FRAMES};
use ultar_mesh::wire::Frame;

/// A device nobody knows, with a channel to `own`.
fn stranger(own: &Dev) -> Channel {
    let keys = Keys::generate().unwrap();
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        let stream = TcpStream::connect(addr(own)).unwrap();
        match secure::open(stream, &keys, true) {
            Ok(channel) => return channel,
            // (no place right now: a device tries again)
            Err(e) => assert!(Instant::now() < end, "{e:?}"),
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// How many devices have a channel to `own` that it is not paired with.
fn strangers(own: &Dev) -> usize {
    let peers = own.rt.node.state().peers;
    peers.iter().filter(|p| p.reachable && !p.paired).count()
}

fn a_moment(own: &mut Dev) {
    let end = Instant::now() + Duration::from_millis(500);
    until(&mut [own], "a moment", |_| Instant::now() >= end);
}

/// The other end holds the connection; one that was turned away reads its end.
fn waits(mut stream: &TcpStream) -> bool {
    let time = Some(Duration::from_millis(20));
    stream.set_read_timeout(time).unwrap();
    let read = stream.read(&mut [0u8; 1]).map_err(|e| e.kind());
    matches!(read, Err(ErrorKind::WouldBlock | ErrorKind::TimedOut))
}

#[test]
fn connections_that_say_nothing_take_few_places() {
    let d = dir("strangers-silent");
    let mut own = dev(&d, "own", DeviceKind::Desktop, None);
    let connect = |_| TcpStream::connect(addr(&own)).unwrap();
    let silent: Vec<TcpStream> = (0..40).map(connect).collect();
    std::thread::sleep(Duration::from_millis(500));
    let held = silent.iter().filter(|s| waits(s)).count();
    assert!((1..=4).contains(&held), "{held} of 40 hold a thread each");
    // they go, and a device has its place
    drop(silent);
    let mut phone = dev(&d, "phone", DeviceKind::Phone, None);
    pair(&mut phone, &mut own);
    std::fs::remove_dir_all(d).unwrap();
}

#[test]
fn many_strangers_leave_room_for_the_devices_of_the_person() {
    let d = dir("strangers-many");
    let mut own = dev(&d, "own", DeviceKind::Desktop, None);
    let mut phone = dev(&d, "phone", DeviceKind::Phone, None);
    pair(&mut phone, &mut own);
    let keys = phone.keys.clone();
    drop(phone);
    let _here: Vec<Channel> = (0..STRANGERS + 8).map(|_| stranger(&own)).collect();
    until(&mut [&mut own], "they are here", |d| {
        strangers(d[0]) >= STRANGERS
    });
    a_moment(&mut own);
    assert_eq!(strangers(&own), STRANGERS);
    let mut phone = dev(&d, "phone", DeviceKind::Phone, Some(keys));
    phone.net.connect(addr(&own));
    until(&mut [&mut phone, &mut own], "the phone is back", |d| {
        paired(d[0], d[1]) && paired(d[1], d[0])
    });
    std::fs::remove_dir_all(d).unwrap();
}

/// Every try at a code is answered. Who asks without end and never reads the answers held up the
/// one thread that serves every device.
#[test]
fn a_stranger_that_asks_without_end_is_cut_off() {
    let d = dir("strangers-loud");
    let mut own = dev(&d, "own", DeviceKind::Desktop, None);
    let mut loud = stranger(&own);
    until(&mut [&mut own], "it is here", |d| strangers(d[0]) == 1);
    for _ in 0..4 * STRANGE_FRAMES {
        let msg = String::new();
        // (it fails once the channel is over)
        let _ = loud.sender.send(&Frame::PairStart { msg });
    }
    until(&mut [&mut own], "cut off", |d| strangers(d[0]) == 0);
    let mut answers = 0;
    while let Some(frame) = loud.receiver.receive() {
        answers += u32::from(frame == Frame::PairRefused);
    }
    assert!((1..=STRANGE_FRAMES).contains(&answers), "{answers}");
    std::fs::remove_dir_all(d).unwrap();
}
