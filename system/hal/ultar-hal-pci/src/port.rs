//! I/O ports of the bound device (kernel: `svcdev/pci/port.rs`): every access is a call the kernel
//! checks against the device's I/O BARs (and, for an IDE controller in compatibility mode, the
//! fixed ports of that channel). The process holds no port rights of its own.

use crate::Device;
use std::io;

const UPCI_PORT_IN: u64 = 0x5550_4313;
const UPCI_PORT_OUT: u64 = 0x5550_4314;
const UPCI_PORT_STR: u64 = 0x5550_4315;
/// Words of one [`Device::port_in_words`] or [`Device::port_out_words`]: a sector.
pub const PORT_WORDS: usize = 256;

impl Device {
    fn port_in(&self, port: u16, width: u64) -> io::Result<u32> {
        self.ioctl(UPCI_PORT_IN, port as u64 | width << 16)
            .map(|v| v as u32)
    }

    fn port_out(&self, port: u16, width: u64, v: u32) -> io::Result<()> {
        self.ioctl(UPCI_PORT_OUT, port as u64 | width << 16 | (v as u64) << 32)
            .map(|_| ())
    }

    /// Reads a byte port of the device.
    pub fn inb(&self, port: u16) -> io::Result<u8> {
        self.port_in(port, 1).map(|v| v as u8)
    }

    /// Writes a byte port of the device.
    pub fn outb(&self, port: u16, v: u8) -> io::Result<()> {
        self.port_out(port, 1, v as u32)
    }

    /// Reads a 16-bit port of the device.
    pub fn inw(&self, port: u16) -> io::Result<u16> {
        self.port_in(port, 2).map(|v| v as u16)
    }

    /// Writes a 16-bit port of the device.
    pub fn outw(&self, port: u16, v: u16) -> io::Result<()> {
        self.port_out(port, 2, v as u32)
    }

    /// Reads a 32-bit port of the device.
    pub fn inl(&self, port: u16) -> io::Result<u32> {
        self.port_in(port, 4)
    }

    /// Writes a 32-bit port of the device.
    pub fn outl(&self, port: u16, v: u32) -> io::Result<()> {
        self.port_out(port, 4, v)
    }

    /// Reads `out.len() / 2` words (at most [`PORT_WORDS`]) from one 16-bit port, little-endian.
    pub fn port_in_words(&self, port: u16, out: &mut [u8]) -> io::Result<()> {
        let words = out.len() / 2;
        if words == 0 || words > PORT_WORDS || !out.len().is_multiple_of(2) {
            return Err(io::Error::from_raw_os_error(22));
        }
        let a = [port as u64, words as u64, out.as_mut_ptr() as u64];
        self.ioctl(UPCI_PORT_STR, a.as_ptr() as u64).map(|_| ())
    }

    /// Writes the words of `data` (at most [`PORT_WORDS`]) to one 16-bit port, little-endian.
    pub fn port_out_words(&self, port: u16, data: &[u8]) -> io::Result<()> {
        let words = data.len() / 2;
        if words == 0 || words > PORT_WORDS || !data.len().is_multiple_of(2) {
            return Err(io::Error::from_raw_os_error(22));
        }
        let a = [port as u64 | 1 << 16, words as u64, data.as_ptr() as u64];
        self.ioctl(UPCI_PORT_STR, a.as_ptr() as u64).map(|_| ())
    }
}
