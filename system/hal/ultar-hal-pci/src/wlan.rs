//! The WLAN bridge of a device handle (kernel: `svcdev/pci/wlan.rs`): the driver process of a
//! Wi-Fi card announces it as `wlan0` (its frames then cross the frame bridge, `netz.rs`), fetches
//! what nl80211 in the kernel asks of the card, answers, and hands over what the card reports by
//! itself. The records are those of `ultar_iwl_pcie::wire`; this side only carries them.

use crate::Device;
use std::io;

const UPCI_WLAN_ATTACH: u64 = 0x5550_4323;
const UPCI_WLAN_NEXT: u64 = 0x5550_4324;
const UPCI_WLAN_DONE: u64 = 0x5550_4325;
const UPCI_WLAN_EVENT: u64 = 0x5550_4326;
const UPCI_REG_READ: u64 = 0x5550_4327;
const UPCI_REG_WRITE: u64 = 0x5550_4328;

/// Bit of [`Device::wait`]'s mask: a request waits ([`Device::wlan_next`]).
pub const WLAN_PENDING: u64 = 1 << 58;
/// Longest record the bridge carries (its length travels in 16 bits of the argument).
pub const WLAN_MAX_RECORD: usize = 0xffff;

impl Device {
    /// Announces the Wi-Fi card with the address `mac` as `wlan0`; the interface number.
    pub fn wlan_attach(&self, mac: [u8; 6]) -> io::Result<u64> {
        self.ioctl(UPCI_WLAN_ATTACH, mac.as_ptr() as u64)
    }

    /// The next request of the kernel, copied into `buf`; `None` while none waits.
    pub fn wlan_next(&self, buf: &mut [u8]) -> io::Result<Option<usize>> {
        let cap = buf.len().min(WLAN_MAX_RECORD) as u64;
        match self.ioctl(UPCI_WLAN_NEXT, buf.as_mut_ptr() as u64 | cap << 48) {
            Ok(n) => Ok(Some(n as usize)),
            Err(e) if e.raw_os_error() == Some(libc::EAGAIN) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// The answer to a request.
    pub fn wlan_done(&self, record: &[u8]) -> io::Result<()> {
        self.record(UPCI_WLAN_DONE, record)
    }

    /// Something the card reported without being asked.
    pub fn wlan_event(&self, record: &[u8]) -> io::Result<()> {
        self.record(UPCI_WLAN_EVENT, record)
    }

    /// One 32-bit register of memory BAR `bar` at `offset` through the kernel – for registers in a
    /// page that also holds the MSI-X table or pending bits (never mapped into a process); the
    /// kernel refuses the structures themselves.
    pub fn reg_read32(&self, bar: usize, offset: u64) -> io::Result<u32> {
        self.ioctl(UPCI_REG_READ, (bar as u64) << 56 | offset)
            .map(|v| v as u32)
    }

    /// Writes one such register.
    pub fn reg_write32(&self, bar: usize, offset: u64, value: u32) -> io::Result<()> {
        let arg = [(bar as u64) << 56 | offset, value as u64];
        self.ioctl(UPCI_REG_WRITE, arg.as_ptr() as u64).map(|_| ())
    }

    fn record(&self, req: u64, record: &[u8]) -> io::Result<()> {
        if record.is_empty() || record.len() > WLAN_MAX_RECORD {
            return Err(io::Error::from_raw_os_error(libc::EINVAL));
        }
        self.ioctl(req, record.as_ptr() as u64 | (record.len() as u64) << 48)
            .map(|_| ())
    }
}
