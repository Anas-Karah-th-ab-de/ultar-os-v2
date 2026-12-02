//! The screens of a DL3 dock show what the first screen shows: the console's picture memory is
//! compared strip by strip (64×16 pixels) at every look, and what changed is
//! encoded and sent. The dock rotates through three buffers per connector, so a changed strip is
//! sent in four consecutive frames – delivered to only some of the buffers, the panel would
//! alternate between old and new content.

use super::video;
use alloc::vec::Vec;
use ultar_dl3::ella;

const WIDTH: usize = 1920;
const HEIGHT: usize = 1088;
const COLS: usize = WIDTH / ella::STRIP_W;
const ROWS: usize = HEIGHT / ella::STRIP_H;
/// Screens fed at most (two chips, one screen each on the dock this was built with).
const TARGETS: usize = 4;
/// Frames a changed strip is sent in.
const DEBT: u8 = 4;
/// Milliseconds between two looks.
const PERIOD_MS: u64 = 25;

struct State {
    hashes: Vec<u64>,
    /// The encoded strip while some screen still owes it frames, and how many per screen.
    strips: Vec<Option<Vec<u8>>>,
    debt: Vec<[u8; TARGETS]>,
    targets: usize,
    /// Looks and milliseconds spent, for the log.
    looks: u32,
    spent: u64,
}

static STATE: spin::Mutex<Option<State>> = spin::Mutex::new(None);
static NEXT: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
/// Why looks ended early, and frames sent (for the log): no dock lock, no screen, no picture memory, no controller lock, frames.
static WHY: [core::sync::atomic::AtomicU32; 5] = [const { core::sync::atomic::AtomicU32::new(0) }; 5];
static SAID: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

fn why(i: usize) {
    WHY[i].fetch_add(1, core::sync::atomic::Ordering::Relaxed);
}

impl State {
    fn new() -> Self {
        Self { hashes: alloc::vec![0; COLS * ROWS], strips: (0..COLS * ROWS).map(|_| None).collect(), debt: alloc::vec![[0; TARGETS]; COLS * ROWS], targets: 0, looks: 0, spent: 0 }
    }

    /// Compare every strip with the picture memory and encode what changed. The memory is read
    /// in place: a strip that did not change costs one pass over its 1024 pixels.
    fn look(&mut self, fb: &crate::efi::Framebuffer) {
        let (fw, fh, stride) = ((fb.width as usize).min(WIDTH), fb.height as usize, fb.stride as usize);
        // SAFETY: the picture memory is `height` lines of `stride` pixels and outlives this look
        // (it is only replaced by a mode change, which this driver does not offer).
        let picture = unsafe { core::slice::from_raw_parts(fb.base as *const u32, stride * fh) };
        let pixel = |x: usize, y: usize| if x < fw && y < fh { picture[y * stride + x] } else { 0 };
        for row in 0..ROWS {
            for col in 0..COLS {
                let (x0, y0) = (col * ella::STRIP_W, row * ella::STRIP_H);
                let mut hash = 0xcbf2_9ce4_8422_2325u64;
                for y in y0..(y0 + ella::STRIP_H).min(fh) {
                    let at = y * stride + x0;
                    // two pixels a step: this pass runs over the whole picture at every look
                    for pair in picture[at..at + ella::STRIP_W.min(fw.saturating_sub(x0))].chunks_exact(2) {
                        hash = (hash ^ (u64::from(pair[0]) | u64::from(pair[1]) << 32)).wrapping_mul(0x9e37_79b9_7f4a_7c15).rotate_left(29);
                    }
                }
                let index = row * COLS + col;
                // 0 is "never seen": a strip of that hash is sent once more than needed, no harm
                if self.hashes[index] == hash {
                    continue;
                }
                let bgr = fb.bgr;
                let encoded = ella::strip(x0, y0, |x, y| {
                    let v = pixel(x, y);
                    let (hi, mid, lo) = ((v >> 16) as u8, (v >> 8) as u8, v as u8);
                    if bgr { (hi, mid, lo) } else { (lo, mid, hi) }
                });
                if let Some(e) = encoded {
                    self.hashes[index] = hash;
                    self.strips[index] = Some(e);
                    self.debt[index] = [DEBT; TARGETS];
                }
            }
        }
    }

    /// The frame screen `target` is owed: the records of its strips in raster order.
    fn owed(&self, target: usize, connector: u8) -> Option<Vec<u8>> {
        let strips: Vec<&[u8]> = (0..COLS * ROWS).filter(|i| self.debt[*i][target] > 0).filter_map(|i| self.strips[i].as_deref()).collect();
        if strips.is_empty() {
            return None;
        }
        ella::records(&strips, connector)
    }

    /// Screen `target` got its frame.
    fn paid(&mut self, target: usize) {
        for i in 0..COLS * ROWS {
            self.debt[i][target] = self.debt[i][target].saturating_sub(1);
            if self.debt[i].iter().take(self.targets).all(|d| *d == 0) {
                self.strips[i] = None;
            }
        }
    }
}

/// The dock's screens as the machine's display, when it has no other: picture memory in RAM that
/// the console and `/dev/fb0` draw into, shown by [`tick`].
struct Screen {
    fb: crate::efi::Framebuffer,
}

impl crate::grafik::Anzeige for Screen {
    fn name(&self) -> &'static str {
        "dl3"
    }
    fn herkunft(&self) -> &'static str {
        "hand"
    }
    fn modi(&self) -> Vec<(u32, u32)> {
        alloc::vec![(self.fb.width, self.fb.height)]
    }
    fn setzen(&mut self, w: u32, h: u32) -> Result<crate::efi::Framebuffer, alloc::string::String> {
        if (w, h) == (self.fb.width, self.fb.height) {
            Ok(self.fb)
        } else {
            Err(alloc::string::String::from("the dock's screens are driven at 1920x1080 only"))
        }
    }
    fn rate(&self) -> u32 {
        60_000
    }
}

static OFFERED: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// A dock screen was lit: if the machine has no screen of its own, the dock's become its display.
pub(super) fn offer() {
    const VISIBLE: u32 = 1080;
    if crate::console::framebuffer().is_some() || OFFERED.swap(true, core::sync::atomic::Ordering::AcqRel) {
        return;
    }
    let bytes = WIDTH * VISIBLE as usize * 4;
    let Some(base) = crate::mem::alloc_pages(bytes.div_ceil(4096)) else {
        return crate::kprintln!("[dl3] no memory for the picture");
    };
    // SAFETY: the pages were just allocated for this picture and are `bytes` long.
    unsafe { core::ptr::write_bytes(base as *mut u8, 0, bytes) };
    let fb = crate::efi::Framebuffer { base, width: WIDTH as u32, height: VISIBLE, stride: WIDTH as u32, bgr: true };
    crate::grafik::anmelden(alloc::boxed::Box::new(Screen { fb }));
    match crate::grafik::modus(fb.width, fb.height) {
        Ok(_) => {
            crate::kprintln!("[dl3] the dock's screens are the display now ({}x{})", fb.width, fb.height);
            // the two input nodes that exist only with a screen (keyboard and pointer of the
            // machine) appear with it: say so, or a surface that started without them never opens them
            crate::input::uevent(0, "add");
            crate::input::uevent(1, "add");
        }
        Err(e) => crate::kprintln!("[dl3] the dock's screens could not become the display: {e}"),
    }
}

/// From the kernel's regular poll: one look at the first screen, one frame for every dock screen
/// that is owed one.
pub fn tick() {
    let now = crate::arch::uptime_ms();
    if now < NEXT.load(core::sync::atomic::Ordering::Relaxed) {
        return;
    }
    NEXT.store(now + PERIOD_MS, core::sync::atomic::Ordering::Relaxed);
    if now > SAID.load(core::sync::atomic::Ordering::Relaxed) + 10_000 {
        SAID.store(now, core::sync::atomic::Ordering::Relaxed);
        let n = |i: usize| WHY[i].swap(0, core::sync::atomic::Ordering::Relaxed);
        let p = |i: usize| super::super::pointer::REPORTS[i].swap(0, core::sync::atomic::Ordering::Relaxed);
        crate::kprintln!("[dl3] mirror in 10 s: docks busy {}, no screen {}, no picture memory {}, controller busy {}, frames {}; pointer reports {} (errors {})", n(0), n(1), n(2), n(3), n(4), p(0), p(1));
    }
    let Some(mut docks) = super::DOCKS.try_lock() else { return why(0) };
    let targets: Vec<(usize, u8)> = docks.iter().enumerate().filter(|(_, d)| !d.dead).flat_map(|(i, d)| (0..2u8).filter(move |c| d.lit[usize::from(*c)]).map(move |c| (i, c))).take(TARGETS).collect();
    if targets.is_empty() {
        return why(1);
    }
    let Some(fb) = crate::grafik::fb(0) else { return why(2) };
    let Some(mut hcs) = super::super::HC.try_lock() else { return why(3) };
    let mut guard = STATE.lock();
    let state = guard.get_or_insert_with(|| crate::heap::kernel(State::new));
    if state.targets != targets.len() {
        // a screen came or went: everything is owed again
        state.hashes.fill(0);
        state.targets = targets.len();
    }
    crate::heap::kernel(|| state.look(&fb));
    let header = ella::mode_header(WIDTH, HEIGHT);
    for (t, &(d, connector)) in targets.iter().enumerate() {
        let Some(records) = crate::heap::kernel(|| state.owed(t, connector)) else { continue };
        let dock = &mut docks[d];
        let Some(hc) = hcs.iter_mut().find(|h| h.index == dock.hc) else { continue };
        let Some(stream) = dock.streams[usize::from(connector)].as_mut() else { continue };
        match crate::heap::kernel(|| video::present_then(hc, &mut dock.link, &mut dock.channel, connector, stream, &header, &records, 0)) {
            Ok(()) => {
                why(4);
                state.paid(t)
            }
            Err(e) => {
                crate::kprintln!("[dl3] slot {}: mirror stopped: {e}", dock.slot);
                dock.dead = true;
            }
        }
    }
    state.looks += 1;
    state.spent += crate::arch::uptime_ms() - now;
    if state.looks == 400 {
        crate::kprintln!("[dl3] mirror: {} ms per look on average, {} screen(s)", state.spent / 400, targets.len());
        state.looks = 0;
        state.spent = 0;
    }
}
