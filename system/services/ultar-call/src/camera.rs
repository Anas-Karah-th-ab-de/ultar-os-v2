//! The camera and the other side's picture of a video call on the device.
//!
//! * [`Camera`]: the camera's pictures from the camera service `ultar-camerad` (its socket for
//!   the system's own apps; the service lets this service in by its user id and shows the
//!   green mark while a call sends pictures). This service never opens the camera node: the
//!   camera service alone holds it. The small picture is asked for and scaled to the size a
//!   call sends ([`video::SIZE`]); [`with_tables`] is kept for pictures without Huffman tables.
//! * [`CallVideo`]: camera plus a sink for the other side's picture ([`PictureSink`]: the phone app
//!   over `call.picture`). Without a camera the call still shows the other side; with the camera
//!   switched off (`call.video`, a call answered on another device) it is let go.

use crate::e2e::media::VideoIo;
use crate::e2e::video::{self, Picture};
use std::io;
use std::path::Path;
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use ultar_camstream::client::Stream;
use ultar_camstream::proto::{Mode, Status};

pub use ultar_mjpeg::{dht, with_tables, TABLES};

/// `p` scaled to `w`×`h` (nearest pixel).
pub fn fit(p: &Picture, (w, h): (u16, u16)) -> Picture {
    if (p.width, p.height) == (w, h) || p.width == 0 || p.height == 0 {
        return p.clone();
    }
    let (sw, sh) = (usize::from(p.width), usize::from(p.height));
    let mut rgb = Vec::with_capacity(usize::from(w) * usize::from(h) * 3);
    for y in 0..usize::from(h) {
        let sy = y * sh / usize::from(h);
        for x in 0..usize::from(w) {
            let at = (sy * sw + x * sw / usize::from(w)) * 3;
            rgb.extend_from_slice(&p.rgb[at..at + 3]);
        }
    }
    Picture {
        width: w,
        height: h,
        rgb,
    }
}

/// A camera picture as a call sends it.
pub fn from_camera(mjpeg: &[u8]) -> Option<Picture> {
    let p = video::decode(&with_tables(mjpeg)?)?;
    Some(fit(&p, video::SIZE))
}

/// The camera through the camera service, read without waiting.
pub struct Camera {
    stream: Stream,
}

impl Camera {
    /// Connects to the camera service's socket `path` for the small picture (the service
    /// starts the camera; it refuses when this service is not allowed or the camera is in
    /// use with another size).
    pub fn open(path: &Path) -> io::Result<Self> {
        let refused = |s: Status| io::Error::other(s.word());
        let stream = Stream::open(path, Mode::Small).map_err(refused)?;
        Ok(Self { stream })
    }

    /// The newest picture (and its JPEG with tables), if one came since the last call.
    pub fn take(&mut self) -> Option<(Picture, Vec<u8>)> {
        let jpeg = with_tables(&self.stream.take()?)?;
        let p = video::decode(&jpeg)?;
        Some((fit(&p, video::SIZE), jpeg))
    }
}

/// Where the pictures of a call go to be shown.
pub trait PictureSink: Send {
    /// One picture (JPEG): the own camera's (`own`) or the other side's.
    fn show(&mut self, own: bool, jpeg: Vec<u8>);
}

/// Opens the camera; `None`: there is none, or it is in use.
type OpenCamera = Arc<dyn Fn() -> Option<Camera> + Send + Sync>;

/// Camera (if any) and the other side's picture of one video call.
pub struct CallVideo {
    open: OpenCamera,
    /// The camera while it is on; `None`: this device sends no picture.
    camera: Option<Camera>,
    /// The camera that is being opened.
    opening: Option<Receiver<Option<Camera>>>,
    sink: Box<dyn PictureSink>,
}

impl CallVideo {
    /// `open` runs on a thread of its own whenever the camera is switched on: the camera
    /// service may have to start first, and the voice goes on meanwhile. `sink` takes the
    /// pictures.
    pub fn new(
        open: impl Fn() -> Option<Camera> + Send + Sync + 'static,
        sink: Box<dyn PictureSink>,
    ) -> CallVideo {
        CallVideo {
            open: Arc::new(open),
            camera: None,
            opening: None,
            sink,
        }
    }
}

impl VideoIo for CallVideo {
    fn camera(&mut self, on: bool) {
        (self.camera, self.opening) = (None, None);
        if !on {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let open = self.open.clone();
        let thread = std::thread::Builder::new().name("call-camera".into());
        // switched off before it is open: nobody takes it, and it is let go at once
        let opens = thread.spawn(move || {
            let _ = tx.send(open());
        });
        self.opening = opens.is_ok().then_some(rx);
    }
    fn capture(&mut self) -> Option<Picture> {
        if let Some(Ok(camera)) = self.opening.as_ref().map(Receiver::try_recv) {
            (self.camera, self.opening) = (camera, None);
        }
        let (p, jpeg) = self.camera.as_mut()?.take()?;
        // the camera's own JPEG for the small own picture: nothing is encoded twice
        self.sink.show(true, jpeg);
        Some(p)
    }
    fn show(&mut self, picture: Picture) {
        if let Some(jpeg) = video::encode(&picture) {
            self.sink.show(false, jpeg);
        }
    }
}

#[cfg(test)]
#[path = "camera_tests.rs"]
mod tests;
