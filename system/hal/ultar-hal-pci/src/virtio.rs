//! virtio 1.x over a device handle: the modern PCI transport (capabilities, feature negotiation)
//! and split virtqueues whose memory is DMA buffers of the handle. For drivers in user mode
//! (docs/archiv/integration/pci-griff.md). Everything the device reports – queue sizes, notification
//! offsets, used elements – is checked before it is used as an index or a length.

use crate::{Device, DmaBuffer, Registers};
use std::io;
use std::sync::atomic::{fence, Ordering};
use std::time::Duration;

/// Device status bits (virtio 1.2 §2.1).
pub mod status {
    #![allow(missing_docs)]
    pub const ACKNOWLEDGE: u8 = 1;
    pub const DRIVER: u8 = 2;
    pub const DRIVER_OK: u8 = 4;
    pub const FEATURES_OK: u8 = 8;
    pub const NEEDS_RESET: u8 = 64;
    pub const FAILED: u8 = 128;
}

/// Offsets in the common configuration structure (§4.1.4.3).
mod common {
    pub const DEVICE_FEATURE_SELECT: usize = 0x00;
    pub const DEVICE_FEATURE: usize = 0x04;
    pub const DRIVER_FEATURE_SELECT: usize = 0x08;
    pub const DRIVER_FEATURE: usize = 0x0c;
    pub const MSIX_CONFIG: usize = 0x10;
    pub const STATUS: usize = 0x14;
    pub const CONFIG_GENERATION: usize = 0x15;
    pub const QUEUE_SELECT: usize = 0x16;
    pub const QUEUE_SIZE: usize = 0x18;
    pub const QUEUE_MSIX: usize = 0x1a;
    pub const QUEUE_ENABLE: usize = 0x1c;
    pub const QUEUE_NOTIFY_OFF: usize = 0x1e;
    pub const QUEUE_DESC: usize = 0x20;
    pub const QUEUE_DRIVER: usize = 0x28;
    pub const QUEUE_DEVICE: usize = 0x30;
    pub const LEN: usize = 0x38;
}

/// The device follows virtio 1.x.
pub const VERSION_1: u64 = 1 << 32;
/// The device's DMA goes through the platform's IOMMU.
pub const ACCESS_PLATFORM: u64 = 1 << 33;
/// "No MSI-X entry".
pub const NO_VECTOR: u16 = 0xffff;
/// Largest queue this code lays out.
pub const MAX_QUEUE: u16 = 256;

/// The features to accept from what the device offers: `VERSION_1` is required, the IOMMU bit is
/// taken when offered, of the rest only what the driver `wanted`.
pub fn choose_features(offered: u64, wanted: u64) -> Option<u64> {
    (offered & VERSION_1 != 0).then_some(offered & (VERSION_1 | ACCESS_PLATFORM | wanted))
}

/// Looks at a configuration the device may change at any moment until its `generation` was the same
/// before and after `read`; a device whose generation never rests gets its last value.
pub fn settled<T>(mut generation: impl FnMut() -> u8, mut read: impl FnMut() -> T) -> T {
    let mut before = generation();
    for _ in 0..100 {
        let value = read();
        let after = generation();
        if after == before {
            return value;
        }
        before = after;
    }
    read()
}

/// A virtio structure a vendor capability points at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cap {
    /// `cfg_type`: 1 common, 2 notify, 3 ISR, 4 device.
    pub kind: u8,
    /// BAR index (below 6).
    pub bar: u8,
    /// Offset and length in the BAR.
    pub offset: u32,
    #[allow(missing_docs)]
    pub length: u32,
    /// Notify only: the queue notification multiplier.
    pub multiplier: u32,
}

/// Decodes the 20 bytes of a vendor capability (§4.1.4); `None` if it is none of virtio's.
pub fn decode_cap(b: &[u8; 20]) -> Option<Cap> {
    if b[0] != 0x09 || b[2] < 16 || b[4] >= 6 {
        return None;
    }
    let u32_at = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    let multiplier = if b[3] == 2 && b[2] >= 20 {
        u32_at(16)
    } else {
        0
    };
    Some(Cap {
        kind: b[3],
        bar: b[4],
        offset: u32_at(8),
        length: u32_at(12),
        multiplier,
    })
}

/// Where the three parts of a split virtqueue of `size` entries lie in its memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    #[allow(missing_docs)]
    pub size: u16,
    /// Offsets of the available and the used ring (the descriptor table starts at 0).
    pub avail: usize,
    #[allow(missing_docs)]
    pub used: usize,
    /// Bytes of the whole queue.
    pub bytes: usize,
}

impl Layout {
    /// The layout for a queue of `size` entries: a power of two up to [`MAX_QUEUE`].
    pub fn new(size: u16) -> Option<Layout> {
        if size == 0 || !size.is_power_of_two() || size > MAX_QUEUE {
            return None;
        }
        let n = size as usize;
        let avail = 16 * n;
        let used = (avail + 6 + 2 * n).next_multiple_of(4);
        Some(Layout {
            size,
            avail,
            used,
            bytes: used + 6 + 8 * n,
        })
    }

    fn avail_entry(&self, slot: u16) -> usize {
        self.avail + 4 + 2 * (slot % self.size) as usize
    }

    fn used_entry(&self, slot: u16) -> usize {
        self.used + 4 + 8 * (slot % self.size) as usize
    }
}

/// A used element as the device reports it, checked: the descriptor must exist and the length
/// must fit the buffer the driver offered.
pub fn check_used(size: u16, id: u32, len: u32, max_len: u32) -> Option<(u16, u32)> {
    (id < size as u32 && len <= max_len).then_some((id as u16, len))
}

/// One split virtqueue. The driver owns the descriptors: [`Queue::offer`] fills descriptor `i`
/// and makes it available, [`Queue::next_used`] says which the device finished.
pub struct Queue<'a> {
    layout: Layout,
    mem: DmaBuffer<'a>,
    notify: Registers,
    avail_idx: u16,
    used_seen: u16,
}

impl Queue<'_> {
    /// Entries of the queue.
    pub fn size(&self) -> u16 {
        self.layout.size
    }

    /// Makes descriptor `i` available: `len` bytes at the device address `addr`, written by the
    /// device (`device_writes`) or read by it.
    pub fn offer(&mut self, i: u16, addr: u64, len: u32, device_writes: bool) {
        let d = 16 * (i % self.layout.size) as usize;
        self.mem.write64(d, addr);
        self.mem.write32(d + 8, len);
        self.mem.write16(d + 12, if device_writes { 2 } else { 0 });
        self.mem.write16(d + 14, 0);
        self.mem.write16(self.layout.avail_entry(self.avail_idx), i);
        self.avail_idx = self.avail_idx.wrapping_add(1);
    }

    /// Makes a chain of two descriptors available (a request whose first part the device reads
    /// or writes and whose second part it writes or reads): `first` leads to `second`. Each part
    /// is `(descriptor, device address, length, device writes)`.
    pub fn offer_pair(&mut self, first: (u16, u64, u32, bool), second: (u16, u64, u32, bool)) {
        let size = self.layout.size;
        for ((i, addr, len, writes), next) in [(first, Some(second.0)), (second, None)] {
            let d = 16 * (i % size) as usize;
            self.mem.write64(d, addr);
            self.mem.write32(d + 8, len);
            let flags = if writes { 2 } else { 0 } | next.is_some() as u16;
            self.mem.write16(d + 12, flags);
            self.mem.write16(d + 14, next.map_or(0, |n| n % size));
        }
        self.mem
            .write16(self.layout.avail_entry(self.avail_idx), first.0 % size);
        self.avail_idx = self.avail_idx.wrapping_add(1);
    }

    /// Publishes what was offered and tells the device.
    pub fn kick(&self) {
        fence(Ordering::SeqCst);
        self.mem.write16(self.layout.avail + 2, self.avail_idx);
        fence(Ordering::SeqCst);
        self.notify.write16(0, 0);
    }

    /// The next element the device finished: descriptor and length (at most `max_len`). An
    /// element that names no descriptor, is longer than `max_len` or a device that claims more
    /// than one queue length at once is an error: the device is not to be trusted any more.
    pub fn next_used(&mut self, max_len: u32) -> io::Result<Option<(u16, u32)>> {
        fence(Ordering::SeqCst);
        let used_idx = self
            .mem
            .read16(self.layout.used + 2)
            .unwrap_or(self.used_seen);
        if used_idx == self.used_seen {
            return Ok(None);
        }
        if used_idx.wrapping_sub(self.used_seen) > self.layout.size {
            return Err(io::Error::other("geraet meldet mehr als eine ringlaenge"));
        }
        let e = self.layout.used_entry(self.used_seen);
        let id = self.mem.read32(e).unwrap_or(u32::MAX);
        let len = self.mem.read32(e + 4).unwrap_or(u32::MAX);
        let Some(used) = check_used(self.layout.size, id, len, max_len) else {
            return Err(io::Error::other(format!(
                "ungueltige meldung des geraets: id {id} laenge {len}"
            )));
        };
        self.used_seen = self.used_seen.wrapping_add(1);
        Ok(Some(used))
    }
}

/// The modern PCI transport of one device.
pub struct Transport<'a> {
    dev: &'a Device,
    common: Registers,
    notify: Cap,
    device: Option<Cap>,
}

fn other(text: &str) -> io::Error {
    io::Error::other(text.to_string())
}

impl<'a> Transport<'a> {
    /// Finds the virtio structures of `dev` and maps the common configuration.
    pub fn open(dev: &'a Device) -> io::Result<Transport<'a>> {
        let mut caps = Vec::new();
        for (at, id) in dev.capabilities()? {
            if id != 0x09 {
                continue;
            }
            let mut b = [0u8; 20];
            for (i, byte) in b.iter_mut().enumerate() {
                *byte = dev.config_read(at as u16 + i as u16, 1)? as u8;
            }
            caps.extend(decode_cap(&b));
        }
        let find = |kind: u8| caps.iter().copied().find(|c| c.kind == kind);
        let cc = find(1).ok_or_else(|| other("keine virtio-faehigkeit common"))?;
        let notify = find(2).ok_or_else(|| other("keine virtio-faehigkeit notify"))?;
        let common = dev.map_bar(cc.bar as usize, cc.offset as u64, common::LEN)?;
        Ok(Transport {
            dev,
            common,
            notify,
            device: find(4),
        })
    }

    /// Resets the device and agrees on features: `VERSION_1` plus what of `wanted` it offers.
    pub fn negotiate(&self, wanted: u64) -> io::Result<u64> {
        let c = &self.common;
        self.reset();
        c.write8(common::STATUS, status::ACKNOWLEDGE | status::DRIVER);
        let mut offered = 0u64;
        for word in 0..2u32 {
            c.write32(common::DEVICE_FEATURE_SELECT, word);
            offered |= (c.read32(common::DEVICE_FEATURE).unwrap_or(0) as u64) << (32 * word);
        }
        let Some(features) = choose_features(offered, wanted) else {
            c.write8(common::STATUS, status::FAILED);
            return Err(io::Error::other(format!(
                "geraet ohne VERSION_1 (merkmale {offered:#x})"
            )));
        };
        for word in 0..2u32 {
            c.write32(common::DRIVER_FEATURE_SELECT, word);
            c.write32(common::DRIVER_FEATURE, (features >> (32 * word)) as u32);
        }
        c.write8(
            common::STATUS,
            status::ACKNOWLEDGE | status::DRIVER | status::FEATURES_OK,
        );
        if self.status() & status::FEATURES_OK == 0 {
            return Err(other("geraet nimmt die merkmale nicht an"));
        }
        Ok(features)
    }

    /// Memory decode, bus mastering and `n` message interrupts (MSI-X entries `0..n`); the
    /// configuration-change message goes to entry `config` (`NO_VECTOR`: none).
    pub fn messages(&self, n: usize, config: u16) -> io::Result<()> {
        let cmd = self.dev.config_read(0x04, 2)? as u16;
        self.dev.set_command(cmd | 1 << 1 | 1 << 2 | 1 << 10)?;
        self.dev.interrupts(n)?;
        self.common.write16(common::MSIX_CONFIG, config);
        if config != NO_VECTOR && self.common.read16(common::MSIX_CONFIG) != Some(config) {
            return Err(other(
                "geraet nimmt den msi-x-eintrag der konfiguration nicht an",
            ));
        }
        Ok(())
    }

    /// Sets up queue `index` with at most `max` entries, its message on MSI-X entry `entry`.
    pub fn queue(&self, index: u16, max: u16, entry: u16) -> io::Result<Queue<'a>> {
        let c = &self.common;
        c.write16(common::QUEUE_SELECT, index);
        let offered = c.read16(common::QUEUE_SIZE).unwrap_or(0);
        // the largest power of two both sides take
        let size = if offered == 0 {
            0
        } else {
            1 << (15 - offered.min(max).min(MAX_QUEUE).leading_zeros())
        };
        let layout = Layout::new(size).ok_or_else(|| {
            io::Error::other(format!("warteschlange {index} der groesse {offered}"))
        })?;
        c.write16(common::QUEUE_SIZE, size);
        c.write16(common::QUEUE_MSIX, entry);
        if entry != NO_VECTOR && c.read16(common::QUEUE_MSIX) != Some(entry) {
            return Err(other(
                "geraet nimmt den msi-x-eintrag der warteschlange nicht an",
            ));
        }
        let mem = self.dev.dma(layout.bytes.div_ceil(4096))?;
        for (field, offset) in [
            (common::QUEUE_DESC, 0),
            (common::QUEUE_DRIVER, layout.avail),
            (common::QUEUE_DEVICE, layout.used),
        ] {
            let a = mem.device_address(offset);
            c.write32(field, a as u32);
            c.write32(field + 4, (a >> 32) as u32);
        }
        let at =
            c.read16(common::QUEUE_NOTIFY_OFF).unwrap_or(0) as u64 * self.notify.multiplier as u64;
        if at + 2 > self.notify.length as u64 {
            return Err(other("benachrichtigung ausserhalb ihres fensters"));
        }
        let notify =
            self.dev
                .map_bar(self.notify.bar as usize, self.notify.offset as u64 + at, 2)?;
        c.write16(common::QUEUE_ENABLE, 1);
        Ok(Queue {
            layout,
            mem,
            notify,
            avail_idx: 0,
            used_seen: 0,
        })
    }

    /// The device may run (`DRIVER_OK`).
    pub fn ready(&self) {
        self.common.write8(
            common::STATUS,
            status::ACKNOWLEDGE | status::DRIVER | status::FEATURES_OK | status::DRIVER_OK,
        );
    }

    /// The status byte.
    pub fn status(&self) -> u8 {
        self.common.read8(common::STATUS).unwrap_or(status::FAILED)
    }

    /// Resets the device and waits (up to a second) until it says so.
    pub fn reset(&self) -> bool {
        self.common.write8(common::STATUS, 0);
        for _ in 0..1000 {
            if self.common.read8(common::STATUS) == Some(0) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        false
    }

    /// Reads fields of the device-specific configuration that belong together with `read`: a value
    /// wider than 32 bits, or several fields (§2.5.1, [`settled`]).
    pub fn config<T>(&self, read: impl FnMut() -> T) -> T {
        settled(
            || self.common.read8(common::CONFIG_GENERATION).unwrap_or(0),
            read,
        )
    }

    /// Maps the device-specific configuration (`len` bytes of it).
    pub fn device_config(&self, len: usize) -> io::Result<Registers> {
        let cap = self
            .device
            .ok_or_else(|| other("keine virtio-faehigkeit device"))?;
        if len > cap.length as usize {
            return Err(other("geraetekonfiguration kuerzer als erwartet"));
        }
        self.dev.map_bar(cap.bar as usize, cap.offset as u64, len)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_between_two_halves_is_read_again() {
        use std::cell::Cell;
        let (old, new) = (0x0000_0000_ffff_fff0u64, 0x0000_0001_0000_0000u64);
        for at in 0..8 {
            let reads = Cell::new(0);
            let value = || {
                reads.set(reads.get() + 1);
                if reads.get() > at {
                    (1, new)
                } else {
                    (0, old)
                }
            };
            let seen = settled(
                || value().0,
                || value().1 & 0xffff_ffff | value().1 >> 32 << 32,
            );
            assert!(
                seen == old || seen == new,
                "changed after {at} reads: {seen:#x}"
            );
        }
        // a generation that never rests: an answer all the same
        let n = Cell::new(0u8);
        let generation = || {
            n.set(n.get().wrapping_add(1));
            n.get()
        };
        assert_eq!(settled(generation, || 7), 7);
    }

    #[test]
    fn features_need_version_1_and_keep_only_what_the_driver_wants() {
        assert_eq!(choose_features(1 << 5, 1 << 5), None);
        assert_eq!(
            choose_features(VERSION_1 | 1 << 5 | 1 << 15, 1 << 5),
            Some(VERSION_1 | 1 << 5)
        );
        assert_eq!(
            choose_features(VERSION_1 | ACCESS_PLATFORM | 1 << 34, 0),
            Some(VERSION_1 | ACCESS_PLATFORM)
        );
    }

    #[test]
    fn layouts_and_used_elements_are_checked() {
        let l = Layout::new(8).unwrap();
        assert_eq!((l.avail, l.used, l.bytes), (128, 152, 222));
        assert_eq!(Layout::new(256).unwrap().bytes.div_ceil(4096), 2);
        assert_eq!(Layout::new(512), None);
        assert_eq!(Layout::new(6), None);
        assert_eq!(check_used(8, 7, 2048, 2048), Some((7, 2048)));
        assert_eq!(check_used(8, 8, 1, 2048), None);
        assert_eq!(check_used(8, 0, 2049, 2048), None);
    }

    #[test]
    fn capabilities_of_other_vendors_and_bad_bars_are_refused() {
        let mut b = [0u8; 20];
        b[..5].copy_from_slice(&[0x09, 0, 20, 2, 4]);
        b[16..20].copy_from_slice(&4u32.to_le_bytes());
        assert_eq!(
            decode_cap(&b).map(|c| (c.kind, c.bar, c.multiplier)),
            Some((2, 4, 4))
        );
        b[4] = 6;
        assert_eq!(decode_cap(&b), None);
        b[4] = 4;
        b[0] = 0x11;
        assert_eq!(decode_cap(&b), None);
    }
}
