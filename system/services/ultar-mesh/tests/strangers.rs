//! What anybody in the local network can do whom this device is not paired with: ask to be paired –
//! and nothing that takes the mesh from the devices of the person.
mod common;
use common::net::{addr, dev, dir, pair, paired, until, Dev};
use std::io::{ErrorKind, Read};
use std::net::TcpStream;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use ultar_bus::messages::mesh::DeviceKind;
use ultar_mesh::net::{Net, NetEvent};
use ultar_mesh::room::ROOM;
use ultar_mesh::secure::{self, Channel, Keys};
use ultar_mesh::ways::{QUIET, STRANGERS, STRANGE_FRAMES};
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

/// The service is busy for a while: what a stranger sends meanwhile waits at its end, not here.
#[test]
fn a_flood_does_not_wait_in_memory() {
    let d = dir("strangers-flood");
    let own = dev(&d, "own", DeviceKind::Desktop, None);
    let loud = stranger(&own);
    let text = "x".repeat(50_000);
    let most = ROOM / text.len() + 1;
    let clip = Frame::Clip { seq: 1, text };
    assert!(loud.sender.send(&clip), "it fits a frame");
    let sends = std::thread::spawn(move || (0..2 * most).all(|_| loud.sender.send(&clip)));
    let mut held = Vec::new();
    while let Ok(event) = own.rx.recv_timeout(Duration::from_secs(1)) {
        held.push(event);
    }
    assert!((2..=most).contains(&held.len()), "{} wait", held.len());
    // as soon as they are done with, others come
    drop(held);
    let next = own.rx.recv_timeout(Duration::from_secs(5));
    assert!(next.is_ok(), "nothing follows");
    // the end of the service holds nobody up
    drop((next, own));
    let _ = sends.join().unwrap();
    std::fs::remove_dir_all(d).unwrap();
}

/// Ultar's own kernel asks nobody whether he is there still, whatever `notice_loss` wishes: only
/// something that was sent and stays unanswered ends the channel of a device that went without a
/// word. Without that a phone that left the house was not looked for at the relay.
#[test]
fn a_word_goes_over_a_quiet_channel() {
    let d = dir("strangers-word");
    let mut own = dev(&d, "own", DeviceKind::Desktop, None);
    own.rt.tick(Instant::now());
    let (tx, heard) = mpsc::channel();
    let bind = "127.0.0.1:0".parse().unwrap();
    let other = Net::start(Keys::generate().unwrap(), bind, None, tx).unwrap();
    other.connect(addr(&own));
    until(&mut [&mut own], "it is here", |d| strangers(d[0]) == 1);
    let now = Instant::now();
    let word = |time: Duration| {
        let end = Instant::now() + time;
        let left = || end.saturating_duration_since(Instant::now());
        std::iter::from_fn(|| heard.recv_timeout(left()).ok()).any(|event| {
            let frame = match event {
                NetEvent::Frame { frame, .. } => frame,
                _ => return false,
            };
            matches!(frame, Frame::JobAlive { id } if id.is_empty())
        })
    };
    let (soon, late) = (Duration::from_millis(300), Duration::from_secs(5));
    assert!(!word(soon), "nothing yet");
    own.rt.tick(now + QUIET);
    assert!(word(late), "no word after {QUIET:?}");
    own.rt.tick(now + QUIET + Duration::from_secs(1));
    assert!(!word(soon), "not all the time");
    own.rt.tick(now + 2 * QUIET);
    assert!(word(late), "no second word");
    // nobody answers it, and it changes nothing here either
    assert_eq!(strangers(&own), 1);
    std::fs::remove_dir_all(d).unwrap();
}
