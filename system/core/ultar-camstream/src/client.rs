//! A reader of the camera service's stream: connects, says hello, and keeps the newest
//! picture on a thread of its own, so the reader's loop takes it without waiting and never
//! sees an old one. One copy per picture (socket to buffer); the buffer is handed over, not
//! copied again.

use crate::proto::{self, Answer, Ask, Item, Status};
use std::io;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;

/// How long the service may take to answer the hello.
pub const ANSWER_WAIT: Duration = Duration::from_secs(6);

/// What the reader thread leaves for the taker.
#[derive(Default)]
struct Slot {
    /// The newest picture not taken yet.
    newest: Option<Vec<u8>>,
    /// How many cameras there are, as last told (0: not asked for).
    cameras: u8,
    /// The stream ended (`Ok`: the connection went away).
    ended: Option<Status>,
}

#[derive(Default)]
struct Shared {
    slot: Mutex<Slot>,
    ready: Condvar,
}

impl Shared {
    fn slot(&self) -> std::sync::MutexGuard<'_, Slot> {
        self.slot.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A running stream. Dropping it closes the connection (the service stops the camera when
/// nobody else watches).
pub struct Stream {
    shared: Arc<Shared>,
    sock: UnixStream,
}

impl Stream {
    /// Connects to the service's socket `path` and asks for pictures: a size (`Mode`: of the
    /// first camera) or an [`Ask`]. The answer is the service's: `Err(status)` when it refused
    /// (not allowed, in use, no camera).
    pub fn open(path: &Path, ask: impl Into<Ask>) -> Result<Stream, Status> {
        Stream::choose(path, ask).map_err(|refused| refused.status)
    }

    /// Like [`Stream::open`]; a refusal tells how many cameras there are too (when asked for).
    pub fn choose(path: &Path, ask: impl Into<Ask>) -> Result<Stream, Answer> {
        let failed = Answer {
            status: Status::Failed,
            cameras: 0,
        };
        let mut sock = UnixStream::connect(path).map_err(|_| failed)?;
        let _ = sock.set_read_timeout(Some(ANSWER_WAIT));
        let answer = proto::greet(&mut sock, ask).map_err(|_| failed)?;
        if answer.status != Status::Ok {
            return Err(answer);
        }
        let _ = sock.set_read_timeout(None);
        let reader = sock.try_clone().map_err(|_| failed)?;
        let shared = Arc::new(Shared::default());
        shared.slot().cameras = answer.cameras;
        let feed = shared.clone();
        std::thread::Builder::new()
            .name("camstream".into())
            .spawn(move || read_all(reader, &feed))
            .map_err(|_| failed)?;
        Ok(Stream { shared, sock })
    }

    /// How many cameras there are now (0: not asked for).
    pub fn cameras(&self) -> u8 {
        self.shared.slot().cameras
    }

    /// The newest picture since the last call (a complete JPEG), without waiting.
    pub fn take(&self) -> Option<Vec<u8>> {
        self.shared.slot().newest.take()
    }

    /// Waits up to `wait` for a picture.
    pub fn wait(&self, wait: Duration) -> Option<Vec<u8>> {
        let slot = self.shared.slot();
        let (mut slot, _) = self
            .shared
            .ready
            .wait_timeout_while(slot, wait, |s| s.newest.is_none() && s.ended.is_none())
            .unwrap_or_else(PoisonError::into_inner);
        slot.newest.take()
    }

    /// Why the stream ended, once it did (`Ok`: the connection went away).
    pub fn ended(&self) -> Option<Status> {
        self.shared.slot().ended
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        let _ = self.sock.shutdown(std::net::Shutdown::Both);
    }
}

fn read_all(mut sock: UnixStream, shared: &Shared) {
    let ended = loop {
        match proto::next(&mut sock) {
            Ok(Item::Picture(p)) => {
                // the newest replaces one not taken yet: a slow reader loses pictures, never
                // gets an old one
                shared.slot().newest = Some(p);
                shared.ready.notify_all();
            }
            Ok(Item::Cameras(n)) => shared.slot().cameras = n,
            Ok(Item::End(status)) => break status,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => break Status::Ok,
        }
    };
    shared.slot().ended = Some(ended);
    shared.ready.notify_all();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::proto::Mode;
    use std::io::{Read, Write};
    use std::os::unix::net::UnixListener;

    fn socket(tag: &str) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("camstream-{tag}-{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&p);
        p
    }

    #[test]
    fn the_newest_picture_is_kept_and_the_end_is_told() {
        let path = socket("newest");
        let listener = UnixListener::bind(&path).unwrap();
        let server = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut hello = [0u8; proto::HEAD];
            s.read_exact(&mut hello).unwrap();
            assert_eq!(proto::parse_hello(&hello), Some(Mode::Full.into()));
            s.write_all(&proto::answer(Status::Ok, 0)).unwrap();
            for p in [b"one".as_slice(), b"two"] {
                s.write_all(&proto::frame_head(p.len()).unwrap()).unwrap();
                s.write_all(p).unwrap();
            }
            s.write_all(&proto::end(Status::Denied)).unwrap();
        });
        let stream = Stream::open(&path, Mode::Full).unwrap();
        server.join().unwrap();
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(stream.take(), Some(b"two".to_vec()), "the newest");
        assert_eq!(stream.take(), None);
        assert_eq!(stream.ended(), Some(Status::Denied));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn a_refusal_is_the_services_word() {
        let path = socket("refused");
        let listener = UnixListener::bind(&path).unwrap();
        let server = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut hello = [0u8; proto::HEAD];
            s.read_exact(&mut hello).unwrap();
            s.write_all(&proto::answer(Status::Busy, 0)).unwrap();
        });
        assert_eq!(Stream::open(&path, Mode::Small).err(), Some(Status::Busy));
        server.join().unwrap();
        assert_eq!(
            Stream::open(Path::new("/nonexistent/camera.sock"), Mode::Small).err(),
            Some(Status::Failed)
        );
        let _ = std::fs::remove_file(path);
    }
    /// A reader that asks for the second camera is told how many there are: with the answer,
    /// while the stream runs (one was plugged in or out) and with a refusal.
    #[test]
    fn the_number_of_cameras_is_told_and_followed() {
        let path = socket("count");
        let listener = UnixListener::bind(&path).unwrap();
        let second = Ask {
            mode: Mode::Full,
            camera: 1,
            count: true,
        };
        let server = std::thread::spawn(move || {
            let greeted = |answer: [u8; proto::HEAD]| {
                let (mut s, _) = listener.accept().unwrap();
                let mut hello = [0u8; proto::HEAD];
                s.read_exact(&mut hello).unwrap();
                s.write_all(&answer).unwrap();
                (s, proto::parse_hello(&hello))
            };
            let (mut s, asked) = greeted(proto::answer(Status::Ok, 2));
            assert_eq!(asked, Some(second));
            s.write_all(&proto::cameras(3)).unwrap();
            s.write_all(&proto::frame_head(1).unwrap()).unwrap();
            s.write_all(b"p").unwrap();
            let refused = greeted(proto::answer(Status::NoCamera, 1));
            drop((s, refused));
        });
        let stream = Stream::open(&path, second).unwrap();
        assert!(stream.cameras() >= 2, "with the answer");
        assert_eq!(stream.wait(Duration::from_secs(5)), Some(b"p".to_vec()));
        assert_eq!(stream.cameras(), 3, "told before the picture");
        let none = Answer {
            status: Status::NoCamera,
            cameras: 1,
        };
        assert_eq!(Stream::choose(&path, second).err(), Some(none));
        server.join().unwrap();
        let _ = std::fs::remove_file(path);
    }
}
