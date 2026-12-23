//! # ultar-hal-pci – drive one PCI device from a process
//!
//! **Area:** system HAL. The safe side of the Ultar kernel's device handle `/dev/ultar/pci`
//! (`kernel/ultar-kern/src/svcdev/pci.rs`, ADR `docs/architecture/adr-treiber-benutzermodus.md`).
//! A driver process opens the node, binds one device and gets through this crate only:
//!
//! * [`Registers`] – a memory BAR's pages, uncached; every access is bounds-checked and volatile;
//! * [`DmaBuffer`] – zeroed pages the kernel entered into the device's own IOMMU domain, with the
//!   device address to put into descriptors; accesses are bounds-checked and volatile;
//! * [`Device::wait`] – the mask of message interrupts that fired.
//!
//! The kernel decides everything else: which device (right `device_handle`, device window, only
//! devices it leaves to user mode), what of the configuration space may be written (only the
//! command register's decode, bus-master and INTx-off bits), and the teardown when the process
//! ends. This is the only crate with `unsafe` for it; drivers above it have none.

mod anzeige;
mod block;
mod find;
mod hci;
mod kamera;
mod netz;
mod npu;
mod port;
mod small_bar;
mod ton;
pub mod virtio;
mod wlan;
pub use anzeige::{decode_want, modes_record, split_attach, FB_EDID_MAX, FB_MODES_MAX};
pub use block::{BlockRequest, BLK_MAX, BLK_PENDING};
#[cfg(test)]
use find::{all_in, find_in};
pub use find::{find, find_all, find_class, find_subclass};
pub use hci::{HCI_PENDING, MAX_RECORD};
pub use kamera::{Wanted, CAM_PENDING, MAX_PICTURE};
pub use netz::{MAX_FRAME, NET_PENDING};
pub use npu::NPU_PENDING;
pub use port::PORT_WORDS;
pub use ton::{MAX_SOUND_IO, SND_PENDING};
pub use wlan::{WLAN_MAX_RECORD, WLAN_PENDING};

use std::fs::{File, OpenOptions};
use std::io::{self, Read};
use std::os::fd::AsRawFd;
use std::sync::atomic::{fence, Ordering};

/// The node.
pub const NODE: &str = "/dev/ultar/pci";
const UPCI_BIND: u64 = 0x5550_4301;
const UPCI_INFO: u64 = 0x5550_4302;
const UPCI_CFG_READ: u64 = 0x5550_4303;
const UPCI_CFG_WRITE: u64 = 0x5550_4304;
const UPCI_DMA_ALLOC: u64 = 0x5550_4305;
const UPCI_DMA_FREE: u64 = 0x5550_4306;
const UPCI_IRQ: u64 = 0x5550_4307;
/// Flag of `UPCI_IRQ`: the single MSI even where the device has MSI-X.
const IRQ_MSI: u64 = 1 << 8;
/// Flag of `UPCI_IRQ`: the line interrupt (INTx) of a device without MSI.
const IRQ_LINE: u64 = 1 << 9;
const DMA_TAG: u64 = 1 << 46;
const PAGE: usize = 4096;

/// The kernel's random pool for a driver that delivers random bytes (a hardware random source):
/// what it writes is mixed into the pool (on the Ultar kernel without credit).
pub fn random_pool() -> io::Result<File> {
    OpenOptions::new().write(true).open("/dev/random")
}

/// A PCI address on segment 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Address {
    /// Bus.
    pub bus: u8,
    /// Device (0..32).
    pub dev: u8,
    /// Function (0..8).
    pub func: u8,
}

impl Address {
    fn packed(self) -> u64 {
        (self.bus as u64) << 8 | ((self.dev & 0x1f) as u64) << 3 | (self.func & 7) as u64
    }

    /// `0000:bb:dd.f` (the sysfs name).
    pub fn parse(name: &str) -> Option<Address> {
        let rest = name.strip_prefix("0000:")?;
        let (bus, rest) = rest.split_once(':')?;
        let (dev, func) = rest.split_once('.')?;
        Some(Address {
            bus: u8::from_str_radix(bus, 16).ok()?,
            dev: u8::from_str_radix(dev, 16).ok().filter(|d| *d < 32)?,
            func: func.parse().ok().filter(|f| *f < 8)?,
        })
    }
}

/// One BAR as the kernel reports it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bar {
    /// Size in bytes (0: none).
    pub size: u64,
    /// An I/O window (never mappable).
    pub io: bool,
    /// The kernel maps it (page-aligned, at least a page, not only MSI-X structures; or smaller
    /// than a page and alone in its page).
    pub mappable: bool,
    /// Where a memory BAR smaller than a page starts in its page (else 0).
    pub page_offset: u64,
}

/// Facts of the bound device.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Info {
    /// Vendor id.
    pub vendor: u16,
    /// Device id.
    pub device: u16,
    /// Class, subclass, programming interface, revision.
    pub class: [u8; 4],
    /// Entries of its MSI-X table (0: none).
    pub msix_entries: u16,
    /// It has MSI.
    pub msi: bool,
    /// The six BARs.
    pub bars: [Bar; 6],
}

impl Info {
    fn decode(b: &[u8; 112]) -> Info {
        let u16_at = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
        let u64_at = |i: usize| u64::from_le_bytes(b[i..i + 8].try_into().unwrap_or([0; 8]));
        let mut bars = [Bar::default(); 6];
        for (i, bar) in bars.iter_mut().enumerate() {
            let flags = u64_at(24 + i * 16);
            *bar = Bar {
                size: u64_at(16 + i * 16),
                io: flags & 1 != 0,
                mappable: flags & 2 != 0,
                page_offset: flags >> 12 & 0xfff,
            };
        }
        Info {
            vendor: u16_at(0),
            device: u16_at(2),
            class: [b[4], b[5], b[6], b[7]],
            msix_entries: u16_at(12),
            msi: b[14] != 0,
            bars,
        }
    }
}

fn errno(ret: libc::c_long) -> io::Result<u64> {
    if ret < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(ret as u64)
    }
}

/// A bound device.
pub struct Device {
    file: File,
}

impl Device {
    /// Opens the node and binds `at`. `EACCES`: not in the window or no right; `EPERM`: the kernel
    /// keeps the device (or its DMA is not isolated); `EBUSY`: another holder.
    pub fn bind(at: Address) -> io::Result<Device> {
        let device = Device::node()?;
        device.try_bind(at)?;
        Ok(device)
    }

    /// Opens the node without a device: [`Device::try_bind`] gives it one. A driver that stands
    /// by for another one opens early and binds when the device is free - without a path lookup.
    pub fn node() -> io::Result<Device> {
        let file = OpenOptions::new().read(true).write(true).open(NODE)?;
        Ok(Device { file })
    }

    /// Binds `at` to a handle from [`Device::node`]; errors as [`Device::bind`].
    pub fn try_bind(&self, at: Address) -> io::Result<()> {
        self.ioctl(UPCI_BIND, at.packed()).map(|_| ())
    }

    fn ioctl(&self, req: u64, arg: u64) -> io::Result<u64> {
        // SAFETY: `ioctl` on our own descriptor; requests take a plain integer except `UPCI_INFO` and
        // the bridges' (`netz.rs`, `ton.rs`, `block.rs`, `kamera.rs`, `hci.rs`, `wlan.rs`) and `port.rs`'s word string, whose callers pass a live buffer of the size the kernel
        // reads or writes.
        errno(unsafe { libc::syscall(libc::SYS_ioctl, self.file.as_raw_fd(), req, arg) })
    }

    /// Facts of the device.
    pub fn info(&self) -> io::Result<Info> {
        let mut buf = [0u8; 112];
        // SAFETY: the kernel writes exactly 112 bytes into `buf`, which lives across the call.
        errno(unsafe {
            libc::syscall(
                libc::SYS_ioctl,
                self.file.as_raw_fd(),
                UPCI_INFO,
                buf.as_mut_ptr(),
            )
        })?;
        Ok(Info::decode(&buf))
    }

    /// Reads `width` (1, 2, 4) bytes of configuration space at `offset`.
    pub fn config_read(&self, offset: u16, width: u8) -> io::Result<u32> {
        self.ioctl(UPCI_CFG_READ, offset as u64 | (width as u64) << 16)
            .map(|v| v as u32)
    }

    /// Writes the command register (only decode, bus-master and INTx-off bits may change).
    pub fn set_command(&self, value: u16) -> io::Result<()> {
        self.ioctl(UPCI_CFG_WRITE, 4 | 2 << 16 | (value as u64) << 32)
            .map(|_| ())
    }

    /// Writes the 32-bit configuration register at `offset`: the kernel allows only the force-power
    /// register (0xdc) of an Intel USB4 host interface, and there only its force-power bit and DMA
    /// delay (`EPERM` otherwise).
    pub fn config_write32(&self, offset: u16, value: u32) -> io::Result<()> {
        self.ioctl(
            UPCI_CFG_WRITE,
            offset as u64 | 4 << 16 | (value as u64) << 32,
        )
        .map(|_| ())
    }

    /// The capability list: `(offset, id)`.
    pub fn capabilities(&self) -> io::Result<Vec<(u8, u8)>> {
        let mut out = Vec::new();
        if self.config_read(0x06, 2)? & 0x10 == 0 {
            return Ok(out);
        }
        let mut at = (self.config_read(0x34, 1)? & 0xfc) as u8;
        while at != 0 && out.len() < 48 {
            out.push((at, self.config_read(at as u16, 1)? as u8));
            at = (self.config_read(at as u16 + 1, 1)? & 0xfc) as u8;
        }
        Ok(out)
    }

    /// Maps `len` bytes of BAR `index` from `offset` (both rounded out to pages).
    pub fn map_bar(&self, index: usize, offset: u64, len: usize) -> io::Result<Registers> {
        let first = offset & !(PAGE as u64 - 1);
        let span = ((offset - first) as usize + len).div_ceil(PAGE) * PAGE;
        let base = self.map((index as u64) << 40 | first, span)?;
        Ok(Registers {
            base,
            span,
            skip: (offset - first) as usize,
            len,
        })
    }

    pub(crate) fn map(&self, off: u64, len: usize) -> io::Result<*mut u8> {
        // SAFETY: a new shared mapping chosen by the kernel; nothing else lives there. The kernel
        // checks the offset against the device's BARs and buffers.
        let at = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                len,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                self.file.as_raw_fd(),
                off as libc::off_t,
            )
        };
        if at == libc::MAP_FAILED {
            return Err(io::Error::last_os_error());
        }
        Ok(at.cast())
    }

    /// `pages` zeroed pages the device reaches (and nothing else of the machine).
    pub fn dma(&self, pages: usize) -> io::Result<DmaBuffer<'_>> {
        let addr = self.ioctl(UPCI_DMA_ALLOC, pages as u64)?;
        let len = pages * PAGE;
        match self.map(DMA_TAG | addr, len) {
            Ok(base) => Ok(DmaBuffer {
                device: self,
                base,
                len,
                addr,
            }),
            Err(e) => {
                let _ = self.ioctl(UPCI_DMA_FREE, addr);
                Err(e)
            }
        }
    }

    /// `n` message interrupts (MSI-X entries `0..n`, or the one MSI).
    pub fn interrupts(&self, n: usize) -> io::Result<()> {
        self.ioctl(UPCI_IRQ, n as u64).map(|_| ())
    }

    /// The device's single MSI as entry 0, also where it has MSI-X (kernel: `IRQ_MSI`).
    pub fn interrupt_msi(&self) -> io::Result<()> {
        self.ioctl(UPCI_IRQ, 1 | IRQ_MSI).map(|_| ())
    }

    /// The line interrupt of a device without MSI as entry 0 (kernel: `IRQ_LINE`): the line stays
    /// off at the device, the kernel watches its pending bit. `EINVAL`: no line, or the device
    /// cannot switch it off (before PCI 2.3).
    pub fn interrupt_line(&self) -> io::Result<()> {
        self.ioctl(UPCI_IRQ, 1 | IRQ_LINE).map(|_| ())
    }

    /// Waits for an interrupt: the mask of entries that fired since the last call.
    pub fn wait(&self) -> io::Result<u64> {
        let mut b = [0u8; 8];
        (&self.file).read_exact(&mut b)?;
        Ok(u64::from_le_bytes(b))
    }
}

/// One line of a driver process on its error output, in a single write: `eprintln!` writes the pieces of
/// its format one by one, and what another program or the console prints meanwhile stood in the middle of
/// the line (a gate that waits for a driver's line then missed it). Used by [`meldung!`].
pub fn write_line(mut text: String) {
    use std::io::Write;
    text.push('\n');
    let _ = io::stderr().write_all(text.as_bytes());
}

/// `eprintln!` for driver processes: the whole line in one write ([`write_line`]).
#[macro_export]
macro_rules! meldung {
    ($($arg:tt)*) => { $crate::write_line(format!($($arg)*)) };
}

/// Register pages of a BAR.
pub struct Registers {
    base: *mut u8,
    span: usize,
    skip: usize,
    len: usize,
}

macro_rules! access {
    ($read:ident, $write:ident, $t:ty) => {
        /// Volatile read at `offset`; `None` outside the mapping or unaligned.
        pub fn $read(&self, offset: usize) -> Option<$t> {
            let p = self.at(offset, std::mem::size_of::<$t>())?;
            // SAFETY: `at` checked that the access lies inside our live mapping and is aligned.
            Some(unsafe { std::ptr::read_volatile(p as *const $t) })
        }

        /// Volatile write at `offset`; `false` outside the mapping or unaligned.
        pub fn $write(&self, offset: usize, v: $t) -> bool {
            let Some(p) = self.at(offset, std::mem::size_of::<$t>()) else {
                return false;
            };
            // SAFETY: as for the read.
            unsafe { std::ptr::write_volatile(p as *mut $t, v) };
            true
        }
    };
}

impl Registers {
    fn at(&self, offset: usize, width: usize) -> Option<*mut u8> {
        (offset.is_multiple_of(width) && offset.checked_add(width)? <= self.len)
            // SAFETY: inside the mapping (checked above): `skip + offset < span`.
            .then(|| unsafe { self.base.add(self.skip + offset) })
    }

    access!(read8, write8, u8);
    access!(read16, write16, u16);
    access!(read32, write32, u32);

    /// Length of the window in bytes.
    pub fn len(&self) -> usize {
        self.len
    }

    /// Whether the window is empty.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
}

// SAFETY: the mapping belongs to this process for the life of the value and has no state of its
// own; every access is bounds-checked and volatile, so threads may share and move it (a driver
// shares its card's registers with the thread that answers the kernel's requests).
unsafe impl Send for Registers {}
// SAFETY: as above.
unsafe impl Sync for Registers {}

impl Drop for Registers {
    fn drop(&mut self) {
        // SAFETY: our own mapping, never used after this.
        unsafe { libc::munmap(self.base.cast(), self.span) };
    }
}

/// A DMA buffer: mapped here, reachable by the device at [`DmaBuffer::device_address`].
pub struct DmaBuffer<'a> {
    device: &'a Device,
    base: *mut u8,
    len: usize,
    addr: u64,
}

impl DmaBuffer<'_> {
    fn at(&self, offset: usize, width: usize) -> Option<*mut u8> {
        (offset.is_multiple_of(width) && offset.checked_add(width)? <= self.len)
            // SAFETY: inside the mapping (checked above).
            .then(|| unsafe { self.base.add(offset) })
    }

    access!(read8, write8, u8);
    access!(read16, write16, u16);
    access!(read32, write32, u32);
    access!(read64, write64, u64);

    /// The address the device uses for `offset` in the buffer.
    pub fn device_address(&self, offset: usize) -> u64 {
        self.addr + offset as u64
    }

    /// Copies `out.len()` bytes from `offset` (volatile, byte by byte); `false` outside.
    pub fn read_bytes(&self, offset: usize, out: &mut [u8]) -> bool {
        if offset
            .checked_add(out.len())
            .is_none_or(|end| end > self.len)
        {
            return false;
        }
        fence(Ordering::Acquire);
        for (i, b) in out.iter_mut().enumerate() {
            // SAFETY: inside the mapping (checked above).
            *b = unsafe { std::ptr::read_volatile(self.base.add(offset + i)) };
        }
        true
    }

    /// Writes back and drops the cache lines of `offset..offset + len` (device does not snoop).
    pub fn flush(&self, offset: usize, len: usize) -> bool {
        if offset.checked_add(len).is_none_or(|end| end > self.len) {
            return false;
        }
        #[cfg(target_arch = "x86_64")]
        {
            let end = self.base as usize + offset + len;
            let mut a = (self.base as usize + offset) & !63;
            while a < end {
                // SAFETY: the line lies in this buffer's mapping (checked above, rounded down to a
                // line inside the page); clflush only writes the line back and invalidates it.
                unsafe { std::arch::x86_64::_mm_clflush(a as *const u8) };
                a += 64;
            }
            // SAFETY: a fence without memory operands.
            unsafe { std::arch::x86_64::_mm_mfence() };
        }
        #[cfg(not(target_arch = "x86_64"))]
        fence(Ordering::SeqCst);
        true
    }

    /// Copies `data` to `offset` (volatile, byte by byte); `false` outside.
    pub fn write_bytes(&self, offset: usize, data: &[u8]) -> bool {
        if offset
            .checked_add(data.len())
            .is_none_or(|end| end > self.len)
        {
            return false;
        }
        for (i, b) in data.iter().enumerate() {
            // SAFETY: inside the mapping (checked above).
            unsafe { std::ptr::write_volatile(self.base.add(offset + i), *b) };
        }
        fence(Ordering::Release);
        true
    }

    /// Length in bytes.
    pub fn len(&self) -> usize {
        self.len
    }

    /// Whether the buffer is empty.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
}

// SAFETY: as for `Registers`: the pages are this process's own mapping, without state of their
// own; every access is bounds-checked and volatile.
unsafe impl Send for DmaBuffer<'_> {}
// SAFETY: as above.
unsafe impl Sync for DmaBuffer<'_> {}

impl Drop for DmaBuffer<'_> {
    fn drop(&mut self) {
        // SAFETY: our own mapping, never used after this.
        unsafe { libc::munmap(self.base.cast(), self.len) };
        // the kernel takes it out of the device's domain (no mapping holds it any more)
        let _ = self.device.ioctl(UPCI_DMA_FREE, self.addr);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_and_facts_are_read_as_the_kernel_writes_them() {
        let a = Address::parse("0000:00:03.0").unwrap();
        assert_eq!(
            a,
            Address {
                bus: 0,
                dev: 3,
                func: 0
            }
        );
        assert_eq!(a.packed(), 3 << 3);
        assert_eq!(
            Address::parse("0000:1f:1f.7").unwrap().packed(),
            0x1f << 8 | 0x1f << 3 | 7
        );
        for bad in ["00:03.0", "0000:00:20.0", "0000:00:03.8", "0000:zz:03.0"] {
            assert_eq!(Address::parse(bad), None, "{bad}");
        }
        let mut b = [0u8; 112];
        b[0..2].copy_from_slice(&0x1af4u16.to_le_bytes());
        b[2..4].copy_from_slice(&0x1044u16.to_le_bytes());
        b[4] = 0xff;
        b[12..14].copy_from_slice(&2u16.to_le_bytes());
        b[14] = 0;
        b[16 + 4 * 16..24 + 4 * 16].copy_from_slice(&0x4000u64.to_le_bytes());
        b[24 + 4 * 16] = 2;
        b[16 + 16..24 + 16].copy_from_slice(&0x1000u64.to_le_bytes());
        let info = Info::decode(&b);
        assert_eq!(
            (
                info.vendor,
                info.device,
                info.class[0],
                info.msix_entries,
                info.msi
            ),
            (0x1af4, 0x1044, 0xff, 2, false)
        );
        assert_eq!(
            info.bars[4],
            Bar {
                size: 0x4000,
                io: false,
                mappable: true,
                page_offset: 0
            }
        );
        assert_eq!(
            info.bars[1],
            Bar {
                size: 0x1000,
                io: false,
                mappable: false,
                page_offset: 0
            }
        );
    }

    #[test]
    fn a_bar_smaller_than_a_page_says_where_it_starts() {
        // BAR 2: 256 bytes at 0x100 in its page, mappable (an RTL8139's registers)
        let mut b = [0u8; 112];
        b[48..56].copy_from_slice(&0x100u64.to_le_bytes());
        b[56..64].copy_from_slice(&(2u64 | 0x100 << 12).to_le_bytes());
        let bar = Info::decode(&b).bars[2];
        assert_eq!(
            (bar.size, bar.io, bar.mappable, bar.page_offset),
            (0x100, false, true, 0x100)
        );
    }

    #[test]
    fn a_device_is_found_by_its_ids_in_a_sysfs_tree() {
        let dir = std::env::temp_dir().join(format!("ultar-hal-pci-{}", std::process::id()));
        for (name, v, d) in [
            ("0000:00:04.0", "0x8086", "0x100e"),
            ("0000:00:03.0", "0x1af4", "0x1044"),
            ("0000:ad:00.1", "0x8086", "0x57b0"),
            ("0000:ad:00.0", "0x8086", "0x57b0"),
        ] {
            let at = dir.join(name);
            std::fs::create_dir_all(&at).unwrap();
            std::fs::write(at.join("vendor"), format!("{v}\n")).unwrap();
            std::fs::write(at.join("device"), format!("{d}\n")).unwrap();
        }
        assert_eq!(
            find_in(&dir, 0x1af4, 0x1044),
            Some(Address {
                bus: 0,
                dev: 3,
                func: 0
            })
        );
        assert_eq!(find_in(&dir, 0x1af4, 0x1005), None);
        let port = |func| Address {
            bus: 0xad,
            dev: 0,
            func,
        };
        assert_eq!(all_in(&dir, 0x8086, 0x57b0), vec![port(0), port(1)]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
