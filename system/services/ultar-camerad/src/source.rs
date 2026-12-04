//! Where the pictures come from: the kernel's camera node. One read is one JPEG picture;
//! the node has one opener at a time; opening starts the camera and closing stops it.

use crate::proto::{Mode, Status, MAX_FRAME};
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

/// Opens the camera for pictures of one size.
pub type Opener = Box<dyn FnMut(Mode) -> Result<Box<dyn Source>, Fault> + Send>;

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

impl Source for NodeCamera {
    fn take(&mut self) -> Taken {
        match self.node.read(&mut self.buf) {
            Ok(0) => Taken::Nothing,
            // not a JPEG: nothing an app could show, and nothing is handed on unread
            Ok(n) => {
                ultar_mjpeg::with_tables(&self.buf[..n]).map_or(Taken::Nothing, Taken::Picture)
            }
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => {
                Taken::Nothing
            }
            Err(e) if e.raw_os_error() == Some(TOO_LARGE) => Taken::Nothing,
            Err(_) => Taken::Gone,
        }
    }
}

/// The opener of a device: `small` is the node of the small picture, `full` the node of
/// the full one (without it, or where it does not exist, the small node serves both).
pub fn nodes(small: PathBuf, full: Option<PathBuf>) -> Opener {
    Box::new(move |mode| {
        let full = full.as_deref().filter(|f| mode == Mode::Full && f.exists());
        NodeCamera::open(full.unwrap_or(&small)).map(|c| Box::new(c) as Box<dyn Source>)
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
    fn the_full_node_is_used_for_the_full_picture_where_it_exists() {
        let dir = dir("nodes");
        let (small, full) = (dir.join("small"), dir.join("full"));
        let a = [0xFF, 0xD8, 0xFF, 0xC4, 0x00, 0x02, 0xFF, 0xD9];
        let b = [0xFF, 0xD8, 0xFF, 0xC4, 0x00, 0x03, 0x07, 0xFF, 0xD9];
        std::fs::write(&small, a).unwrap();
        let mut open = nodes(small.clone(), Some(full.clone()));
        let mut take = |mode| open(mode).map(|mut c| c.take()).ok();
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
}
