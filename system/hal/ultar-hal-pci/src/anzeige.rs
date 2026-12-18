//! The display bridge of a device handle (kernel: `svcdev/pci/anzeige.rs`): the driver process of a
//! display device maps the kernel's picture memory (the console, the start page and `/dev/fb0` draw
//! into it), hands over the modes and the EDID, learns which mode the console wants and reports what
//! it shows.

use crate::{Device, DmaBuffer, Registers, DMA_TAG, PAGE};
use std::io;

const UPCI_FB_ATTACH: u64 = 0x5550_431f;
const UPCI_FB_MODES: u64 = 0x5550_4320;
const UPCI_FB_WANT: u64 = 0x5550_4321;
const UPCI_FB_SHOWN: u64 = 0x5550_4322;
/// Most modes the kernel takes.
pub const FB_MODES_MAX: usize = 16;
/// Longest EDID the kernel takes.
pub const FB_EDID_MAX: usize = 1024;

/// `[count, EDID length, count × (width, height), EDID]` as the kernel reads it; `None` with no
/// mode, too many modes or too long an EDID.
pub fn modes_record(modes: &[(u32, u32)], edid: &[u8]) -> Option<Vec<u8>> {
    if modes.is_empty() || modes.len() > FB_MODES_MAX || edid.len() > FB_EDID_MAX {
        return None;
    }
    let mut out = Vec::with_capacity(8 + modes.len() * 8 + edid.len());
    out.extend_from_slice(&(modes.len() as u32).to_le_bytes());
    out.extend_from_slice(&(edid.len() as u32).to_le_bytes());
    for (w, h) in modes {
        out.extend_from_slice(&w.to_le_bytes());
        out.extend_from_slice(&h.to_le_bytes());
    }
    out.extend_from_slice(edid);
    Some(out)
}

/// The kernel's answer to `UPCI_FB_ATTACH`: device address and pages kept.
pub fn split_attach(v: u64) -> (u64, usize) {
    (v & ((1 << 48) - 1), (v >> 48) as usize)
}

/// The kernel's answer to `UPCI_FB_WANT`: width, height and serial (`None`: no wish yet).
pub fn decode_want(v: u64) -> Option<(u32, u32, u32)> {
    (v >> 32 != 0).then_some((
        (v & 0xffff) as u32,
        (v >> 16 & 0xffff) as u32,
        (v >> 32) as u32,
    ))
}

impl Device {
    /// Takes the picture memory of the display (`pages` wished; a restarted driver gets the one the
    /// kernel kept, whatever it asks) and maps it here.
    pub fn fb_attach(&self, pages: usize) -> io::Result<DmaBuffer<'_>> {
        let (addr, kept) = split_attach(self.ioctl(UPCI_FB_ATTACH, pages as u64)?);
        let len = kept * PAGE;
        let base = self.map(DMA_TAG | addr, len)?;
        Ok(DmaBuffer {
            device: self,
            base,
            len,
            addr,
        })
    }

    /// Hands over the modes (the wished one first) and the EDID. `EBUSY` while a program uses the
    /// screen (the kernel does not take it from the firmware then): ask again later.
    pub fn fb_modes(&self, modes: &[(u32, u32)], edid: &[u8]) -> io::Result<()> {
        let rec =
            modes_record(modes, edid).ok_or_else(|| io::Error::from_raw_os_error(libc::EINVAL))?;
        self.ioctl(UPCI_FB_MODES, rec.as_ptr() as u64).map(|_| ())
    }

    /// The mode the console wants: width, height and a serial that changes with every wish.
    pub fn fb_want(&self) -> io::Result<Option<(u32, u32, u32)>> {
        self.ioctl(UPCI_FB_WANT, 0).map(decode_want)
    }

    /// Reports the mode shown (0 × 0: none) and the frames sent so far.
    pub fn fb_shown(&self, mode: (u32, u32), frames: u32) -> io::Result<()> {
        let arg =
            u64::from(mode.0 & 0xffff) | u64::from(mode.1 & 0xffff) << 16 | u64::from(frames) << 32;
        self.ioctl(UPCI_FB_SHOWN, arg).map(|_| ())
    }
}

impl DmaBuffer<'_> {
    /// Hash of `len` bytes from `offset` (8-byte volatile reads; a picture drawn into meanwhile
    /// only costs one more transfer). `None` outside the buffer or unaligned.
    pub fn hash(&self, offset: usize, len: usize) -> Option<u64> {
        if !offset.is_multiple_of(8)
            || !len.is_multiple_of(4)
            || offset.checked_add(len)? > self.len
        {
            return None;
        }
        let mut hash = 0xcbf2_9ce4_8422_2325u64;
        let mut mix = |v: u64| {
            hash = (hash ^ v)
                .wrapping_mul(0x9e37_79b9_7f4a_7c15)
                .rotate_left(29)
        };
        for i in 0..len / 8 {
            // SAFETY: inside the mapping (checked above), 8-byte aligned from an aligned start.
            mix(unsafe { std::ptr::read_volatile(self.base.add(offset + i * 8).cast::<u64>()) });
        }
        if len % 8 == 4 {
            // SAFETY: the last four bytes, inside the mapping.
            mix(u64::from(unsafe {
                std::ptr::read_volatile(self.base.add(offset + len - 4).cast::<u32>())
            }));
        }
        Some(hash)
    }
}

impl DmaBuffer<'_> {
    /// Copies `len` bytes from `offset` to the same offset of the device memory `dst` (a picture
    /// memory into a BAR's framebuffer of the same layout; 8-byte volatile accesses). `false`
    /// outside either or unaligned.
    pub fn copy_to(&self, dst: &Registers, offset: usize, len: usize) -> bool {
        let end = offset.checked_add(len);
        if !offset.is_multiple_of(8)
            || !len.is_multiple_of(8)
            || end.is_none_or(|e| e > self.len || e > dst.len)
        {
            return false;
        }
        for i in (0..len).step_by(8) {
            // SAFETY: inside both mappings (checked above), 8-byte aligned (page-aligned starts).
            unsafe {
                let v = std::ptr::read_volatile(self.base.add(offset + i).cast::<u64>());
                std::ptr::write_volatile(dst.base.add(dst.skip + offset + i).cast::<u64>(), v);
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_and_wishes_are_laid_out_as_the_kernel_reads_them() {
        let r = modes_record(&[(1280, 800), (640, 480)], &[0, 0xff]).unwrap();
        assert_eq!(&r[..8], &[2, 0, 0, 0, 2, 0, 0, 0]);
        assert_eq!(&r[8..12], &1280u32.to_le_bytes());
        assert_eq!(&r[20..24], &480u32.to_le_bytes());
        assert_eq!(&r[24..], &[0, 0xff]);
        assert_eq!(modes_record(&[], &[]), None);
        assert_eq!(modes_record(&[(640, 480); 17], &[]), None);
        assert_eq!(modes_record(&[(640, 480)], &[0; 1025]), None);
        assert_eq!(split_attach(0x1234_5000 | 2048 << 48), (0x1234_5000, 2048));
        assert_eq!(decode_want(0), None);
        assert_eq!(
            decode_want(1024 | 768 << 16 | 3 << 32),
            Some((1024, 768, 3))
        );
    }
}
