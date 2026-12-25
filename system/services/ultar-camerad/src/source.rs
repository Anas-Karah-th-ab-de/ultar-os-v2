//! Where the pictures come from: the kernel's camera node. One read is one picture;
//! the node has one opener at a time; opening starts the camera and closing stops it.
//!
//! Every reader of this service gets JPEG. A camera with MJPEG gives that itself; the uncompressed pictures of one without
//! (YUY2, NV12 behind the head of `ultar_uvc::raw`) are compressed here, once for all readers.

use crate::proto::{Mode, Status, MAX_CAMERAS, MAX_FRAME};
use jpeg_encoder::{ColorType, Encoder};
use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Read};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

/// `O_NONBLOCK`.
const NONBLOCK: i32 = 0o4000;
/// `EBUSY`.
const BUSY: i32 = 16;
/// `ENODEV`.
const NO_DEVICE: i32 = 19;
/// `ENOSPC`: a picture larger than the buffer was dropped by the kernel.
const TOO_LARGE: i32 = 28;

/// Quality of the JPEG made of an uncompressed picture (as good as the cameras' own).
const QUALITY: u8 = 85;

/// Why the camera could not be opened.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fault {
    /// No camera is connected.
    Missing,
    /// Another program holds the camera (the camera app, a video call).
    Busy,
    /// The camera does not answer, or the service may not open it.
    Failed,
}

impl Fault {
    /// What an app is told.
    pub const fn status(self) -> Status {
        match self {
            Fault::Missing => Status::NoCamera,
            Fault::Busy => Status::Busy,
            Fault::Failed => Status::Failed,
        }
    }
}

/// What a camera has right now.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Taken {
    /// The newest picture, a complete JPEG.
    Picture(Vec<u8>),
    /// No new picture yet.
    Nothing,
    /// The camera left.
    Gone,
}

/// An open camera. Dropping it closes (and stops) the camera.
pub trait Source: Send {
    /// The next picture waiting, without waiting for one.
    fn take(&mut self) -> Taken;
}

/// Opens a camera (0: the first) for pictures of one size.
pub type Opener = Box<dyn FnMut(Mode, u8) -> Result<Box<dyn Source>, Fault> + Send>;

/// How many cameras the device has right now.
pub type Count = Box<dyn Fn() -> u8 + Send>;

/// The camera node, read without waiting.
pub struct NodeCamera {
    node: File,
    buf: Vec<u8>,
}

impl NodeCamera {
    /// Opens the node (opening starts the camera).
    pub fn open(path: &Path) -> Result<NodeCamera, Fault> {
        let node = OpenOptions::new()
            .read(true)
            .custom_flags(NONBLOCK)
            .open(path)
            .map_err(|e| match (e.kind(), e.raw_os_error()) {
                (ErrorKind::NotFound, _) | (_, Some(NO_DEVICE)) => Fault::Missing,
                (_, Some(BUSY)) => Fault::Busy,
                _ => Fault::Failed,
            })?;
        Ok(NodeCamera {
            node,
            buf: vec![0; MAX_FRAME],
        })
    }
}

/// What the node gave, as a complete JPEG; `None`: nothing an app could show.
fn complete(given: &[u8]) -> Option<Vec<u8>> {
    let Some(raw) = ultar_uvc::raw::read(given) else {
        return ultar_mjpeg::with_tables(given);
    };
    let mut jpeg = Vec::with_capacity(given.len() / 8);
    Encoder::new(&mut jpeg, QUALITY)
        .encode(&raw.ycbcr(), raw.width, raw.height, ColorType::Ycbcr)
        .ok()?;
    (jpeg.len() <= MAX_FRAME).then_some(jpeg)
}

impl Source for NodeCamera {
    fn take(&mut self) -> Taken {
        match self.node.read(&mut self.buf) {
            Ok(0) => Taken::Nothing,
            // neither a JPEG nor a whole uncompressed picture: nothing is handed on unread
            Ok(n) => complete(&self.buf[..n]).map_or(Taken::Nothing, Taken::Picture),
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => {
                Taken::Nothing
            }
            Err(e) if e.raw_os_error() == Some(TOO_LARGE) => Taken::Nothing,
            Err(_) => Taken::Gone,
        }
    }
}

/// The name of a node.
fn name_of(node: &Path) -> String {
    let name = node.file_name().map(|n| n.to_string_lossy().into_owned());
    name.unwrap_or_default()
}

/// The node of camera `which` beside the first one's `node`: its number stands behind the name of
/// the first one's small node, `stem` (`kamera` → `kamera2`, `kamera-voll` → `kamera2-voll`).
fn beside(node: &Path, stem: &str, which: u8) -> Option<PathBuf> {
    if which == 0 {
        return Some(node.to_path_buf());
    }
    let name = name_of(node);
    let rest = name.strip_prefix(stem)?;
    Some(node.with_file_name(format!("{stem}{}{rest}", which + 1)))
}

/// The opener of a device: `small` is the node of the first camera's small picture, `full` the
/// node of its full one (without it, or where it does not exist, the small node serves both);
/// the further cameras are beside them.
pub fn nodes(small: PathBuf, full: Option<PathBuf>) -> Opener {
    let stem = name_of(&small);
    Box::new(move |mode, which| {
        let small = beside(&small, &stem, which).ok_or(Fault::Missing)?;
        let full = full.as_deref().filter(|_| mode == Mode::Full);
        let full = full.and_then(|f| beside(f, &stem, which));
        let node = full.filter(|f| f.exists()).unwrap_or(small);
        NodeCamera::open(&node).map(|c| Box::new(c) as Box<dyn Source>)
    })
}

/// The number of cameras: their small nodes, one after the other from the first one's `small`.
pub fn count(small: PathBuf) -> Count {
    let stem = name_of(&small);
    Box::new(move || {
        let there = |i: &u8| beside(&small, &stem, *i).is_some_and(|n| n.exists());
        (0..MAX_CAMERAS).take_while(there).fold(0, |n, _| n + 1)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("camerad-src-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_missing_node_is_no_camera() {
        let none = NodeCamera::open(Path::new("/nonexistent/camera-node"));
        assert_eq!(none.err(), Some(Fault::Missing));
        assert_eq!(Fault::Missing.status(), Status::NoCamera);
        assert_eq!(Fault::Busy.status(), Status::Busy);
        assert_eq!(Fault::Failed.status(), Status::Failed);
    }

    #[test]
    fn a_read_is_a_picture_only_when_it_is_a_jpeg() {
        let dir = dir("read");
        let (jpeg, text) = (dir.join("jpeg"), dir.join("text"));
        // a picture with its tables: handed on as it is
        let picture = [0xFF, 0xD8, 0xFF, 0xC4, 0x00, 0x02, 0xFF, 0xD9];
        std::fs::write(&jpeg, picture).unwrap();
        std::fs::write(&text, b"not a picture").unwrap();
        let mut camera = NodeCamera::open(&jpeg).unwrap();
        assert_eq!(camera.take(), Taken::Picture(picture.to_vec()));
        assert_eq!(camera.take(), Taken::Nothing, "nothing new");
        assert_eq!(NodeCamera::open(&text).unwrap().take(), Taken::Nothing);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn an_uncompressed_picture_becomes_a_jpeg_with_its_colours() {
        use ultar_uvc::{raw, Kind};
        // 32 by 16: the left half red (Y 81, U 90, V 240), the right half white
        let (w, h) = (32u16, 16u16);
        let pair = |x: usize| {
            if x < 8 {
                [81, 90, 81, 240]
            } else {
                [235, 128, 235, 128]
            }
        };
        let row: Vec<u8> = (0..16).flat_map(pair).collect();
        let yuy2 = [&raw::head(Kind::Yuy2, w, h)[..], &row.repeat(16)].concat();
        let light: Vec<u8> = (0..32).map(|x| if x < 16 { 81 } else { 235 }).collect();
        let colour: Vec<u8> = (0..16)
            .flat_map(|x| if x < 8 { [90, 240] } else { [128, 128] })
            .collect();
        let head = raw::head(Kind::Nv12, w, h);
        let nv12 = [&head[..], &light.repeat(16), &colour.repeat(8)].concat();
        for picture in [yuy2, nv12] {
            let jpeg = complete(&picture).unwrap();
            assert_eq!(
                ultar_mjpeg::with_tables(&jpeg).as_deref(),
                Some(&jpeg[..]),
                "complete"
            );
            let mut decoder = zune_jpeg::JpegDecoder::new(std::io::Cursor::new(&jpeg[..]));
            let rgb = decoder.decode().unwrap();
            assert_eq!(decoder.dimensions(), Some((32, 16)));
            let at =
                |x: usize, y: usize| <[u8; 3]>::try_from(&rgb[(y * 32 + x) * 3..][..3]).unwrap();
            let near = |a: [u8; 3], b: [u8; 3]| a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 6);
            assert!(near(at(4, 8), [254, 0, 0]), "{:?}", at(4, 8));
            assert!(near(at(27, 3), [255, 255, 255]), "{:?}", at(27, 3));
            assert_eq!(complete(&picture[..picture.len() - 1]), None, "not whole");
        }
    }

    #[test]
    fn the_full_node_is_used_for_the_full_picture_where_it_exists() {
        let dir = dir("nodes");
        let (small, full) = (dir.join("small"), dir.join("full"));
        let a = [0xFF, 0xD8, 0xFF, 0xC4, 0x00, 0x02, 0xFF, 0xD9];
        let b = [0xFF, 0xD8, 0xFF, 0xC4, 0x00, 0x03, 0x07, 0xFF, 0xD9];
        std::fs::write(&small, a).unwrap();
        let mut open = nodes(small.clone(), Some(full.clone()));
        let mut take = |mode| open(mode, 0).map(|mut c| c.take()).ok();
        assert_eq!(take(Mode::Small), Some(Taken::Picture(a.to_vec())));
        assert_eq!(
            take(Mode::Full),
            Some(Taken::Picture(a.to_vec())),
            "no full node"
        );
        std::fs::write(&full, b).unwrap();
        assert_eq!(take(Mode::Full), Some(Taken::Picture(b.to_vec())));
        assert_eq!(take(Mode::Small), Some(Taken::Picture(a.to_vec())));
        let _ = std::fs::remove_dir_all(dir);
    }
    /// A second camera has nodes of its own beside the first one's; they are counted without a gap.
    #[test]
    fn a_second_camera_is_counted_and_opened_by_its_number() {
        let dir = dir("second");
        let picture = |n: u8| vec![0xFF, 0xD8, 0xFF, 0xC4, 0x00, 0x03, n, 0xFF, 0xD9];
        let node = |name: &str| dir.join(name);
        let cameras = count(node("kamera"));
        assert_eq!(cameras(), 0);
        for (n, name) in ["kamera", "kamera-voll", "kamera2", "kamera2-voll"]
            .iter()
            .enumerate()
        {
            std::fs::write(node(name), picture(n as u8)).unwrap();
        }
        assert_eq!(cameras(), 2);
        std::fs::write(node("kamera4"), picture(9)).unwrap();
        assert_eq!(cameras(), 2, "a gap ends the count");
        let mut open = nodes(node("kamera"), Some(node("kamera-voll")));
        let mut take = |mode, which| open(mode, which).map(|mut c| c.take()).err();
        assert_eq!(take(Mode::Full, 2), Some(Fault::Missing));
        let mut shown = |mode, which| open(mode, which).map(|mut c| c.take()).ok();
        for (mode, which, n) in [
            (Mode::Small, 0, 0),
            (Mode::Full, 0, 1),
            (Mode::Small, 1, 2),
            (Mode::Full, 1, 3),
        ] {
            assert_eq!(shown(mode, which), Some(Taken::Picture(picture(n))));
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}
