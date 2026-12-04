//! virtio-gpu (virtio 1.2, section 5.7), 2D only: the display of virtual machines with
//! `-device virtio-gpu-pci` or `-device virtio-vga` (QEMU, cloud hosts).
//!
//! The device shows a *resource* that lives on the host. The picture memory programs draw into
//! (`/dev/fb0`, the console) is ordinary RAM attached to that resource as its backing; nothing
//! reaches the screen until the driver tells the device which rectangle to copy
//! (`TRANSFER_TO_HOST_2D`) and to show (`RESOURCE_FLUSH`). The display layer (`grafik.rs`) hands
//! out a linear frame buffer and reports no damage, so [`tick`] finds it: the picture is compared
//! in bands of [`BAND_ROWS`] lines and only the bands that changed are sent.
//!
//! One buffer is allocated once, large enough for the biggest mode offered; every mode uses its
//! first `width * height * 4` bytes (stride = width). A mode change makes a new resource of the
//! new size, shows it and drops the old one.
//!
//! Everything the device answers is untrusted: sizes, counts and lengths are checked and
//! clamped, an answer that does not come within [`TIMEOUT_MS`] stops the driver (the picture
//! freezes, the kernel goes on). See `docs/integration/virtio-gpu.md`.

use super::virtio::{device_type, Buf, Queue, Transport};
use crate::driver::{Driver, Result};
use crate::efi::Framebuffer;
use crate::grafik::Anzeige;
use crate::mem::PAGE;
use crate::pci::PciDev;
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;
use core::ptr::{read_volatile, write_volatile};
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use spin::Mutex;

pub struct Drv;
pub static DRV: Drv = Drv;

/// virtio device type of a GPU (PCI device id 0x1040 + 16 = 0x1050).
const DEVICE_TYPE: u16 = 16;
/// Feature bit: the device answers `GET_EDID`.
const F_EDID: u64 = 1 << 1;
const CTRL_QUEUE: u16 = 0;
const QUEUE_LEN: u16 = 16;

const CMD_GET_DISPLAY_INFO: u32 = 0x0100;
const CMD_RESOURCE_CREATE_2D: u32 = 0x0101;
const CMD_RESOURCE_UNREF: u32 = 0x0102;
const CMD_SET_SCANOUT: u32 = 0x0103;
const CMD_RESOURCE_FLUSH: u32 = 0x0104;
const CMD_TRANSFER_TO_HOST_2D: u32 = 0x0105;
const CMD_RESOURCE_ATTACH_BACKING: u32 = 0x0106;
const CMD_GET_EDID: u32 = 0x010a;
const RESP_OK_NODATA: u32 = 0x1100;
const RESP_OK_DISPLAY_INFO: u32 = 0x1101;
const RESP_OK_EDID: u32 = 0x1104;
/// Memory order B, G, R, X: what the console and `/dev/fb0` write (`Framebuffer::bgr`).
const FORMAT_B8G8R8X8: u32 = 2;

/// `struct virtio_gpu_ctrl_hdr`: type, flags, fence id, context id, ring index + padding.
const HDR: usize = 24;
const SCANOUTS_MAX: u32 = 16;
/// One `virtio_gpu_display_one`: rectangle (x, y, width, height), enabled, flags.
const DISPLAY_ONE: usize = 24;
const DISPLAY_INFO_LEN: usize = HDR + SCANOUTS_MAX as usize * DISPLAY_ONE;
const EDID_MAX: usize = 1024;
const EDID_BLOCK: usize = 128;
const EDID_RESP_LEN: usize = HDR + 8 + EDID_MAX;

/// Device configuration: events_read, events_clear, num_scanouts (u32 each).
const CFG_EVENTS_READ: u64 = 0;
const CFG_EVENTS_CLEAR: u64 = 4;
const CFG_NUM_SCANOUTS: u64 = 8;
const EVENT_DISPLAY: u32 = 1;

/// Longest wait for the answer to one command.
const TIMEOUT_MS: u64 = 250;
/// Milliseconds between two looks at the picture (longer when a look takes long, see [`tick`]).
const PERIOD_MS: u64 = 16;
/// With several cores the first one (it reads keyboards and pointers) only does the picture
/// when no other core did for this long.
const LATE_MS: u64 = 75;
/// The device's events are read at every n-th look (a register read leaves the guest).
const EVENT_EVERY: u32 = 16;

const WIDTH_MIN: u32 = 320;
const HEIGHT_MIN: u32 = 200;
const SIDE_MAX: u32 = 4096;
/// Most picture memory ever asked for (3840x2160 fits), and never more than this share of RAM.
const BACKING_MAX_BYTES: u64 = 32 << 20;
const BACKING_RAM_SHARE: u64 = 8;
/// Mode used when the device names none that makes sense.
const FALLBACK_MODE: (u32, u32) = (1280, 800);
/// Lines per band of the comparison.
const BAND_ROWS: u32 = 16;
const BANDS_MAX: usize = (SIDE_MAX / BAND_ROWS) as usize;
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

/// Why a command did not do what was asked.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Fault {
    /// No answer in time, or an answer to something else: the driver stops using the device.
    Timeout,
    Stray,
    /// The driver stopped earlier.
    Stopped,
    /// The device answered with this type instead of the expected one (0x12xx: its error codes).
    Refused(u32),
    /// The answer is shorter than its type needs (bytes written).
    Short(u32),
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Fault::Timeout => write!(f, "no answer within {TIMEOUT_MS} ms"),
            Fault::Stray => write!(f, "answer to another request"),
            Fault::Stopped => write!(f, "driver stopped after an earlier fault"),
            Fault::Refused(kind) => write!(f, "device answered {kind:#06x}"),
            Fault::Short(n) => write!(f, "answer of {n} bytes is too short"),
        }
    }
}

type Answer<T> = core::result::Result<T, Fault>;

fn bytes_of(mode: (u32, u32)) -> u64 {
    u64::from(mode.0) * u64::from(mode.1) * 4
}

fn sane(mode: (u32, u32)) -> bool {
    (WIDTH_MIN..=SIDE_MAX).contains(&mode.0) && (HEIGHT_MIN..=SIDE_MAX).contains(&mode.1)
}

struct Gpu {
    transport: Transport,
    ctrl: Queue,
    /// One page each for the request and for the device's answer.
    request: u64,
    response: u64,
    /// Picture memory (contiguous, identity-mapped RAM) and its size.
    backing: u64,
    backing_bytes: u64,
    features: u64,
    scanouts: u32,
    scanout: u32,
    /// Resource shown now (0: none) and its size.
    resource: u32,
    mode: (u32, u32),
    /// Size the host would like (its window), as last read.
    preferred: (u32, u32),
    edid: [u8; EDID_MAX],
    edid_len: usize,
    /// Hash of every band as last sent; `fresh`: nothing was sent yet in this mode.
    hashes: [u64; BANDS_MAX],
    fresh: bool,
    stopped: bool,
    looks: u32,
    frames: u64,
    /// Looks that ended with a refusal of the device (the first one is logged).
    refusals: u32,
}

static GPU: Mutex<Option<Gpu>> = Mutex::new(None);
/// Memory that outlives a failed start or a later rebind (driver pages are never given back):
/// the two command pages and the picture memory with its size.
static KEPT: Mutex<(Option<u64>, Option<(u64, u64)>)> = Mutex::new((None, None));
/// A device is driven and its picture is to be kept up to date.
static ACTIVE: AtomicBool = AtomicBool::new(false);
static NEXT_LOOK_MS: AtomicU64 = AtomicU64::new(0);
/// Milliseconds the longest look took (for `/proc/ultar/anzeige`).
static LOOK_MAX_MS: AtomicU64 = AtomicU64::new(0);

impl Gpu {
    fn put(&self, at: usize, value: u32) {
        debug_assert!(at + 4 <= PAGE as usize);
        // SAFETY: `request` is a page owned by this driver; `at` stays inside it (constants).
        unsafe { write_volatile((self.request + at as u64) as *mut u32, value) }
    }

    fn put64(&self, at: usize, value: u64) {
        self.put(at, value as u32);
        self.put(at + 4, (value >> 32) as u32);
    }

    fn put_rect(&self, at: usize, x: u32, y: u32, width: u32, height: u32) {
        self.put(at, x);
        self.put(at + 4, y);
        self.put(at + 8, width);
        self.put(at + 12, height);
    }

    fn get(&self, at: usize) -> u32 {
        debug_assert!(at + 4 <= PAGE as usize);
        // SAFETY: `response` is a page owned by this driver; `at` stays inside it (constants).
        unsafe { read_volatile((self.response + at as u64) as *const u32) }
    }

    /// Starts a request of type `kind`: header and fixed part zeroed.
    fn begin(&self, kind: u32) {
        // SAFETY: the first 64 bytes of the request page (the longest request is 48 bytes).
        unsafe { core::ptr::write_bytes(self.request as *mut u8, 0, 64) };
        self.put(0, kind);
    }

    /// Sends the request of `request_len` bytes and waits for an answer of type `want` with at
    /// least `answer_len` bytes.
    fn run(&mut self, request_len: usize, answer_len: usize, want: u32) -> Answer<()> {
        if self.stopped {
            return Err(Fault::Stopped);
        }
        // SAFETY: the header of the response page; the device is idle (one request at a time).
        unsafe { core::ptr::write_bytes(self.response as *mut u8, 0, HDR) };
        let head = self.ctrl.submit(&[
            Buf { addr: self.request, len: request_len as u32, write: false },
            Buf { addr: self.response, len: answer_len as u32, write: true },
        ]);
        self.ctrl.kick();
        let Some((id, written)) = self.ctrl.wait(TIMEOUT_MS) else {
            // a late answer would be taken for the next request's: no further requests
            self.stopped = true;
            return Err(Fault::Timeout);
        };
        if id != head {
            self.stopped = true;
            return Err(Fault::Stray);
        }
        let kind = self.get(0);
        if kind != want {
            return Err(Fault::Refused(kind));
        }
        if (written as usize) < answer_len {
            return Err(Fault::Short(written));
        }
        Ok(())
    }

    fn run_plain(&mut self, request_len: usize) -> Answer<()> {
        self.run(request_len, HDR, RESP_OK_NODATA)
    }

    /// Size of scanout `index` if the device has it enabled with a usable size.
    fn display_one(&self, index: u32) -> Option<(u32, u32)> {
        let at = HDR + index as usize * DISPLAY_ONE;
        let (mode, enabled) = ((self.get(at + 8), self.get(at + 12)), self.get(at + 16) != 0);
        (enabled && sane(mode)).then_some(mode)
    }

    /// Reads the scanouts; `choose`: take the first enabled one as ours. Sets `preferred`.
    fn read_display(&mut self, choose: bool) -> Answer<()> {
        self.begin(CMD_GET_DISPLAY_INFO);
        self.run(HDR, DISPLAY_INFO_LEN, RESP_OK_DISPLAY_INFO)?;
        if choose {
            self.scanout = (0..self.scanouts).find(|i| self.display_one(*i).is_some()).unwrap_or(0);
        }
        self.preferred = self.display_one(self.scanout).unwrap_or(FALLBACK_MODE);
        Ok(())
    }

    /// Reads the EDID of our scanout (kept only if it looks like one).
    fn read_edid(&mut self) -> Answer<()> {
        self.edid_len = 0;
        if self.features & F_EDID == 0 {
            return Ok(());
        }
        self.begin(CMD_GET_EDID);
        self.put(HDR, self.scanout);
        self.run(HDR + 8, EDID_RESP_LEN, RESP_OK_EDID)?;
        let size = (self.get(HDR) as usize).min(EDID_MAX);
        if size < EDID_BLOCK || size % EDID_BLOCK != 0 {
            return Ok(());
        }
        // SAFETY: `size` <= EDID_MAX bytes behind header and size word, inside the response page.
        unsafe { core::ptr::copy_nonoverlapping((self.response + HDR as u64 + 8) as *const u8, self.edid.as_mut_ptr(), size) };
        if self.edid[..8] == [0, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0] {
            // the base block names its extension blocks; the device pads to its buffer size
            self.edid_len = size.min((1 + usize::from(self.edid[126])) * EDID_BLOCK);
        }
        Ok(())
    }

    fn create(&mut self, id: u32, mode: (u32, u32)) -> Answer<()> {
        self.begin(CMD_RESOURCE_CREATE_2D);
        self.put(HDR, id);
        self.put(HDR + 4, FORMAT_B8G8R8X8);
        self.put(HDR + 8, mode.0);
        self.put(HDR + 12, mode.1);
        self.run_plain(HDR + 16)
    }

    /// Gives resource `id` the first `bytes` of the picture memory as its backing (one entry).
    fn attach(&mut self, id: u32, bytes: u32) -> Answer<()> {
        self.begin(CMD_RESOURCE_ATTACH_BACKING);
        self.put(HDR, id);
        self.put(HDR + 4, 1);
        self.put64(HDR + 8, self.backing);
        self.put(HDR + 16, bytes);
        self.run_plain(HDR + 24)
    }

    /// Shows resource `id` on our scanout (`id` 0 turns the scanout off).
    fn show(&mut self, id: u32, mode: (u32, u32)) -> Answer<()> {
        self.begin(CMD_SET_SCANOUT);
        self.put_rect(HDR, 0, 0, mode.0, mode.1);
        self.put(HDR + 16, self.scanout);
        self.put(HDR + 20, id);
        self.run_plain(HDR + 24)
    }

    fn unref(&mut self, id: u32) -> Answer<()> {
        self.begin(CMD_RESOURCE_UNREF);
        self.put(HDR, id);
        self.run_plain(HDR + 8)
    }

    /// Copies `rows` full lines from line `y` on to the host and shows them.
    fn present(&mut self, y: u32, rows: u32) -> Answer<()> {
        let (width, id) = (self.mode.0, self.resource);
        self.begin(CMD_TRANSFER_TO_HOST_2D);
        self.put_rect(HDR, 0, y, width, rows);
        self.put64(HDR + 16, u64::from(y) * u64::from(width) * 4);
        self.put(HDR + 24, id);
        self.run_plain(HDR + 32)?;
        self.begin(CMD_RESOURCE_FLUSH);
        self.put_rect(HDR, 0, y, width, rows);
        self.put(HDR + 16, id);
        self.run_plain(HDR + 24)
    }

    fn fits(&self, mode: (u32, u32)) -> bool {
        sane(mode) && bytes_of(mode) <= self.backing_bytes
    }

    /// Modes offered: the host's wish first, then the usual ones that fit the picture memory.
    fn modes(&self) -> Vec<(u32, u32)> {
        let mut list = Vec::new();
        if self.fits(self.preferred) {
            list.push(self.preferred);
        }
        list.extend(MODES.iter().copied().filter(|m| self.fits(*m) && *m != self.preferred));
        list
    }

    /// Shows a resource of size `mode`. On failure the picture shown before stays.
    fn set_mode(&mut self, mode: (u32, u32)) -> Result<()> {
        if !self.fits(mode) {
            return Err(format!("{}x{} does not fit the picture memory ({} MB)", mode.0, mode.1, self.backing_bytes >> 20));
        }
        if self.resource != 0 && self.mode == mode {
            return Ok(());
        }
        let (old, id) = (self.resource, if self.resource == 1 { 2 } else { 1 });
        self.create(id, mode).map_err(|e| format!("create {}x{}: {e}", mode.0, mode.1))?;
        // `fits`: at most BACKING_MAX_BYTES, far below 4 GiB
        let bytes = bytes_of(mode) as u32;
        if let Err(e) = self.attach(id, bytes).and_then(|()| self.show(id, mode)) {
            let _ = self.unref(id);
            return Err(format!("show {}x{}: {e}", mode.0, mode.1));
        }
        if old != 0 {
            if let Err(e) = self.unref(old) {
                crate::kprintln!("[virtio-gpu] old resource {old} not released: {e}");
            }
        }
        self.resource = id;
        self.mode = mode;
        self.fresh = true;
        // the old picture has another line length: start black (the console redraws itself)
        // SAFETY: `bytes` <= `backing_bytes`, the picture memory owned by this driver.
        unsafe { core::ptr::write_bytes(self.backing as *mut u8, 0, bytes as usize) };
        Ok(())
    }

    /// Hash of the band that starts at line `y` (`rows` lines). The memory is read while
    /// programs may draw into it: a torn read only costs one more transfer.
    fn band_hash(&self, y: u32, rows: u32) -> u64 {
        let width = self.mode.0 as usize;
        let start = self.backing + y as u64 * width as u64 * 4;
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
    fn send_bands(&mut self, first: usize, last: usize, seen: &[u64; BANDS_MAX]) -> Answer<()> {
        let y = first as u32 * BAND_ROWS;
        let end = ((last as u32 + 1) * BAND_ROWS).min(self.mode.1);
        self.present(y, end - y)?;
        self.hashes[first..=last].copy_from_slice(&seen[first..=last]);
        Ok(())
    }

    /// One look at the picture: what changed since the last one goes to the host. No heap use
    /// (runs from the timer interrupt). `Ok(true)`: something was sent.
    fn refresh(&mut self) -> Answer<bool> {
        if self.resource == 0 {
            return Ok(false);
        }
        let height = self.mode.1;
        let bands = (height.div_ceil(BAND_ROWS) as usize).min(BANDS_MAX);
        let mut seen = [0u64; BANDS_MAX];
        let mut changed = [false; BANDS_MAX];
        let (mut runs, mut first, mut last) = (0usize, usize::MAX, 0usize);
        for band in 0..bands {
            let y = band as u32 * BAND_ROWS;
            seen[band] = self.band_hash(y, BAND_ROWS.min(height - y));
            changed[band] = self.fresh || seen[band] != self.hashes[band];
            if changed[band] {
                if band == 0 || !changed[band - 1] {
                    runs += 1;
                }
                first = first.min(band);
                last = band;
            }
        }
        if runs == 0 {
            return Ok(false);
        }
        if runs > RUNS_MAX {
            self.send_bands(first, last, &seen)?;
        } else {
            let mut band = first;
            while band <= last {
                if !changed[band] {
                    band += 1;
                    continue;
                }
                let mut end = band;
                while end < last && changed[end + 1] {
                    end += 1;
                }
                self.send_bands(band, end, &seen)?;
                band = end + 1;
            }
        }
        self.fresh = false;
        self.frames += 1;
        Ok(true)
    }

    /// The device's "display changed" event (the host's window got another size): the wish and
    /// the EDID are read again. `Some`: the new wish.
    fn display_event(&mut self) -> Option<(u32, u32)> {
        if self.transport.device == 0 || self.transport.dev_r32(CFG_EVENTS_READ) & EVENT_DISPLAY == 0 {
            return None;
        }
        // SAFETY: `events_clear` of the device configuration in an identity-mapped BAR.
        unsafe { write_volatile((self.transport.device + CFG_EVENTS_CLEAR) as *mut u32, EVENT_DISPLAY) };
        if self.read_display(false).and_then(|()| self.read_edid()).is_err() {
            return None;
        }
        Some(self.preferred)
    }

    fn frame_buffer(&self) -> Framebuffer {
        Framebuffer { base: self.backing, width: self.mode.0, height: self.mode.1, stride: self.mode.0, bgr: true }
    }
}

/// The two command pages (kept across starts).
fn command_pages() -> Option<u64> {
    let mut kept = KEPT.lock();
    if kept.0.is_none() {
        kept.0 = crate::mem::alloc_pages(2);
    }
    kept.0
}

/// Picture memory for `wish` bytes if it can be had, else for a smaller mode; bounded by
/// [`BACKING_MAX_BYTES`] and a share of the RAM. Kept across starts.
fn picture_memory(wish: u64) -> Option<(u64, u64)> {
    let mut kept = KEPT.lock();
    if kept.1.is_some() {
        return kept.1;
    }
    let limit = BACKING_MAX_BYTES.min(crate::mem::total_bytes() / BACKING_RAM_SHARE);
    let sizes = [wish, bytes_of((1920, 1080)), bytes_of((1280, 800)), bytes_of((1024, 768)), bytes_of((640, 480))];
    let mut tried = u64::MAX;
    for bytes in sizes {
        if bytes > limit || bytes >= tried {
            continue;
        }
        tried = bytes;
        let pages = bytes.div_ceil(PAGE);
        if let Some(base) = crate::mem::alloc_pages(pages as usize) {
            kept.1 = Some((base, pages * PAGE));
            return kept.1;
        }
    }
    None
}

/// Negotiates, reads the display and shows a first (black) picture.
fn start(transport: Transport) -> Result<Gpu> {
    let features = transport.negotiate(F_EDID)?;
    let ctrl = transport.queue(CTRL_QUEUE, QUEUE_LEN)?;
    let request = command_pages().ok_or("no memory for the command pages")?;
    let scanouts = if transport.device == 0 { 1 } else { transport.dev_r32(CFG_NUM_SCANOUTS).clamp(1, SCANOUTS_MAX) };
    transport.ready();
    let mut gpu = Gpu {
        transport,
        ctrl,
        request,
        response: request + PAGE,
        backing: 0,
        backing_bytes: 0,
        features,
        scanouts,
        scanout: 0,
        resource: 0,
        mode: (0, 0),
        preferred: FALLBACK_MODE,
        edid: [0; EDID_MAX],
        edid_len: 0,
        hashes: [0; BANDS_MAX],
        fresh: true,
        stopped: false,
        looks: 0,
        frames: 0,
        refusals: 0,
    };
    gpu.read_display(true).map_err(|e| format!("display info: {e}"))?;
    if let Err(e) = gpu.read_edid() {
        crate::kprintln!("[virtio-gpu] no EDID: {e}");
        if gpu.stopped {
            return Err(format!("EDID: {e}"));
        }
    }
    let wish = bytes_of(gpu.preferred).max(bytes_of((1920, 1080)));
    let (backing, backing_bytes) = picture_memory(wish).ok_or("no memory for the picture")?;
    gpu.backing = backing;
    gpu.backing_bytes = backing_bytes;
    let mode = gpu.modes().first().copied().ok_or("no mode fits the picture memory")?;
    gpu.set_mode(mode)?;
    Ok(gpu)
}

/// The display as the display layer sees it; the state is in [`GPU`].
struct Screen;

impl Anzeige for Screen {
    fn name(&self) -> &'static str {
        "virtio-gpu"
    }
    fn herkunft(&self) -> &'static str {
        "hand"
    }
    fn modi(&self) -> Vec<(u32, u32)> {
        GPU.lock().as_ref().map(Gpu::modes).unwrap_or_default()
    }
    fn setzen(&mut self, w: u32, h: u32) -> core::result::Result<Framebuffer, String> {
        let mut guard = GPU.lock();
        let gpu = guard.as_mut().ok_or("virtio-gpu is gone")?;
        gpu.set_mode((w, h))?;
        Ok(gpu.frame_buffer())
    }
    fn edid(&self) -> Option<Vec<u8>> {
        let guard = GPU.lock();
        let gpu = guard.as_ref()?;
        (gpu.edid_len > 0).then(|| gpu.edid[..gpu.edid_len].to_vec())
    }
}

impl Driver for Drv {
    fn name(&self) -> &'static str {
        "virtio-gpu"
    }
    fn matches(&self, d: &PciDev) -> bool {
        device_type(d) == Some(DEVICE_TYPE)
    }
    fn probe(&self, d: &PciDev) -> Result<()> {
        if GPU.lock().is_some() {
            return Err("one virtio-gpu is driven already".into());
        }
        // taking the scanout replaces the firmware's picture (virtio-vga): not under a program
        if crate::eingabe::fb_offen() || crate::memfd::fb_mapped(0) {
            return Err("a program uses the screen; bound at the next start".into());
        }
        let transport = Transport::new(d)?;
        let gpu = match start(transport) {
            Ok(gpu) => gpu,
            Err(e) => {
                // the device must not keep using the queue of a driver that gave up
                if let Ok(t) = Transport::new(d) {
                    t.reset();
                }
                return Err(e);
            }
        };
        let had_screen = crate::console::framebuffer().is_some();
        let (mode, scanout, scanouts) = (gpu.mode, gpu.scanout, gpu.scanouts);
        let (memory, edid) = (gpu.backing_bytes >> 20, gpu.edid_len);
        *GPU.lock() = Some(gpu);
        ACTIVE.store(true, Ordering::Release);
        crate::kprintln!("[virtio-gpu] scanout {scanout} of {scanouts}: {}x{}, picture memory {memory} MB, EDID {edid} bytes", mode.0, mode.1);
        crate::grafik::anmelden(Box::new(Screen));
        match crate::grafik::modus(mode.0, mode.1) {
            Ok(_) if !had_screen => {
                // the input nodes that exist only with a screen appear with it (as for a dock's)
                crate::input::uevent(0, "add");
                crate::input::uevent(1, "add");
            }
            Ok(_) => {}
            Err(e) => crate::kprintln!("[virtio-gpu] the console stays on the old picture: {e}"),
        }
        Ok(())
    }
}

/// From the timer interrupt of every core: one look at the picture when it is due, and now and
/// then at the device's events. Never waits for the lock (a mode change holds it).
pub fn tick() {
    if !ACTIVE.load(Ordering::Relaxed) {
        return;
    }
    let now = crate::arch::uptime_ms();
    let due = NEXT_LOOK_MS.load(Ordering::Relaxed);
    let first_of_many = crate::percpu::id() == 0 && crate::apic::ONLINE.load(Ordering::Relaxed) > 1;
    if now < due + if first_of_many { LATE_MS } else { 0 } {
        return;
    }
    let Some(mut guard) = GPU.try_lock() else { return };
    let Some(gpu) = guard.as_mut() else { return };
    gpu.looks = gpu.looks.wrapping_add(1);
    let wish = if gpu.looks % EVENT_EVERY == 0 { gpu.display_event() } else { None };
    let outcome = gpu.refresh();
    // a slow look (emulation without KVM) must not eat the core: at most a quarter of its time
    let spent = crate::arch::uptime_ms().saturating_sub(now);
    NEXT_LOOK_MS.store(now + PERIOD_MS.max(spent * 4), Ordering::Relaxed);
    LOOK_MAX_MS.fetch_max(spent, Ordering::Relaxed);
    if outcome.is_err() {
        gpu.refusals = gpu.refusals.saturating_add(1);
    }
    let (stopped, refusals) = (gpu.stopped, gpu.refusals);
    drop(guard);
    match outcome {
        Err(e) if stopped => {
            ACTIVE.store(false, Ordering::Release);
            crate::kprintln!("[virtio-gpu] the picture stops here: {e}");
        }
        Err(e) if refusals == 1 => crate::kprintln!("[virtio-gpu] a part of the picture was not shown: {e}"),
        _ => {}
    }
    if let Some((w, h)) = wish {
        crate::kprintln!("[virtio-gpu] display changed: the host wishes {w}x{h}");
        // programs that list the modes (the display service) look again
        crate::heap::kernel(|| {
            let vars = [("DEVNAME", String::from("fb0")), ("MAJOR", String::from("29")), ("MINOR", String::from("0"))];
            crate::devices::events::emit("change", "/devices/virtual/graphics/fb0", "graphics", &vars);
        });
    }
}

/// State for `/proc/ultar/anzeige`.
pub fn text() -> Option<String> {
    let guard = GPU.lock();
    let g = guard.as_ref()?;
    let state = if g.stopped { "stopped" } else { "ok" };
    Some(format!(
        "scanout {} of {}, {}x{} (host wishes {}x{}), picture memory {} MB, frames {}, looks {} (longest {} ms), refused {}, {state}",
        g.scanout,
        g.scanouts,
        g.mode.0,
        g.mode.1,
        g.preferred.0,
        g.preferred.1,
        g.backing_bytes >> 20,
        g.frames,
        g.looks,
        LOOK_MAX_MS.load(Ordering::Relaxed),
        g.refusals
    ))
}
