//! The frame bridge of a device handle (kernel: `svcdev/pci/netz.rs`): the driver process of a
//! network card announces the interface, hands the kernel the frames its device received and
//! fetches the frames the kernel's network stack wants sent.

use crate::Device;
use std::io;

const UPCI_NET_ATTACH: u64 = 0x5550_4308;
const UPCI_NET_TX: u64 = 0x5550_4309;
const UPCI_NET_RX: u64 = 0x5550_430a;
const UPCI_NET_LINK: u64 = 0x5550_430b;

/// Bit of [`Device::wait`]'s mask: frames wait to be fetched with [`Device::net_fetch`].
pub const NET_PENDING: u64 = 1 << 63;
/// Largest frame the bridge carries.
pub const MAX_FRAME: usize = 2048;

impl Device {
    /// Announces the device as a network interface with the address `mac`; the interface number.
    pub fn net_attach(&self, mac: [u8; 6]) -> io::Result<u64> {
        self.ioctl(UPCI_NET_ATTACH, mac.as_ptr() as u64)
    }

    /// The next frame the kernel wants sent, copied into `buf`; `None` while none waits.
    pub fn net_fetch(&self, buf: &mut [u8]) -> io::Result<Option<usize>> {
        let cap = buf.len().min(MAX_FRAME) as u64;
        match self.ioctl(UPCI_NET_TX, buf.as_mut_ptr() as u64 | cap << 48) {
            Ok(n) => Ok(Some(n as usize)),
            Err(e) if e.raw_os_error() == Some(libc::EAGAIN) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Hands the kernel a frame the device received; `more`: further frames of this batch follow.
    pub fn net_deliver(&self, frame: &[u8], more: bool) -> io::Result<()> {
        if frame.len() > MAX_FRAME {
            return Err(io::Error::from_raw_os_error(libc::EINVAL));
        }
        let arg = frame.as_ptr() as u64 | (frame.len() as u64) << 48 | (more as u64) << 63;
        self.ioctl(UPCI_NET_RX, arg).map(|_| ())
    }

    /// Tells the kernel the link state and speed (Mbit/s, 0: unknown).
    pub fn net_link(&self, up: bool, mbit: u32) -> io::Result<()> {
        self.ioctl(UPCI_NET_LINK, up as u64 | (mbit as u64) << 8)
            .map(|_| ())
    }
}
