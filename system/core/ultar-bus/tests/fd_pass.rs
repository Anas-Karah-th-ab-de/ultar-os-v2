//! Open descriptors over the bus, end to end through a real broker: the
//! receiver reads the file, nobody passes one without the right, and the
//! upper bound holds.

mod common;

use common::files::{bus, is_cloexec, read_all, temp_file};
use common::{client, open_broker, RawPeer, WAIT};
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};
use std::thread;
use ultar_bus::wire::{Envelope, Kind, MAX_FDS};
use ultar_bus::{encode, BusError, ErrorCode};

fn denied<T: std::fmt::Debug>(outcome: Result<T, BusError>) -> bool {
    matches!(outcome, Err(BusError::Remote(ErrorCode::PermissionDenied)))
}

#[test]
fn a_file_reaches_the_service_and_one_comes_back() {
    let bus = bus("fd-there-and-back");
    // the owner opens the file, the service reads it through the descriptor
    let file = temp_file("only the app can open this");
    let (text, back): (String, Vec<OwnedFd>) = bus
        .phone
        .request_with_fds("files", "import", &(), &[file.as_fd()], WAIT)
        .unwrap();
    assert_eq!(text, "only the app can open this");
    assert!(back.is_empty());
    // the service opens a file and hands it to the caller
    let ((), mut back): ((), Vec<OwnedFd>) = bus
        .thirdparty
        .request_with_fds("files", "open", &"picked by the person", &[], WAIT)
        .unwrap();
    assert_eq!(back.len(), 1);
    let fd = back.remove(0);
    assert!(is_cloexec(&fd));
    assert_eq!(read_all(fd), "picked by the person");
    // calls without descriptors work as ever, and an answer's descriptors
    // that the caller does not ask for are simply closed
    let none: u32 = bus.phone.request("files", "count", &(), WAIT).unwrap();
    assert_eq!(none, 0);
    bus.phone
        .request::<_, ()>("files", "open", &"unused", WAIT)
        .unwrap();
}

#[test]
fn without_the_right_no_descriptor_passes() {
    let bus = bus("fd-denied");
    let file = temp_file("secret");
    let fd = [file.as_fd()];
    // the right to call is not the right to hand a descriptor over
    let call = (bus.thirdparty).request_with_fds::<_, String>("files", "import", &(), &fd, WAIT);
    assert!(denied(call));
    // the grant names the call: `files.import` does not cover `files.count`
    let call = (bus.phone).request_with_fds::<_, u32>("files", "count", &(), &fd, WAIT);
    assert!(denied(call));
    // a service may hand descriptors back only where its rule says so
    let call = (bus.phone).request_with_fds::<_, ()>("files", "leak", &"text", &[], WAIT);
    assert!(denied(call));
    // nobody offers the service: the descriptor goes nowhere
    let call = (bus.phone).request_with_fds::<_, ()>("ghost", "take", &(), &fd, WAIT);
    assert!(matches!(
        call,
        Err(BusError::Remote(ErrorCode::UnknownService))
    ));
    // the refused callers are still connected and may call without descriptors
    let none: u32 = (bus.thirdparty)
        .request("files", "count", &(), WAIT)
        .unwrap();
    assert_eq!(none, 0);
    assert!(bus.broker.stats().connections >= 3);
}

#[test]
fn the_client_refuses_more_than_the_limit() {
    let bus = bus("fd-limit-client");
    let file = temp_file("x");
    let most = [file.as_fd(); MAX_FDS];
    let too_many = [file.as_fd(); MAX_FDS + 1];
    let call = (bus.phone).request_with_fds::<_, String>("files", "import", &(), &too_many, WAIT);
    assert!(matches!(call, Err(BusError::TooManyDescriptors)));
    // exactly the limit is fine
    let (text, _): (String, Vec<OwnedFd>) = bus
        .phone
        .request_with_fds("files", "import", &(), &most, WAIT)
        .unwrap();
    assert_eq!(text, "x");
}

/// A request to `files.import` announcing `announced` descriptors.
fn raw_request(announced: usize) -> Vec<u8> {
    let mut request = Envelope::new(Kind::Request, 7)
        .with_target("files")
        .with_payload(0, encode(&()).unwrap());
    request.method = "import".into();
    request.set_fd_count(announced);
    request.to_frame(u32::MAX).unwrap()
}

/// Sends `frame` with `fds` attached and returns why the broker hung up.
fn hung_up_for(path: &std::path::Path, frame: &[u8], fds: &[BorrowedFd<'_>]) -> ErrorCode {
    let mut peer = RawPeer::connect(path);
    let sent = ultar_sys::fdpass::send_with_fds(peer.stream.as_fd(), frame, fds).unwrap();
    assert_eq!(sent, frame.len());
    let last = peer.recv().unwrap();
    assert_eq!((last.kind, last.id), (Kind::Error, 0));
    assert!(matches!(peer.recv(), Err(BusError::Closed)));
    last.error_code()
}

#[test]
fn the_broker_enforces_the_limit_and_the_announcement() {
    // everybody may do everything here: only the bounds can refuse
    let (_broker, path) = open_broker("fd-limit-broker");
    let file = temp_file("x");
    let fd = file.as_fd();
    assert_eq!(
        hung_up_for(&path, &raw_request(5), &[fd; 5]),
        ErrorCode::LimitExceeded
    );
    // announced and attached numbers must agree, in both directions
    assert_eq!(
        hung_up_for(&path, &raw_request(1), &[]),
        ErrorCode::Malformed
    );
    assert_eq!(
        hung_up_for(&path, &raw_request(0), &[fd]),
        ErrorCode::Malformed
    );
    // descriptors travel with calls and answers only, never with events
    let mut event = Envelope::new(Kind::Event, 0).with_target("files.changed");
    event.set_fd_count(1);
    let event = event.to_frame(u32::MAX).unwrap();
    assert_eq!(
        hung_up_for(&path, &event, &[fd]),
        ErrorCode::ProtocolViolation
    );
}

#[test]
fn a_peer_that_reads_plainly_still_gets_the_frame() {
    let (_broker, path) = open_broker("fd-plain-reader");
    // a service as programs built before descriptors existed read the
    // socket: plain reads, which drop what travels beside the bytes
    let mut old = RawPeer::connect(&path);
    old.send(&Envelope::new(Kind::Register, 1).with_target("files"));
    assert_eq!(old.recv().unwrap().kind, Kind::Response);
    let app = client(&path, "app");
    let caller = thread::spawn(move || {
        let file = temp_file("dropped on the way");
        app.request_with_fds::<_, u32>("files", "import", &(), &[file.as_fd()], WAIT)
    });
    let request = old.recv().unwrap();
    assert_eq!((request.kind, request.fd_count()), (Kind::Request, 1));
    let answer = Envelope::new(Kind::Response, request.id).with_payload(0, encode(&9u32).unwrap());
    old.send(&answer);
    let (reply, back) = caller.join().unwrap().unwrap();
    assert_eq!((reply, back.len()), (9, 0));
    // and the frames after it arrive intact
    old.send(&Envelope::new(Kind::Unregister, 2).with_target("files"));
    let ack = old.recv().unwrap();
    assert_eq!((ack.kind, ack.id), (Kind::Response, 2));
}
