//! Flow tests of the socket side with real sockets (the kernel's word about the peer), a
//! scripted camera and a clock of their own: allowed, not allowed, taken back, in use, no
//! camera, and the camera being off unless somebody allowed watches.

use super::*;
use crate::proto::Item;
use crate::source::Fault;
use std::path::PathBuf;

const STEP: Duration = Duration::from_millis(5);
const APP: &str = "foreign.apk-scan";

/// The user id the tests run as, as the kernel reports it for a socket.
fn my_uid() -> u32 {
    let (a, _b) = UnixStream::pair().unwrap();
    peer_credentials(&a).unwrap().uid
}

fn jpeg(n: u8) -> Vec<u8> {
    vec![0xFF, 0xD8, 0xFF, 0xC4, 0x00, 0x03, n, 0xFF, 0xD9]
}

/// The camera as the tests script it.
#[derive(Default)]
struct Script {
    /// What opening answers (`None`: a camera).
    fault: Option<Fault>,
    /// The pictures still to come.
    waiting: Vec<Vec<u8>>,
    /// The camera left.
    gone: bool,
    /// Sizes it was opened with, and how many are open right now.
    opened: Vec<Mode>,
    open: usize,
    /// Which camera was opened, one after the other.
    which: Vec<u8>,
    /// This camera answers opening with a fault.
    broken: Option<u8>,
    /// How many cameras the device has.
    cameras: u8,
}

struct Scripted(Arc<Mutex<Script>>);

impl Source for Scripted {
    fn take(&mut self) -> Taken {
        let mut s = self.0.lock().unwrap();
        if s.gone {
            Taken::Gone
        } else if s.waiting.is_empty() {
            Taken::Nothing
        } else {
            Taken::Picture(s.waiting.remove(0))
        }
    }
}

impl Drop for Scripted {
    fn drop(&mut self) {
        self.0.lock().unwrap().open -= 1;
    }
}

struct Rig {
    eng: Engine,
    shared: Arc<Shared>,
    script: Arc<Mutex<Script>>,
    dir: PathBuf,
    now: Instant,
    events: Vec<Event>,
}

impl Rig {
    fn new(tag: &str) -> Rig {
        let dir = std::env::temp_dir().join(format!("camerad-eng-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let script: Arc<Mutex<Script>> = Arc::default();
        let of_opener = script.clone();
        let opener: Opener = Box::new(move |mode, which| {
            let mut s = of_opener.lock().unwrap();
            let broken = (s.broken == Some(which)).then_some(Fault::Failed);
            if let Some(fault) = s.fault.or(broken) {
                return Err(fault);
            }
            // the node has one opener
            assert_eq!(s.open, 0, "opened twice");
            s.open += 1;
            s.opened.push(mode);
            s.which.push(which);
            Ok(Box::new(Scripted(of_opener.clone())) as Box<dyn Source>)
        });
        let shared = Arc::new(Shared::default());
        let of_count = script.clone();
        let eng = Engine::new(&dir.join(proto::SOCKET), opener, shared.clone())
            .unwrap()
            .counting(Box::new(move || of_count.lock().unwrap().cameras));
        Rig {
            eng,
            shared,
            script,
            dir,
            now: Instant::now(),
            events: Vec::new(),
        }
    }

    fn step(&mut self) {
        self.now += STEP;
        self.eng.step(self.now);
        self.events.extend(self.eng.drain_events());
    }

    fn steps(&mut self, n: usize) {
        for _ in 0..n {
            self.step();
        }
    }

    /// The bus side answers every question so far: the tests' user is `apps`.
    fn list(&mut self, allowed: bool) {
        let list = allowed.then(|| (my_uid(), APP.to_owned()));
        self.shared
            .answer(list.into_iter().collect(), self.shared.asked());
    }

    /// A connection that said hello (not answered yet).
    fn hello(&mut self, ask: impl Into<Ask>) -> UnixStream {
        let mut sock = UnixStream::connect(self.dir.join(proto::SOCKET)).unwrap();
        sock.write_all(&proto::hello(ask)).unwrap();
        sock.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        self.steps(2);
        sock
    }

    /// A connection of an app the list names (or not): hello, list, answer.
    fn connect(&mut self, ask: impl Into<Ask>, allowed: bool) -> (UnixStream, Status) {
        let mut sock = self.hello(ask);
        self.list(allowed);
        self.steps(2);
        let answer = answer(&mut sock);
        (sock, answer.status)
    }

    fn picture(&mut self, n: u8) {
        self.script.lock().unwrap().waiting.push(jpeg(n));
        self.steps(2);
    }

    fn open(&self) -> usize {
        self.script.lock().unwrap().open
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// The service's answer on `sock`.
fn answer(sock: &mut UnixStream) -> proto::Answer {
    let mut head = [0u8; HEAD];
    sock.read_exact(&mut head).unwrap();
    proto::parse_answer(&head).unwrap()
}

/// Whether the service closed `sock` without another byte.
fn closed(sock: &mut UnixStream) -> bool {
    let mut byte = [0u8; 1];
    matches!(sock.read(&mut byte), Ok(0))
}

#[test]
fn an_allowed_app_gets_the_pictures_of_the_camera() {
    let mut r = Rig::new("allowed");
    assert!(!r.eng.camera_open(), "off until somebody allowed watches");
    let (mut sock, status) = r.connect(Mode::Small, true);
    assert_eq!(status, Status::Ok);
    assert!(r.eng.camera_open());
    assert_eq!(r.script.lock().unwrap().opened, vec![Mode::Small]);
    for n in 1..=3 {
        r.picture(n);
        assert_eq!(proto::next(&mut sock).unwrap(), Item::Picture(jpeg(n)));
    }
    let started = Event::Started {
        app: APP.into(),
        mode: Mode::Small,
        camera: 0,
    };
    assert_eq!(r.events, vec![started]);
    assert_eq!(r.shared.conns(), 1);
    // the app closes: the camera is off again
    drop(sock);
    r.steps(2);
    assert!(!r.eng.camera_open());
    assert_eq!(r.open(), 0);
    assert_eq!(r.shared.conns(), 0);
    let ended = Event::Ended {
        app: APP.into(),
        why: Status::Ok,
    };
    assert_eq!(r.events.last(), Some(&ended));
}

#[test]
fn an_app_the_person_did_not_allow_gets_nothing_and_the_camera_stays_off() {
    let mut r = Rig::new("refused");
    let (mut sock, status) = r.connect(Mode::Small, false);
    assert_eq!(status, Status::Denied);
    assert!(closed(&mut sock));
    assert!(!r.eng.camera_open());
    assert!(r.script.lock().unwrap().opened.is_empty(), "never opened");
    let refused = Event::Refused {
        uid: my_uid(),
        why: Status::Denied,
    };
    assert_eq!(r.events, vec![refused]);
    // a picture that waits in the camera reaches nobody
    r.picture(1);
    assert_eq!(r.shared.conns(), 0);
}

#[test]
fn nothing_is_decided_on_an_old_list() {
    let mut r = Rig::new("fresh");
    // allowed a while ago – and taken back since, which this side has not heard yet
    r.list(true);
    let mut sock = r.hello(Mode::Small);
    r.steps(20);
    assert!(r.shared.waiting(), "a fresh list is asked for");
    assert!(!r.eng.camera_open(), "nothing before the answer");
    r.list(false);
    r.steps(2);
    assert_eq!(answer(&mut sock).status, Status::Denied);
    assert!(r.script.lock().unwrap().opened.is_empty());
}

#[test]
fn no_answer_about_who_is_allowed_is_nobody() {
    let mut r = Rig::new("silent");
    r.list(true);
    // the bus side says that nobody answered
    let mut sock = r.hello(Mode::Small);
    r.shared.no_answer(r.shared.asked());
    r.steps(2);
    assert_eq!(answer(&mut sock).status, Status::Denied);
    // the bus side says nothing at all: refused when the wait is over
    let mut sock = r.hello(Mode::Small);
    r.now += LIST_WAIT;
    r.steps(2);
    assert_eq!(answer(&mut sock).status, Status::Denied);
    assert!(r.script.lock().unwrap().opened.is_empty());
}

#[test]
fn taking_the_camera_back_ends_a_running_stream() {
    let mut r = Rig::new("revoked");
    let (mut sock, status) = r.connect(Mode::Full, true);
    assert_eq!(status, Status::Ok);
    r.picture(1);
    assert_eq!(proto::next(&mut sock).unwrap(), Item::Picture(jpeg(1)));
    // the person takes it back in the settings
    r.list(false);
    r.script.lock().unwrap().waiting.push(jpeg(2));
    r.steps(2);
    assert_eq!(proto::next(&mut sock).unwrap(), Item::End(Status::Denied));
    assert!(closed(&mut sock), "and not one more picture");
    assert!(!r.eng.camera_open());
    assert_eq!(r.open(), 0);
    let ended = Event::Ended {
        app: APP.into(),
        why: Status::Denied,
    };
    assert_eq!(r.events.last(), Some(&ended));
    // the list being forgotten (no answer for too long) ends a stream the same way
    let (mut sock, _) = r.connect(Mode::Small, true);
    r.shared.forget();
    r.steps(2);
    assert_eq!(proto::next(&mut sock).unwrap(), Item::End(Status::Denied));
}

#[test]
fn a_camera_somebody_else_holds_is_in_use() {
    let mut r = Rig::new("busy");
    // the camera app or a video call holds the node
    r.script.lock().unwrap().fault = Some(Fault::Busy);
    let (mut sock, status) = r.connect(Mode::Small, true);
    assert_eq!(status, Status::Busy);
    assert!(closed(&mut sock));
    assert!(!r.eng.camera_open());
    // they let go: the next try gets it
    r.script.lock().unwrap().fault = None;
    let (mut first, status) = r.connect(Mode::Small, true);
    assert_eq!(status, Status::Ok);
    // a second reader of the same size shares the camera, another size finds it in use
    let (mut second, status) = r.connect(Mode::Small, true);
    assert_eq!(status, Status::Ok);
    r.picture(7);
    assert_eq!(proto::next(&mut first).unwrap(), Item::Picture(jpeg(7)));
    assert_eq!(proto::next(&mut second).unwrap(), Item::Picture(jpeg(7)));
    drop(second);
    r.steps(2);
    let (_, status) = r.connect(Mode::Full, true);
    assert_eq!(status, Status::Busy);
    assert_eq!(r.script.lock().unwrap().opened, vec![Mode::Small]);
    assert!(r.eng.camera_open(), "the first reader keeps it");
}

#[test]
fn an_app_that_closes_its_preview_gets_the_full_picture_at_once() {
    let mut r = Rig::new("handover");
    let (small, status) = r.connect(Mode::Small, true);
    assert_eq!(status, Status::Ok);
    // the photo: the preview is closed and the full picture asked for in the same moment
    let mut full = UnixStream::connect(r.dir.join(proto::SOCKET)).unwrap();
    full.write_all(&proto::hello(Mode::Full)).unwrap();
    full.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
    r.steps(2);
    r.list(true);
    drop(small);
    r.step();
    assert_eq!(answer(&mut full).status, Status::Ok);
    assert_eq!(
        r.script.lock().unwrap().opened,
        vec![Mode::Small, Mode::Full],
        "closed and opened again in the other size"
    );
    assert_eq!(r.open(), 1);
}

#[test]
fn a_device_without_a_camera_says_so() {
    let mut r = Rig::new("none");
    r.script.lock().unwrap().fault = Some(Fault::Missing);
    let (_, status) = r.connect(Mode::Small, true);
    assert_eq!(status, Status::NoCamera);
    r.script.lock().unwrap().fault = Some(Fault::Failed);
    let (_, status) = r.connect(Mode::Small, true);
    assert_eq!(status, Status::Failed);
    // the camera is pulled out while an app watches
    r.script.lock().unwrap().fault = None;
    let (mut sock, status) = r.connect(Mode::Small, true);
    assert_eq!(status, Status::Ok);
    r.script.lock().unwrap().gone = true;
    r.steps(2);
    assert_eq!(proto::next(&mut sock).unwrap(), Item::End(Status::NoCamera));
    assert!(!r.eng.camera_open());
    assert_eq!(r.open(), 0);
}

#[test]
fn what_is_not_the_protocol_gets_no_answer() {
    let mut r = Rig::new("strict");
    r.list(true);
    // not a hello
    let mut sock = UnixStream::connect(r.dir.join(proto::SOCKET)).unwrap();
    sock.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
    sock.write_all(b"GET / HT").unwrap();
    r.steps(2);
    assert!(closed(&mut sock));
    // no hello in time
    let mut sock = UnixStream::connect(r.dir.join(proto::SOCKET)).unwrap();
    sock.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
    r.steps(2);
    r.now += HELLO_WAIT;
    r.steps(2);
    assert!(closed(&mut sock));
    assert!(!r.shared.waiting(), "neither asked for the list");
    // an app that speaks after its hello is not served either
    let (mut sock, status) = r.connect(Mode::Small, true);
    assert_eq!(status, Status::Ok);
    sock.write_all(b"x").unwrap();
    r.steps(2);
    assert!(closed(&mut sock));
    assert!(!r.eng.camera_open());
}

#[test]
fn one_user_gets_two_connections_and_a_slow_reader_loses_pictures_not_parts() {
    let mut r = Rig::new("limits");
    let (mut first, a) = r.connect(Mode::Small, true);
    let (_second, b) = r.connect(Mode::Small, true);
    assert_eq!((a, b), (Status::Ok, Status::Ok));
    // a third connection of the same user is not taken
    let mut third = UnixStream::connect(r.dir.join(proto::SOCKET)).unwrap();
    third
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    r.steps(2);
    assert!(closed(&mut third));
    assert_eq!(r.shared.conns(), 2);
    // pictures far larger than the socket takes, while nobody reads: the first is on its
    // way, the others are lost for this reader
    let big = |n: u8| {
        let mut p = jpeg(n);
        p.resize(600_000, n);
        p
    };
    for n in 1..=6 {
        r.script.lock().unwrap().waiting.push(big(n));
        r.steps(2);
    }
    // now it reads: the picture that was on its way arrives whole, then the newest one
    first
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    let reader = std::thread::spawn(move || {
        let mut seen = Vec::new();
        while let Ok(Item::Picture(p)) = proto::next(&mut first) {
            assert!(p[9..].iter().all(|b| *b == p[6]), "whole");
            seen.push(p[6]);
            if p[6] == 9 {
                break;
            }
        }
        seen
    });
    for round in 0..400 {
        if round == 100 {
            r.script.lock().unwrap().waiting.push(big(9));
        }
        r.step();
        std::thread::sleep(Duration::from_millis(1));
        if reader.is_finished() {
            break;
        }
    }
    assert_eq!(reader.join().unwrap(), vec![1, 9]);
}

/// The full picture of camera `camera`, with the number of cameras.
fn camera(camera: u8) -> Ask {
    Ask {
        mode: Mode::Full,
        camera,
        count: true,
    }
}

/// A rig with two cameras whose first one is watched.
fn two_cameras(tag: &str) -> (Rig, UnixStream) {
    let mut r = Rig::new(tag);
    r.script.lock().unwrap().cameras = 2;
    let mut first = r.hello(camera(0));
    r.list(true);
    r.steps(2);
    let told = proto::Answer {
        status: Status::Ok,
        cameras: 2,
    };
    assert_eq!(answer(&mut first), told);
    (r, first)
}

#[test]
fn the_app_that_watches_alone_turns_to_another_camera() {
    let (mut r, mut first) = two_cameras("turn");
    r.picture(1);
    assert_eq!(proto::next(&mut first).unwrap(), Item::Picture(jpeg(1)));
    let (mut second, status) = r.connect(camera(1), true);
    assert_eq!(status, Status::Ok);
    r.picture(2);
    assert_eq!(proto::next(&mut second).unwrap(), Item::Picture(jpeg(2)));
    assert!(closed(&mut first), "the stream of the first camera ended");
    let s = r.script.lock().unwrap();
    assert_eq!((s.which.as_slice(), s.open), ([0, 1].as_slice(), 1));
    drop(s);
    // the new stream began before the old one ended: what the person allowed "this time" lasts
    // until the last stream of the app
    let of = |e: &Event| match e {
        Event::Started { camera, .. } => format!("started {camera}"),
        Event::Ended { why, .. } => format!("ended {}", why.word()),
        Event::Refused { .. } => "refused".to_owned(),
    };
    let seen: Vec<String> = r.events.iter().map(of).collect();
    assert_eq!(seen, ["started 0", "started 1", "ended ok"]);
}

#[test]
fn nobody_turns_the_camera_away_from_another_app() {
    let (mut r, mut first) = two_cameras("others");
    // the first reader is somebody else's app
    let other = my_uid() + 1;
    let list = vec![(my_uid(), APP.to_owned()), (other, "camera".to_owned())];
    r.shared.answer(list.clone(), r.shared.asked());
    r.eng.conns[0].uid = other;
    let mut second = r.hello(camera(1));
    r.shared.answer(list, r.shared.asked());
    r.steps(2);
    let busy = proto::Answer {
        status: Status::Busy,
        cameras: 2,
    };
    assert_eq!(answer(&mut second), busy);
    r.picture(3);
    assert_eq!(proto::next(&mut first).unwrap(), Item::Picture(jpeg(3)));
    assert_eq!(r.script.lock().unwrap().which, [0], "never opened");
}

#[test]
fn where_the_other_camera_does_not_open_the_first_goes_on() {
    let (mut r, mut first) = two_cameras("broken");
    r.script.lock().unwrap().broken = Some(1);
    let (_, status) = r.connect(camera(1), true);
    assert_eq!(status, Status::Failed);
    r.picture(4);
    assert_eq!(proto::next(&mut first).unwrap(), Item::Picture(jpeg(4)));
    assert_eq!(r.script.lock().unwrap().which, [0, 0], "opened again");
    // and when the first one is gone as well, its reader is told
    r.script.lock().unwrap().fault = Some(Fault::Missing);
    let (_, status) = r.connect(camera(1), true);
    assert_eq!(status, Status::NoCamera);
    let end = proto::next(&mut first).unwrap();
    assert_eq!(end, Item::End(Status::NoCamera));
    assert!(!r.eng.camera_open());
}

#[test]
fn who_asked_is_told_when_a_camera_comes_or_goes() {
    let (mut r, mut first) = two_cameras("count");
    let (mut silent, status) = r.connect(Mode::Full, true);
    assert_eq!(status, Status::Ok);
    for there in [1, 2] {
        r.script.lock().unwrap().cameras = there;
        r.now += COUNT_EVERY;
        r.steps(2);
        assert_eq!(proto::next(&mut first).unwrap(), Item::Cameras(there));
    }
    r.picture(5);
    assert_eq!(proto::next(&mut first).unwrap(), Item::Picture(jpeg(5)));
    let next = proto::next(&mut silent).unwrap();
    assert_eq!(next, Item::Picture(jpeg(5)), "only pictures for the other");
}
