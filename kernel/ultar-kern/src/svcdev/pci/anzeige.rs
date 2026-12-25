//! Display bridge of a device handle: the screen of a display device (class 03) whose driver runs as
//! a process (`ultar-anzeigetreiber`). The console, the start page and `/dev/fb0` keep drawing into
//! one picture memory, as with the kernel's own display drivers; the process only tells the device
//! what to show and sends what changed.
//!
//! The picture memory is the kernel's: `UPCI_FB_ATTACH` takes it once per device (zeroed pages in the
//! device's own IOMMU domain, at most 32 MiB and an eighth of the RAM) and never gives it back – a
//! program may map `/dev/fb0`, and the console draws into it while the driver process restarts. The
//! process maps it like one of its DMA buffers (`mmap` at `DMA_TAG | address`) but cannot free it.
//!
//! `UPCI_FB_MODES` hands over the modes the device offers (the host's or monitor's wish first) and
//! its EDID; the first call puts the console on the picture memory (refused while a program uses the
//! screen, as for the kernel's virtio-gpu), later calls announce a changed display (`change` of fb0).
//! A mode change of the console (`anzeige`, the display service) does not wait for the process: the
//! kernel clears the picture memory, notes the wish (`UPCI_FB_WANT`, polled by the process at each of
//! its looks) and the process shows it; `UPCI_FB_SHOWN` reports what it shows and how many frames it
//! sent (`/proc/ultar/pci-griffe`, `/proc/ultar/anzeige`).

use super::super::{EBUSY, EFAULT, EINVAL, ENODEV, ENOMEM};
use super::{Bound, DmaBuf, EACCES};
use crate::efi::Framebuffer;
use crate::grafik::Anzeige;
use crate::proc;
use crate::syscall::with;
use alloc::boxed::Box;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use spin::Mutex;

/// Takes the picture memory (argument: pages wished, used only the first time); returns its device
/// address (below `1 << 46`) `| pages << 48` (the pages kept, fewer than `1 << 15`).
pub const UPCI_FB_ATTACH: u64 = 0x5550_431f;
/// The modes and the EDID; argument: the address of `[count: u32, edid length: u32, count ×
/// (width: u32, height: u32), EDID]`.
pub const UPCI_FB_MODES: u64 = 0x5550_4320;
/// The mode to show: `width | height << 16 | serial << 32` (0: none yet).
pub const UPCI_FB_WANT: u64 = 0x5550_4321;
/// What the process shows: `width | height << 16 | frames sent << 32` (0 × 0: nothing).
pub const UPCI_FB_SHOWN: u64 = 0x5550_4322;
/// Most modes handed over.
const MODES_MAX: usize = 16;
/// Longest EDID (8 blocks).
const EDID_MAX: usize = 1024;
const SIDE_MIN: (u32, u32) = (320, 200);
const SIDE_MAX: u32 = 4096;
/// Picture memory: at most this, and at most this share of the RAM.
const BYTES_MAX: u64 = 32 << 20;
const RAM_SHARE: u64 = 8;
/// Name of the display while the bridge drives it.
const NAME: &str = "treiberprozess";

/// The picture memory of the bridged display and what the process said about it.
struct Picture {
    /// `bus << 8 | device << 3 | function` of the display device.
    addr: u16,
    mem: Arc<DmaBuf>,
    /// Slot of the handle that drives it, plus one; 0: nobody.
    holder: usize,
    modes: Modes,
    edid: Vec<u8>,
    /// The console's mode and its serial (counts every change).
    want: (u32, u32),
    serial: u64,
    shown: (u32, u32),
    frames: u64,
    /// Processes that took it (a restart counts).
    attaches: u32,
    /// The console is on the picture memory (the bridge is the active display).
    console: bool,
}

static PICTURE: Mutex<Option<Picture>> = Mutex::new(None);

fn bytes_of(m: (u32, u32)) -> u64 {
    u64::from(m.0) * u64::from(m.1) * 4
}

fn sane(m: (u32, u32), bytes: u64) -> bool {
    (SIDE_MIN.0..=SIDE_MAX).contains(&m.0) && (SIDE_MIN.1..=SIDE_MAX).contains(&m.1) && bytes_of(m) <= bytes
}

fn bdf(b: &Bound) -> u16 {
    (b.dev.bus as u16) << 8 | (b.dev.dev as u16) << 3 | b.dev.func as u16
}

fn attach(b: &Bound, pages: u64) -> i64 {
    if b.dev.class != 0x03 {
        return -EACCES;
    }
    let mut g = PICTURE.lock();
    if let Some(p) = g.as_ref() {
        if p.addr != bdf(b) || p.holder != 0 {
            return -EBUSY;
        }
    } else {
        let limit = BYTES_MAX.min(crate::mem::total_bytes() / RAM_SHARE) / 4096;
        if pages < bytes_of((640, 480)) / 4096 || pages > limit {
            return -EINVAL;
        }
        let Some(addr) = crate::iommu::dma_alloc(b.dma(), pages as usize) else { return -ENOMEM };
        let mem = crate::heap::kernel(|| Arc::new(DmaBuf { addr, pages }));
        *g = Some(Picture { addr: bdf(b), mem, holder: 0, modes: Vec::new(), edid: Vec::new(), want: (0, 0), serial: 0, shown: (0, 0), frames: 0, attaches: 0, console: false });
    }
    let Some(p) = g.as_mut() else { return -ENODEV };
    // the process maps it as one of its buffers; it can never free it (the kernel holds it too)
    let mut inner = b.inner.lock();
    if !crate::mem::try_reserve(&mut inner.bufs, 1) {
        return -ENOMEM;
    }
    inner.bufs.push(p.mem.clone());
    p.holder = b.slot + 1;
    p.attaches += 1;
    crate::kprintln!("[pci-griff] {} -> anzeige (treiberprozess, anzeigebruecke), bildspeicher {} MB", b.dev.id(), (p.mem.pages * 4096) >> 20);
    (p.mem.addr | p.mem.pages << 48) as i64
}

/// Modes (width, height), the preferred one first.
type Modes = Vec<(u32, u32)>;

/// Reads `[count, edid length, modes, EDID]` from the process.
fn read_modes(arg: u64, bytes: u64) -> Result<(Modes, Vec<u8>), i64> {
    let head = with(|p| proc::read_user(p.space(), arg, 8)).flatten().ok_or(-EFAULT)?;
    let word = |b: &[u8], at: usize| u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]);
    let (n, e) = (word(&head, 0) as usize, word(&head, 4) as usize);
    if n == 0 || n > MODES_MAX || e > EDID_MAX {
        return Err(-EINVAL);
    }
    let body = with(|p| proc::read_user(p.space(), arg + 8, n * 8 + e)).flatten().ok_or(-EFAULT)?;
    let modes: Modes = (0..n).map(|i| (word(&body, i * 8), word(&body, i * 8 + 4))).collect();
    if modes.iter().any(|m| !sane(*m, bytes)) {
        return Err(-EINVAL);
    }
    Ok((modes, body[n * 8..].to_vec()))
}

fn modes(b: &Bound, arg: u64) -> i64 {
    let bytes = match PICTURE.lock().as_ref().filter(|p| p.holder == b.slot + 1) {
        Some(p) => p.mem.pages * 4096,
        None => return -ENODEV,
    };
    let (list, edid) = match crate::heap::kernel(|| read_modes(arg, bytes)) {
        Ok(x) => x,
        Err(e) => return e,
    };
    let first = list[0];
    let console = {
        let mut g = PICTURE.lock();
        let Some(p) = g.as_mut().filter(|p| p.holder == b.slot + 1) else { return -ENODEV };
        crate::heap::kernel(|| {
            p.modes = list;
            p.edid = edid;
        });
        p.console
    };
    if console {
        // a changed display: programs that list the modes (the display service) look again
        crate::heap::kernel(|| {
            let vars = [("DEVNAME", String::from("fb0")), ("MAJOR", String::from("29")), ("MINOR", String::from("0"))];
            crate::devices::events::emit("change", "/devices/virtual/graphics/fb0", "graphics", &vars);
        });
        return 0;
    }
    // taking the scanout replaces the firmware's picture: not under a program (it retries)
    if crate::grafik::belegt() {
        return -EBUSY;
    }
    let had_screen = crate::console::framebuffer().is_some();
    if let Some(p) = PICTURE.lock().as_mut() {
        p.console = true;
    }
    let first = crate::heap::kernel(|| crate::grafik::erste_groesse(&Bridged.modi(), first));
    crate::heap::kernel(|| crate::grafik::anmelden(Box::new(Bridged)));
    match crate::grafik::modus(first.0, first.1) {
        Ok(_) if !had_screen => {
            // the input nodes that exist only with a screen appear with it
            crate::input::uevent(0, "add");
            crate::input::uevent(1, "add");
        }
        Ok(_) => {}
        Err(e) => crate::kprintln!("[anzeige] die konsole bleibt auf dem alten bild: {e}"),
    }
    0
}

/// The bridged display as the display layer sees it.
struct Bridged;

impl Anzeige for Bridged {
    fn name(&self) -> &'static str {
        NAME
    }
    fn herkunft(&self) -> &'static str {
        "hand"
    }
    fn modi(&self) -> Vec<(u32, u32)> {
        PICTURE.lock().as_ref().map(|p| p.modes.clone()).unwrap_or_default()
    }
    fn setzen(&mut self, w: u32, h: u32) -> Result<Framebuffer, String> {
        let mut g = PICTURE.lock();
        let p = g.as_mut().ok_or("keine anzeigebruecke")?;
        let bytes = p.mem.pages * 4096;
        if p.holder == 0 {
            return Err("der anzeigetreiber laeuft gerade nicht".into());
        }
        if !sane((w, h), bytes) {
            return Err(alloc::format!("{w}x{h} passt nicht in den bildspeicher ({} MB)", bytes >> 20));
        }
        // another line length: start black (the console redraws itself)
        // SAFETY: the picture memory (`bytes`, identity-mapped), kept by the kernel for good.
        unsafe { core::ptr::write_bytes(p.mem.addr as *mut u8, 0, bytes_of((w, h)) as usize) };
        p.want = (w, h);
        p.serial += 1;
        Ok(Framebuffer { base: p.mem.addr, width: w, height: h, stride: w, bgr: true })
    }
    fn edid(&self) -> Option<Vec<u8>> {
        PICTURE.lock().as_ref().filter(|p| !p.edid.is_empty()).map(|p| p.edid.clone())
    }
}

/// The bridge's `ioctl`s of a bound handle; `None` for any other request.
pub fn ioctl(b: &Bound, req: u64, arg: u64) -> Option<i64> {
    match req {
        UPCI_FB_ATTACH => Some(attach(b, arg)),
        UPCI_FB_MODES => Some(modes(b, arg)),
        UPCI_FB_WANT | UPCI_FB_SHOWN => {
            let mut g = PICTURE.lock();
            let Some(p) = g.as_mut().filter(|p| p.holder == b.slot + 1) else { return Some(-ENODEV) };
            if req == UPCI_FB_SHOWN {
                p.shown = ((arg & 0xffff) as u32, (arg >> 16 & 0xffff) as u32);
                p.frames = arg >> 32;
                return Some(0);
            }
            Some(if p.serial == 0 { 0 } else { (u64::from(p.want.0) | u64::from(p.want.1) << 16 | p.serial << 32) as i64 })
        }
        _ => None,
    }
}

/// The handle in `slot` is gone: the picture memory and the console stay, nothing reaches the
/// screen until the next process takes it (it shows the console's mode again).
pub fn detach(slot: usize) {
    if let Some(p) = PICTURE.lock().as_mut().filter(|p| p.holder == slot + 1) {
        p.holder = 0;
        p.shown = (0, 0);
    }
}

/// Line of `/proc/ultar/pci-griffe` and `/proc/ultar/anzeige` for the bridged display.
pub fn line() -> Option<String> {
    let g = PICTURE.lock();
    let p = g.as_ref()?;
    let who = if p.holder != 0 { "treiber da" } else { "ohne treiber" };
    Some(alloc::format!(
        "anzeige {:02x}:{:02x}.{} {who}, bildspeicher {} MB, konsole {}x{}, gezeigt {}x{}, bilder {}, uebernahmen {}",
        p.addr >> 8,
        p.addr >> 3 & 0x1f,
        p.addr & 7,
        (p.mem.pages * 4096) >> 20,
        p.want.0,
        p.want.1,
        p.shown.0,
        p.shown.1,
        p.frames,
        p.attaches
    ))
}
