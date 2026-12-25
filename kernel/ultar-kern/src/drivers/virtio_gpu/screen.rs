//! One display: its picture memory, its resource on the host, and what of the picture was sent.

use super::damage;
use super::device::{Answer, Device, F_EDID, HDR};
use crate::driver::Result;
use crate::efi::Framebuffer;
use crate::mem::PAGE;
use alloc::format;
use alloc::vec::Vec;
use core::ptr::read_volatile;
use spin::Mutex;

const EDID_MAX: usize = 1024;
const EDID_BLOCK: usize = 128;

const WIDTH_MIN: u32 = 320;
const HEIGHT_MIN: u32 = 200;
const SIDE_MAX: u32 = 4096;
/// Most picture memory ever asked for (3840x2160 fits), and never more than this share of RAM.
const BACKING_MAX_BYTES: u64 = 32 << 20;
const BACKING_RAM_SHARE: u64 = 8;
/// Mode used when the device names none that makes sense.
const FALLBACK_MODE: (u32, u32) = (1280, 800);
/// Lines per band of the comparison.
pub(super) const BAND_ROWS: u32 = 16;
pub(super) const BANDS_MAX: usize = (SIDE_MAX / BAND_ROWS) as usize;
/// More changed runs of bands than this are sent as one rectangle around all of them.
const RUNS_MAX: usize = 8;

const MODES: &[(u32, u32)] = &[
    (640, 480),
    (800, 600),
    (1024, 768),
    (1280, 720),
    (1280, 800),
    (1280, 1024),
    (1366, 768),
    (1440, 900),
    (1600, 900),
    (1680, 1050),
    (1920, 1080),
    (1920, 1200),
    (2560, 1440),
    (3840, 2160),
];

pub(super) fn bytes_of(mode: (u32, u32)) -> u64 {
    u64::from(mode.0) * u64::from(mode.1) * 4
}

pub(super) fn sane(mode: (u32, u32)) -> bool {
    (WIDTH_MIN..=SIDE_MAX).contains(&mode.0) && (HEIGHT_MIN..=SIDE_MAX).contains(&mode.1)
}

/// Picture memory (first byte, size) of both displays: contiguous, identity-mapped RAM that is never given back – a program
/// may have it mapped, and the next start uses it again.
static KEPT: Mutex<[Option<(u64, u64)>; 2]> = Mutex::new([None; 2]);

/// The display's EDID as the device reported it (`len` 0: none).
struct Edid {
    bytes: [u8; EDID_MAX],
    len: usize,
}

/// Hash of every band as last sent; `fresh`: nothing was sent yet in this mode; when the whole picture was last compared (ms).
struct Sent {
    hashes: [u64; BANDS_MAX],
    fresh: bool,
    whole_at: u64,
}

pub(super) struct Screen {
    /// Its frame buffer device: 0 `/dev/fb0`, 1 `/dev/fb1`.
    n: usize,
    /// The device's number of it.
    pub(super) scanout: u32,
    /// Picture memory and its size.
    base: u64,
    bytes: u64,
    /// Resource shown now (0: none) and its size.
    resource: u32,
    pub(super) mode: (u32, u32),
    /// Size the host would like (its window), as last read.
    pub(super) preferred: (u32, u32),
    edid: Edid,
    sent: Sent,
}

impl Screen {
    pub(super) fn new(n: usize, scanout: u32, preferred: Option<(u32, u32)>) -> Screen {
        Screen {
            n,
            scanout,
            base: 0,
            bytes: 0,
            resource: 0,
            mode: (0, 0),
            preferred: preferred.unwrap_or(FALLBACK_MODE),
            edid: Edid { bytes: [0; EDID_MAX], len: 0 },
            sent: Sent { hashes: [0; BANDS_MAX], fresh: true, whole_at: 0 },
        }
    }

    /// Takes picture memory for `wish` bytes if it can be had, else for a smaller mode; bounded by
    /// [`BACKING_MAX_BYTES`] and a share of the RAM.
    pub(super) fn memory(&mut self, dev: &Device, wish: u64) -> Result<()> {
        let mut kept = KEPT.lock();
        let limit = BACKING_MAX_BYTES.min(crate::mem::total_bytes() / BACKING_RAM_SHARE);
        let sizes = [wish, bytes_of((1920, 1080)), bytes_of((1280, 800)), bytes_of((1024, 768)), bytes_of((640, 480))];
        let mut tried = u64::MAX;
        for bytes in sizes {
            if kept[self.n].is_some() || bytes > limit || bytes >= tried {
                continue;
            }
            tried = bytes;
            let pages = bytes.div_ceil(PAGE);
            kept[self.n] = crate::iommu::dma_alloc(dev.dma(), pages as usize).map(|base| (base, pages * PAGE));
        }
        (self.base, self.bytes) = kept[self.n].ok_or("no memory for the picture")?;
        Ok(())
    }

    pub(super) fn memory_mb(&self) -> u64 {
        self.bytes >> 20
    }

    /// Reads its EDID (kept only if it looks like one).
    pub(super) fn read_edid(&mut self, dev: &mut Device) -> Answer<()> {
        self.edid.len = 0;
        if !dev.has(F_EDID) {
            return Ok(());
        }
        let size = (dev.get_edid(self.scanout)? as usize).min(EDID_MAX);
        if size < EDID_BLOCK || !size.is_multiple_of(EDID_BLOCK) {
            return Ok(());
        }
        dev.copy(HDR + 8, &mut self.edid.bytes[..size]);
        if self.edid.bytes[..8] == [0, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0] {
            // the base block names its extension blocks; the device pads to its buffer size
            self.edid.len = size.min((1 + usize::from(self.edid.bytes[126])) * EDID_BLOCK);
        }
        Ok(())
    }

    pub(super) fn edid(&self) -> Option<Vec<u8>> {
        (self.edid.len > 0).then(|| self.edid.bytes[..self.edid.len].to_vec())
    }

    pub(super) fn edid_len(&self) -> usize {
        self.edid.len
    }

    fn fits(&self, mode: (u32, u32)) -> bool {
        sane(mode) && bytes_of(mode) <= self.bytes
    }

    /// Modes offered: the host's wish first, then the usual ones that fit the picture memory.
    pub(super) fn modes(&self) -> Vec<(u32, u32)> {
        let mut list = Vec::new();
        if self.fits(self.preferred) {
            list.push(self.preferred);
        }
        list.extend(MODES.iter().copied().filter(|m| self.fits(*m) && *m != self.preferred));
        list
    }

    /// Shows a resource of size `mode`. On failure the picture shown before stays.
    pub(super) fn set_mode(&mut self, dev: &mut Device, mode: (u32, u32)) -> Result<()> {
        if !self.fits(mode) {
            return Err(format!("{}x{} does not fit the picture memory ({} MB)", mode.0, mode.1, self.memory_mb()));
        }
        if self.resource != 0 && self.mode == mode {
            return Ok(());
        }
        let old = self.resource;
        self.show(dev, mode)?;
        if old != 0 {
            if let Err(e) = dev.unref(old) {
                crate::kprintln!("[virtio-gpu] old resource {old} not released: {e}");
            }
        }
        // the old picture has another line length: start black (the console redraws itself)
        // SAFETY: `fits`: the mode's bytes lie in the picture memory owned by this driver.
        unsafe { core::ptr::write_bytes(self.base as *mut u8, 0, bytes_of(mode) as usize) };
        Ok(())
    }

    /// A new resource of size `mode` with the picture memory behind it, on this display.
    fn show(&mut self, dev: &mut Device, mode: (u32, u32)) -> Result<()> {
        // two numbers for each display, in turn
        let first = 1 + 2 * self.n as u32;
        let id = if self.resource == first { first + 1 } else { first };
        dev.create(id, mode).map_err(|e| format!("create {}x{}: {e}", mode.0, mode.1))?;
        // `fits`: at most BACKING_MAX_BYTES, far below 4 GiB
        let memory = (self.base, bytes_of(mode) as u32);
        if let Err(e) = dev.attach(id, memory).and_then(|()| dev.show(self.scanout, id, mode)) {
            let _ = dev.unref(id);
            return Err(format!("show {}x{}: {e}", mode.0, mode.1));
        }
        (self.resource, self.mode, self.sent.fresh) = (id, mode, true);
        Ok(())
    }

    /// The device was started again and knows nothing: the same picture in the same mode.
    pub(super) fn show_again(&mut self, dev: &mut Device) -> Result<()> {
        self.resource = 0;
        self.show(dev, self.mode)
    }

    /// Takes the picture off the display.
    pub(super) fn dark(&mut self, dev: &mut Device) -> Answer<()> {
        let old = core::mem::take(&mut self.resource);
        dev.show(self.scanout, 0, (0, 0))?;
        dev.unref(old)
    }

    /// Nothing that was sent is known to be on the screen.
    pub(super) fn sent_nothing(&mut self) {
        self.sent.fresh = true;
    }

    pub(super) fn frame_buffer(&self) -> Framebuffer {
        Framebuffer { base: self.base, width: self.mode.0, height: self.mode.1, stride: self.mode.0, bgr: true }
    }

    /// Hash of band `band`. The memory is read while programs may draw into it: a torn read only costs one more transfer.
    fn band_hash(&self, band: usize) -> u64 {
        let y = band as u32 * BAND_ROWS;
        let (width, rows) = (self.mode.0 as usize, BAND_ROWS.min(self.mode.1 - y));
        let start = self.base + y as u64 * width as u64 * 4;
        let pixels = rows as usize * width;
        let mut hash = 0xcbf2_9ce4_8422_2325u64;
        let mut mix = |v: u64| hash = (hash ^ v).wrapping_mul(0x9e37_79b9_7f4a_7c15).rotate_left(29);
        for i in 0..pixels / 2 {
            // SAFETY: band lies inside the mode's `width * height * 4` bytes of the picture
            // memory (`y + rows <= height`, see `refresh`); 8-byte steps from a page-aligned start.
            mix(unsafe { read_volatile((start + i as u64 * 8) as *const u64) });
        }
        if pixels % 2 == 1 {
            // SAFETY: the last pixel of the band, as above.
            mix(u64::from(unsafe { read_volatile((start + (pixels as u64 - 1) * 4) as *const u32) }));
        }
        hash
    }

    /// Sends bands `first..=last` and remembers their hashes.
    fn send_bands(&mut self, dev: &mut Device, first: usize, last: usize, seen: &[u64; BANDS_MAX]) {
        let y = first as u32 * BAND_ROWS;
        let end = ((last as u32 + 1) * BAND_ROWS).min(self.mode.1);
        dev.present(self.resource, self.mode.0, y, end - y);
        self.sent.hashes[first..=last].copy_from_slice(&seen[first..=last]);
    }

    /// One look at the picture: what changed since the last one goes to the host, in at most a part `share` of the room the
    /// queue has. No heap use (runs from the timer interrupt). Whether something was sent, and whether all of it was
    /// compared.
    pub(super) fn refresh(&mut self, dev: &mut Device, share: usize) -> Answer<(bool, bool)> {
        let room = (dev.room() / 2 / share).min(RUNS_MAX);
        if self.resource == 0 || room == 0 {
            return Ok((false, false));
        }
        let bands = (self.mode.1.div_ceil(BAND_ROWS) as usize).min(BANDS_MAX);
        let now = crate::arch::uptime_ms();
        let (look_at, whole) = damage::take(self.n, self.sent.fresh || now >= self.sent.whole_at + damage::WHOLE_EVERY_MS);
        if whole {
            self.sent.whole_at = now;
        }
        let mut seen = [0u64; BANDS_MAX];
        let mut changed = [false; BANDS_MAX];
        let (mut runs, mut first, mut last) = (0usize, usize::MAX, 0usize);
        for band in (0..bands).filter(|b| look_at.has(*b)) {
            seen[band] = self.band_hash(band);
            changed[band] = self.sent.fresh || seen[band] != self.sent.hashes[band];
            if changed[band] {
                runs += (band == 0 || !changed[band - 1]) as usize;
                first = first.min(band);
                last = band;
            }
        }
        if runs == 0 {
            return Ok((false, whole));
        }
        if runs > room {
            // one rectangle around all: the bands in between are sent, too, so their hashes are needed
            for band in (first..=last).filter(|b| !look_at.has(*b)) {
                seen[band] = self.band_hash(band);
            }
            self.send_bands(dev, first, last, &seen);
        } else {
            let mut band = first;
            while band <= last {
                let end = (band..=last).take_while(|b| changed[*b]).last();
                if let Some(end) = end {
                    self.send_bands(dev, band, end, &seen);
                }
                band = end.unwrap_or(band) + 1;
            }
        }
        self.sent.fresh = false;
        Ok((true, whole))
    }
}
