//! No descriptor stays open by accident: after any number of transfers –
//! delivered, refused, over the limit, to nobody – broker, service and
//! callers (all in this process) have as many descriptors open as before.
//!
//! This file holds one test only, so nothing else opens or closes
//! descriptors in the process while it counts.

mod common;

use common::files::{bus, open_fds, read_all, temp_file};
use common::{eventually, RawPeer, WAIT};
use std::os::fd::{AsFd, OwnedFd};
use ultar_bus::wire::{Envelope, Kind, MAX_FDS};
use ultar_bus::{encode, BusError, ErrorCode};

/// One round of everything that can happen to a descriptor on the bus.
fn round(bus: &common::files::Bus, open_path: &std::path::Path) {
    let file = temp_file("content");
    let fd = file.as_fd();
    // delivered to the service, which reads and closes it
    let (text, _): (String, Vec<OwnedFd>) = (bus.phone)
        .request_with_fds("files", "import", &(), &[fd; MAX_FDS], WAIT)
        .unwrap();
    assert_eq!(text, "content");
    // handed back by the service: read, or not even looked at
    let ((), mut back): ((), Vec<OwnedFd>) = (bus.phone)
        .request_with_fds("files", "open", &"text", &[], WAIT)
        .unwrap();
    assert_eq!(read_all(back.remove(0)), "text");
    (bus.phone)
        .request::<_, ()>("files", "open", &"text", WAIT)
        .unwrap();
    // refused: caller without the right, service without the right, nobody there
    let refused = [
        (bus.thirdparty).request_with_fds::<_, String>("files", "import", &(), &[fd], WAIT),
        (bus.phone).request_with_fds::<_, String>("files", "count", &(), &[fd, fd], WAIT),
        (bus.phone).request_with_fds::<_, String>("files", "leak", &"text", &[], WAIT),
        (bus.phone).request_with_fds::<_, String>("ghost", "take", &(), &[fd; MAX_FDS], WAIT),
    ];
    assert!(refused.iter().all(Result::is_err));
    // over the limit: stopped in the client, and by the broker for a peer
    // that sends them anyway (its connection ends)
    let call = (bus.phone).request_with_fds::<_, String>("files", "import", &(), &[fd; 5], WAIT);
    assert!(matches!(call, Err(BusError::TooManyDescriptors)));
    let mut request = Envelope::new(Kind::Request, 1)
        .with_target("files")
        .with_payload(0, encode(&()).unwrap());
    request.method = "import".into();
    request.set_fd_count(5);
    let frame = request.to_frame(u32::MAX).unwrap();
    let mut peer = RawPeer::connect(open_path);
    ultar_sys::fdpass::send_with_fds(peer.stream.as_fd(), &frame, &[fd; 5]).unwrap();
    assert_eq!(peer.recv().unwrap().error_code(), ErrorCode::LimitExceeded);
}

#[test]
fn no_descriptor_is_left_open() {
    let bus = bus("fd-leak");
    let (_open, open_path) = common::open_broker("fd-leak-open");
    // once before counting: threads and buffers that are created lazily
    round(&bus, &open_path);
    eventually("the first round to settle", || {
        let seen = open_fds();
        std::thread::sleep(common::QUIET);
        seen == open_fds()
    });
    let before = open_fds();
    for _ in 0..50 {
        round(&bus, &open_path);
    }
    // the broker closes its copies after it has passed them on, and ends
    // the connection of the peer that broke the limit, a moment later
    eventually("all descriptors to be closed again", || {
        open_fds() == before
    });
    assert_eq!(bus.broker.stats().connections, 3);
}
