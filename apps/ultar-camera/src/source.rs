//! Where the pictures come from: the camera service `ultar-camerad`, the one holder of the
//! camera (UI plan §3.3, S23). The launcher names its socket in `ULTAR_CAMERA` for an app
//! that declares the camera; the service decides whether this app may have pictures and
//! shows the green mark while it does. The app never opens the camera node itself (it has
//! no right to) – one way in, the rights in one place.
//!
//! The pictures arrive on a reader thread (`ultar-camstream`); [`Source::take`] hands over
//! the newest one without waiting and without copying it again.

use std::path::{Path, PathBuf};
use ultar_camstream::client::Stream;
use ultar_camstream::proto::{Ask, Mode, Status};

/// Names the camera service's socket for this start (set by the launcher for an app that
/// declares the camera).
pub const NODE_ENV: &str = "ULTAR_CAMERA";

/// Why there is no picture.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fault {
    /// No camera is connected.
    Missing,
    /// Another program uses the camera.
    Busy,
    /// The app may not use the camera.
    Denied,
    /// The camera does not answer.
    Broken,
}

impl Fault {
    /// What the service's answer means for the app.
    pub const fn of(status: Status) -> Fault {
        match status {
            Status::Denied => Fault::Denied,
            Status::Busy => Fault::Busy,
            Status::NoCamera => Fault::Missing,
            Status::Ok | Status::Failed => Fault::Broken,
        }
    }
}

/// A camera: the newest picture as a complete JPEG, if one came since the last call.
pub trait Source {
    /// The next picture waiting, `None` when there is none right now.
    fn take(&mut self) -> Option<Vec<u8>>;

    /// Why no more pictures will come, once the stream ended (the camera was unplugged, the
    /// person took the permission back, the service went away); `None` while it runs.
    fn ended(&mut self) -> Option<Fault> {
        None
    }

    /// How many cameras there are now, as far as the source knows.
    fn cameras(&self) -> u8 {
        1
    }
}

/// A camera through the camera service: full pictures (photos, videos, the scanner).
pub struct ServiceCamera {
    stream: Stream,
}

impl ServiceCamera {
    /// Opens camera `number` (0: the first) through the service's socket; without one named the
    /// app may not use the camera.
    pub fn open_named(socket: Option<&Path>, number: u8) -> Result<ServiceCamera, Fault> {
        ServiceCamera::open(socket.ok_or(Fault::Denied)?, number)
    }

    /// Opens camera `number` through the socket at `socket` (the service starts the camera).
    pub fn open(socket: &Path, number: u8) -> Result<ServiceCamera, Fault> {
        if !socket.exists() {
            return Err(Fault::Missing);
        }
        let ask = Ask {
            mode: Mode::Full,
            camera: number,
            count: true,
        };
        let stream = Stream::open(socket, ask).map_err(Fault::of)?;
        Ok(ServiceCamera { stream })
    }
}

impl Source for ServiceCamera {
    fn take(&mut self) -> Option<Vec<u8>> {
        self.stream.take()
    }

    fn ended(&mut self) -> Option<Fault> {
        // `Ok` here: the connection went away without a reason (the service stopped)
        self.stream.ended().map(Fault::of)
    }

    fn cameras(&self) -> u8 {
        self.stream.cameras()
    }
}

/// The socket of this start: `ULTAR_CAMERA`, or the one given on the command line.
pub fn socket_from_env() -> Option<PathBuf> {
    std::env::var_os(NODE_ENV).map(PathBuf::from)
}

/// Pictures handed over by a test.
#[derive(Default)]
pub struct Scripted {
    /// The pictures still to come, first first.
    pub waiting: std::collections::VecDeque<Vec<u8>>,
}

impl Source for Scripted {
    fn take(&mut self) -> Option<Vec<u8>> {
        self.waiting.pop_front()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_the_service_there_is_no_camera() {
        let none = ServiceCamera::open(Path::new("/nonexistent/camera.sock"), 0);
        assert_eq!(none.err(), Some(Fault::Missing));
        let none = ServiceCamera::open_named(None, 0);
        assert_eq!(none.err(), Some(Fault::Denied));
        assert_eq!(Fault::of(Status::Busy), Fault::Busy);
        assert_eq!(Fault::of(Status::Denied), Fault::Denied);
        assert_eq!(Fault::of(Status::NoCamera), Fault::Missing);
    }

    #[test]
    fn the_pictures_come_from_the_service() {
        use std::io::{Read, Write};
        let path = std::env::temp_dir().join(format!("camera-app-{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        let service = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut hello = [0u8; ultar_camstream::proto::HEAD];
            s.read_exact(&mut hello).unwrap();
            let asked = ultar_camstream::proto::parse_hello(&hello);
            s.write_all(&ultar_camstream::proto::answer(Status::Ok, 2))
                .unwrap();
            s.write_all(&ultar_camstream::proto::frame_head(3).unwrap())
                .unwrap();
            s.write_all(b"jpg").unwrap();
            std::thread::sleep(std::time::Duration::from_millis(300));
            asked
        });
        let mut camera = ServiceCamera::open(&path, 1).unwrap();
        assert_eq!(camera.cameras(), 2);
        let mut got = None;
        for _ in 0..50 {
            got = camera.take();
            if got.is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(got, Some(b"jpg".to_vec()));
        let asked = service.join().unwrap().unwrap();
        assert_eq!(asked.mode, Mode::Full, "the full picture is asked for");
        assert_eq!((asked.camera, asked.count), (1, true));
        let _ = std::fs::remove_file(path);
    }
}
