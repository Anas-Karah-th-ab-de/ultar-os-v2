//! The camera bridge of a device handle (kernel: `svcdev/pci/kamera.rs`): the driver process of a
//! USB host controller announces the camera behind it, learns whether a program holds
//! `/dev/ultar/kamera` and which picture it wants, and hands over every finished picture (one
//! whole JPEG, or an uncompressed one behind its head, `ultar_uvc::raw`).

use crate::Device;
use std::io;

const UPCI_CAM_ATTACH: u64 = 0x5550_4317;
const UPCI_CAM_STATE: u64 = 0x5550_4318;
const UPCI_CAM_DELIVER: u64 = 0x5550_4319;
const UPCI_CAM_DETACH: u64 = 0x5550_431a;

/// Bit of [`Device::wait`]'s mask: a program opened or closed the camera's node.
pub const CAM_PENDING: u64 = 1 << 60;
/// Largest picture the kernel takes: an uncompressed one of 1280×720 with its head (`ultar_uvc::PICTURE_MAX`).
pub const MAX_PICTURE: usize = 16 + 1280 * 720 * 2;

/// What a program wants of the camera.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wanted {
    /// Nobody holds the node: the stream stops.
    Nothing,
    /// The small picture of a call.
    Small,
    /// The full picture (photos, scans).
    Full,
}

impl Device {
    /// Announces the camera behind this host controller; `small` and `full`: the picture sizes
    /// (width, height) it will deliver, for the device list.
    pub fn cam_attach(&self, small: (u16, u16), full: (u16, u16)) -> io::Result<()> {
        let arg =
            small.0 as u64 | (small.1 as u64) << 16 | (full.0 as u64) << 32 | (full.1 as u64) << 48;
        self.ioctl(UPCI_CAM_ATTACH, arg).map(|_| ())
    }

    /// The camera is gone (unplugged): its node goes.
    pub fn cam_detach(&self) -> io::Result<()> {
        self.ioctl(UPCI_CAM_DETACH, 0).map(|_| ())
    }

    /// What a program wants now.
    pub fn cam_state(&self) -> io::Result<Wanted> {
        Ok(match self.ioctl(UPCI_CAM_STATE, 0)? {
            0 => Wanted::Nothing,
            1 => Wanted::Small,
            _ => Wanted::Full,
        })
    }

    /// Hands the kernel one finished picture (at most [`MAX_PICTURE`] bytes).
    pub fn cam_deliver(&self, picture: &[u8]) -> io::Result<()> {
        if picture.len() < 4 || picture.len() > MAX_PICTURE {
            return Err(io::Error::from_raw_os_error(libc::EINVAL));
        }
        let head = [picture.as_ptr() as u64, picture.len() as u64];
        self.ioctl(UPCI_CAM_DELIVER, head.as_ptr() as u64)
            .map(|_| ())
    }
}
