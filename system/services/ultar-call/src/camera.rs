//! The camera and the other side's picture of a video call on the device.
//!
//! * [`Camera`]: the pictures of `/dev/ultar/kamera` (Ultar kernel, right `camera`): one MJPEG
//!   frame per read. Cameras leave out the Huffman tables (UVC: the standard ones of JPEG
//!   Annex K.3 are meant); [`with_tables`] puts them in. The picture is scaled to the size a call
//!   sends ([`video::SIZE`]).
//! * [`CallVideo`]: camera plus a sink for the other side's picture ([`PictureSink`]: the phone app
//!   over `call.picture`). Without a camera the call still shows the other side.

use crate::e2e::media::VideoIo;
use crate::e2e::video::{self, Picture};
use std::fs::{File, OpenOptions};
use std::io::{self, Read};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

/// `O_NONBLOCK`.
const NONBLOCK: i32 = 0o4000;
/// Largest picture read from the node.
const MAX_JPEG: usize = 1 << 20;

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

/// The camera node, read without waiting.
pub struct Camera {
    node: File,
    buf: Vec<u8>,
}

impl Camera {
    /// Opens the node (one program at a time; opening starts the camera).
    pub fn open(path: &Path) -> io::Result<Self> {
        let node = OpenOptions::new()
            .read(true)
            .custom_flags(NONBLOCK)
            .open(path)?;
        Ok(Self {
            node,
            buf: vec![0; MAX_JPEG],
        })
    }

    /// The newest picture (and its JPEG with tables), if one came since the last call.
    pub fn take(&mut self) -> Option<(Picture, Vec<u8>)> {
        let n = self.node.read(&mut self.buf).ok()?;
        let jpeg = with_tables(&self.buf[..n])?;
        let p = video::decode(&jpeg)?;
        Some((fit(&p, video::SIZE), jpeg))
    }
}

/// Where the pictures of a call go to be shown.
pub trait PictureSink: Send {
    /// One picture (JPEG): the own camera's (`own`) or the other side's.
    fn show(&mut self, own: bool, jpeg: Vec<u8>);
}

/// Camera (if any) and the other side's picture of one video call.
pub struct CallVideo {
    /// The camera; `None`: this device sends no picture.
    pub camera: Option<Camera>,
    /// The other side's pictures.
    pub sink: Box<dyn PictureSink>,
}

impl VideoIo for CallVideo {
    fn capture(&mut self) -> Option<Picture> {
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
