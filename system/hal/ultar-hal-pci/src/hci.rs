//! The Bluetooth bridge of a device handle (kernel: `svcdev/pci/hci.rs`): the driver process of a
//! USB host controller announces the Bluetooth controller behind it, hands over every event and
//! ACL packet the controller sent and fetches every command and ACL packet a program wrote to the
//! controller's node (H4 records: the type octet first).

use crate::Device;
use std::io;

const UPCI_HCI_ATTACH: u64 = 0x5550_431b;
const UPCI_HCI_DELIVER: u64 = 0x5550_431c;
const UPCI_HCI_FETCH: u64 = 0x5550_431d;
const UPCI_HCI_DETACH: u64 = 0x5550_431e;

/// Bit of [`Device::wait`]'s mask: a record waits for the process, or a program opened or
/// closed the controller's node.
pub const HCI_PENDING: u64 = 1 << 59;
/// Longest H4 record either way: type, ACL header, 1021 data octets.
pub const MAX_RECORD: usize = 1 + 4 + 1021;

impl Device {
    /// Announces the Bluetooth controller behind this host controller: its node number.
    pub fn hci_attach(&self) -> io::Result<u8> {
        self.ioctl(UPCI_HCI_ATTACH, 0).map(|n| n as u8)
    }

    /// The controller is gone (unplugged): its node goes.
    pub fn hci_detach(&self) -> io::Result<()> {
        self.ioctl(UPCI_HCI_DETACH, 0).map(|_| ())
    }

    /// Hands the kernel one record from the controller (`0x04` event or `0x02` ACL data).
    pub fn hci_deliver(&self, record: &[u8]) -> io::Result<()> {
        if record.len() < 3 || record.len() > MAX_RECORD {
            return Err(io::Error::from_raw_os_error(libc::EINVAL));
        }
        let head = [record.as_ptr() as u64, record.len() as u64];
        self.ioctl(UPCI_HCI_DELIVER, head.as_ptr() as u64)
            .map(|_| ())
    }

    /// The next record for the controller (`0x01` command or `0x02` ACL data); `None`: none.
    pub fn hci_fetch(&self) -> io::Result<Option<Vec<u8>>> {
        let mut buf = vec![0u8; MAX_RECORD];
        let head = [buf.as_mut_ptr() as u64, buf.len() as u64];
        match self.ioctl(UPCI_HCI_FETCH, head.as_ptr() as u64) {
            Ok(n) => {
                buf.truncate(n as usize);
                Ok(Some(buf))
            }
            Err(e) if e.raw_os_error() == Some(libc::EAGAIN) => Ok(None),
            Err(e) => Err(e),
        }
    }
}
