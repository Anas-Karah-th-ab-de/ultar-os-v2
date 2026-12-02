//! Where the pictures come from: the camera node the launcher names in `ULTAR_CAMERA` (the app
//! keeps the kernel right `camera`). One read is one JPEG picture; the node has one opener (a
//! running video call keeps it).

use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Read};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

/// `O_NONBLOCK`.
const NONBLOCK: i32 = 0o4000;
/// `EBUSY`.
const BUSY: i32 = 16;
/// Largest picture read from the node.
const MAX_JPEG: usize = 4 << 20;
/// Names the camera node of this start (set by the launcher for an app that may use it).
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

/// A camera: the newest picture as a complete JPEG, if one came since the last call.
pub trait Source {
    /// The next picture waiting, `None` when there is none right now.
    fn take(&mut self) -> Option<Vec<u8>>;
}

/// The camera node, read without waiting.
pub struct NodeCamera {
    node: File,
    buf: Vec<u8>,
}

impl NodeCamera {
    /// Opens the camera of this start; without one named the app may not use the camera.
    pub fn open_named(path: Option<&Path>) -> Result<NodeCamera, Fault> {
        NodeCamera::open(path.ok_or(Fault::Denied)?)
    }

    /// Opens the node (opening starts the camera).
    pub fn open(path: &Path) -> Result<NodeCamera, Fault> {
        let node = OpenOptions::new()
            .read(true)
            .custom_flags(NONBLOCK)
            .open(path)
            .map_err(|e| match e.kind() {
                ErrorKind::NotFound => Fault::Missing,
                ErrorKind::PermissionDenied => Fault::Denied,
                _ if e.raw_os_error() == Some(BUSY) => Fault::Busy,
                _ => Fault::Broken,
            })?;
        Ok(NodeCamera {
            node,
            buf: vec![0; MAX_JPEG],
        })
    }
}

impl Source for NodeCamera {
    fn take(&mut self) -> Option<Vec<u8>> {
        let n = self.node.read(&mut self.buf).ok().filter(|n| *n > 0)?;
        ultar_mjpeg::with_tables(&self.buf[..n])
    }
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
    fn a_missing_node_is_no_camera() {
        let none = NodeCamera::open(Path::new("/nonexistent/camera-node"));
        assert_eq!(none.err(), Some(Fault::Missing));
        assert_eq!(NodeCamera::open_named(None).err(), Some(Fault::Denied));
    }
}
