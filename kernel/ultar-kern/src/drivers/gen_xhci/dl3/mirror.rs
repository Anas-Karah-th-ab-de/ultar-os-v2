//! Each screen of a DL3 dock is a screen of its own: it has picture memory in RAM that programs
//! reach as `/dev/fbN` (the compositor places it beside the others, mirrors it or turns it off like
//! any monitor). If the machine has no screen of its own, the first dock screen is the console's
//! (`/dev/fb0`); the others are `/dev/fb2` and `/dev/fb3` (`/dev/fb1` is the display driver's
//! second monitor). A dock screen for which no number is left shows the first screen.
//!
//! The picture memory of each screen is compared strip by strip (64×16 pixels) at every look, and
//! what changed is encoded and sent. The dock rotates through three buffers per connector, so a changed strip is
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
const PERIOD_MS: u64 = 16;
/// After a frame went out the pictures count as moving for this long (ms): idle cores look often.
const HOT_MS: u64 = 300;
static HOT_UNTIL: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// A dock screen's picture changed a moment ago (a pointer moves, a window is dragged): an idle
/// core wakes every 250 µs instead of every 10 ms, so the next frame leaves on time – with the slow
/// tick a frame left every 20–30 ms and the pointer moved in visible steps.
pub fn hot() -> bool {
    crate::arch::uptime_ms() < HOT_UNTIL.load(core::sync::atomic::Ordering::Relaxed)
}

struct State {
    hashes: Vec<u64>,
    /// The encoded strip while some screen still owes it frames, and how many per screen.
    strips: Vec<Option<Vec<u8>>>,
    debt: Vec<[u8; TARGETS]>,
    /// The screens (places in the list of lit screens) that show this picture memory.
    users: [bool; TARGETS],
    /// Looks and milliseconds spent, for the log.
    looks: u32,
    spent: u64,
}

/// One state per picture memory in use (`/dev/fb<n>`), and which screen showed which one at the
/// last look.
struct Shown {
    states: Vec<(u8, State)>,
    plan: Vec<((u32, u8), u8)>,
}

static STATE: spin::Mutex<Shown> = spin::Mutex::new(Shown {
    states: Vec::new(),
    plan: Vec::new(),
});
/// The picture memory of the dock screens that are screens of their own: (dock, connector) and
/// the number of its `/dev/fb<n>`. The memory stays for as long as the kernel runs – a program may
/// still have it mapped when the dock is pulled.
static OWN: spin::Mutex<Vec<((u32, u8), u8, crate::efi::Framebuffer)>> =
    spin::Mutex::new(Vec::new());
static NEXT: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
/// Why looks ended early, and frames sent (for the log): no dock lock, no screen, no picture memory, no controller lock, frames.
static WHY: [core::sync::atomic::AtomicU32; 5] =
    [const { core::sync::atomic::AtomicU32::new(0) }; 5];
static SAID: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

fn why(i: usize) {
    WHY[i].fetch_add(1, core::sync::atomic::Ordering::Relaxed);
}

impl State {
    fn new() -> Self {
        Self {
            hashes: alloc::vec![0; COLS * ROWS],
            strips: (0..COLS * ROWS).map(|_| None).collect(),
            debt: alloc::vec![[0; TARGETS]; COLS * ROWS],
            users: [false; TARGETS],
            looks: 0,
            spent: 0,
        }
    }

    /// Compare every strip with the picture memory and encode what changed. The memory is read
    /// in place: a strip that did not change costs one pass over its 1024 pixels.
    fn look(&mut self, fb: &crate::efi::Framebuffer) {
        let (fw, fh, stride) = (
            (fb.width as usize).min(WIDTH),
            fb.height as usize,
            fb.stride as usize,
        );
        // SAFETY: the picture memory is `height` lines of `stride` pixels and outlives this look
        // (it is only replaced by a mode change, which this driver does not offer).
        let picture = unsafe { core::slice::from_raw_parts(fb.base as *const u32, stride * fh) };
        let pixel = |x: usize, y: usize| {
            if x < fw && y < fh {
                picture[y * stride + x]
            } else {
                0
            }
        };
        for row in 0..ROWS {
            for col in 0..COLS {
                let (x0, y0) = (col * ella::STRIP_W, row * ella::STRIP_H);
                let mut hash = 0xcbf2_9ce4_8422_2325u64;
                for y in y0..(y0 + ella::STRIP_H).min(fh) {
                    let at = y * stride + x0;
                    // two pixels a step: this pass runs over the whole picture at every look
                    for pair in
                        picture[at..at + ella::STRIP_W.min(fw.saturating_sub(x0))].chunks_exact(2)
                    {
                        hash = (hash ^ (u64::from(pair[0]) | u64::from(pair[1]) << 32))
                            .wrapping_mul(0x9e37_79b9_7f4a_7c15)
                            .rotate_left(29);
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
                    if bgr {
                        (hi, mid, lo)
                    } else {
                        (lo, mid, hi)
                    }
                });
                if let Some(e) = encoded {
                    self.hashes[index] = hash;
                    self.strips[index] = Some(e);
                    self.debt[index] = self.users.map(|u| if u { DEBT } else { 0 });
                }
            }
        }
    }

    /// The frame screen `target` is owed: the records of its strips in raster order.
    fn owed(&self, target: usize, connector: u8) -> Option<Vec<u8>> {
        let strips: Vec<&[u8]> = (0..COLS * ROWS)
            .filter(|i| self.debt[*i][target] > 0)
            .filter_map(|i| self.strips[i].as_deref())
            .collect();
        if strips.is_empty() {
            return None;
        }
        ella::records(&strips, connector)
    }

    /// Screen `target` got its frame.
    fn paid(&mut self, target: usize) {
        for i in 0..COLS * ROWS {
            self.debt[i][target] = self.debt[i][target].saturating_sub(1);
            if self.debt[i].iter().all(|d| *d == 0) {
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
            Err(alloc::string::String::from(
                "the dock's screens are driven at 1920x1080 only",
            ))
        }
    }
    fn rate(&self) -> u32 {
        60_000
    }
}

static OFFERED: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// A dock screen was lit: if the machine has no screen of its own, the dock's become its display.
pub(super) fn offer() {
    if crate::console::framebuffer().is_some()
        || OFFERED.swap(true, core::sync::atomic::Ordering::AcqRel)
    {
        return;
    }
    let Some(fb) = picture() else {
        return crate::kprintln!("[dl3] no memory for the picture");
    };
    crate::grafik::anmelden(alloc::boxed::Box::new(Screen { fb }));
    match crate::grafik::modus(fb.width, fb.height) {
        Ok(_) => {
            crate::kprintln!(
                "[dl3] the dock's screens are the display now ({}x{})",
                fb.width,
                fb.height
            );
            // the two input nodes that exist only with a screen (keyboard and pointer of the
            // machine) appear with it: say so, or a surface that started without them never opens them
            crate::input::uevent(0, "add");
            crate::input::uevent(1, "add");
        }
        Err(e) => crate::kprintln!("[dl3] the dock's screens could not become the display: {e}"),
    }
}

/// Numbers of the `/dev/fb<n>` a dock screen can be (1 is the display driver's second monitor).
const NUMBERS: [u8; 2] = [2, 3];

/// The picture memory dock screen `key` (dock, connector) shows; `place` is its place among the
/// lit screens. The first one is the console's when the dock is the machine's display; every
/// other gets memory of its own and appears as `/dev/fb<n>`; with no number left it shows fb0.
fn source(key: (u32, u8), place: usize) -> u8 {
    if place == 0 && OFFERED.load(core::sync::atomic::Ordering::Acquire) {
        return 0;
    }
    let mut own = OWN.lock();
    if let Some(e) = own.iter().find(|e| e.0 == key) {
        if crate::grafik::fb(e.1).is_none() {
            crate::grafik::weiterer_setzen(e.1, Some(e.2));
            announce(e.1, "add");
        }
        return e.1;
    }
    // a dock that was pulled and plugged in again (elsewhere) takes over the memory it left
    if let Some(e) = own.iter_mut().find(|e| crate::grafik::fb(e.1).is_none()) {
        e.0 = key;
        crate::grafik::weiterer_setzen(e.1, Some(e.2));
        announce(e.1, "add");
        return e.1;
    }
    let Some(n) = NUMBERS
        .iter()
        .copied()
        .find(|n| !own.iter().any(|e| e.1 == *n))
    else {
        return 0;
    };
    let Some(fb) = picture() else { return 0 };
    own.push((key, n, fb));
    crate::grafik::weiterer_setzen(n, Some(fb));
    crate::kprintln!(
        "[dl3] dock {} connector {}: a screen of its own, /dev/fb{n} ({}x{})",
        key.0,
        key.1,
        fb.width,
        fb.height
    );
    announce(n, "add");
    n
}

/// Screens of `before` that are not in `now` any more: their `/dev/fb<n>` goes (the memory stays).
fn gone(before: &[((u32, u8), u8)], now: &[((u32, u8), u8)]) {
    for old in before
        .iter()
        .filter(|o| o.1 != 0 && !now.iter().any(|n| n.0 == o.0))
    {
        crate::grafik::weiterer_setzen(old.1, None);
        crate::kprintln!(
            "[dl3] dock {} connector {} left: /dev/fb{} is gone",
            old.0 .0,
            old.0 .1,
            old.1
        );
        announce(old.1, "remove");
    }
}

/// Tells programs that `/dev/fb<n>` came or went (the compositor looks for displays again).
fn announce(n: u8, action: &str) {
    let vars = [
        ("DEVNAME", alloc::format!("fb{n}")),
        ("MAJOR", alloc::string::String::from("29")),
        ("MINOR", alloc::format!("{n}")),
    ];
    crate::devices::events::emit(
        action,
        &alloc::format!("/devices/virtual/graphics/fb{n}"),
        "graphics",
        &vars,
    );
}

/// Zeroed picture memory for one dock screen (1920×1080); `None` without memory.
fn picture() -> Option<crate::efi::Framebuffer> {
    const VISIBLE: u32 = 1080;
    let bytes = WIDTH * VISIBLE as usize * 4;
    // NOT-DMA: CPU memory only (read, compressed and sent through the DMA buffers of `Link`), no
    // buffer of the controller, so `mem::alloc_pages` (not `iommu::dma_alloc`)
    let base = crate::mem::alloc_pages(bytes.div_ceil(4096))?;
    // SAFETY: the pages were just allocated for this picture and are `bytes` long.
    unsafe { core::ptr::write_bytes(base as *mut u8, 0, bytes) };
    Some(crate::efi::Framebuffer {
        base,
        width: WIDTH as u32,
        height: VISIBLE,
        stride: WIDTH as u32,
        bgr: true,
    })
}

/// One look at each picture memory the screens of `plan` show; what changed is owed to them.
fn look_all(guard: &mut Shown, plan: &[((u32, u8), u8)]) {
    if guard.plan != plan {
        // a screen came or went, or shows another picture now: everything is owed again
        crate::heap::kernel(|| {
            gone(&guard.plan, &plan);
            guard.states.clear();
            guard.plan = plan.to_vec();
        });
    }
    for t in 0..plan.len() {
        let src = plan[t].1;
        if plan[..t].iter().any(|p| p.1 == src) {
            continue;
        }
        let Some(fb) = crate::grafik::fb(src) else {
            why(2);
            continue;
        };
        crate::heap::kernel(|| {
            if !guard.states.iter().any(|s| s.0 == src) {
                guard.states.push((src, State::new()));
            }
            let Some(state) = guard
                .states
                .iter_mut()
                .find(|s| s.0 == src)
                .map(|s| &mut s.1)
            else {
                return;
            };
            let mut users = [false; TARGETS];
            plan.iter()
                .enumerate()
                .filter(|(_, p)| p.1 == src)
                .for_each(|(i, _)| users[i] = true);
            state.users = users;
            state.look(&fb);
        });
    }
}

/// One core at a time does the pictures.
static RUNNING: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
/// A core that is not idle takes the pictures over when no idle core did for this long (ms).
const LATE_MS: u64 = 75;

/// From the kernel's regular poll and from the idle loop of every core (`idle`): one look at
/// each picture memory, one frame for every dock screen that is owed one.
///
/// Comparing and encoding a picture takes milliseconds, a changed one much longer. The first core
/// takes what keyboards and pointers report; while it did the pictures too, the pointer stood
/// still whenever much of a picture changed. So with more than one core the first never does
/// them, an idle core does them at once and a busy one only when they are overdue.
pub fn tick(idle: bool) {
    use core::sync::atomic::Ordering::{AcqRel, Relaxed, Release};
    let (now, more) = (
        crate::arch::uptime_ms(),
        crate::apic::ONLINE.load(Relaxed) > 1,
    );
    let due = NEXT.load(Relaxed) + if more && !idle { LATE_MS } else { 0 };
    if now < due || more && crate::percpu::id() == 0 || RUNNING.swap(true, AcqRel) {
        return;
    }
    NEXT.store(now + PERIOD_MS, Relaxed);
    pictures(now);
    RUNNING.store(false, Release);
}

fn pictures(now: u64) {
    if now > SAID.load(core::sync::atomic::Ordering::Relaxed) + 10_000 {
        SAID.store(now, core::sync::atomic::Ordering::Relaxed);
        let n = |i: usize| WHY[i].swap(0, core::sync::atomic::Ordering::Relaxed);
        let p = |i: usize| {
            super::super::pointer::REPORTS[i].swap(0, core::sync::atomic::Ordering::Relaxed)
        };
        crate::kprintln!("[dl3] mirror in 10 s: docks busy {}, no screen {}, no picture memory {}, controller busy {}, frames {}; pointer reports {} (errors {})", n(0), n(1), n(2), n(3), n(4), p(0), p(1));
    }
    let Some(mut docks) = super::DOCKS.try_lock() else {
        return why(0);
    };
    let targets: Vec<(usize, u8)> = docks
        .iter()
        .enumerate()
        .filter(|(_, d)| !d.dead)
        .flat_map(|(i, d)| {
            (0..2u8)
                .filter(move |c| d.lit[usize::from(*c)])
                .map(move |c| (i, c))
        })
        .take(TARGETS)
        .collect();
    if targets.is_empty() {
        // the last dock screen left: its `/dev/fb<n>` goes
        look_all(&mut STATE.lock(), &[]);
        return why(1);
    }
    let keys: Vec<(u32, u8)> = targets.iter().map(|&(d, c)| (docks[d].slot, c)).collect();
    let plan: Vec<((u32, u8), u8)> = crate::heap::kernel(|| {
        keys.iter()
            .enumerate()
            .map(|(t, k)| (*k, source(*k, t)))
            .collect()
    });
    let mut guard = STATE.lock();
    look_all(&mut guard, &plan);
    let header = ella::mode_header(WIDTH, HEIGHT);
    for (t, &(d, connector)) in targets.iter().enumerate() {
        let Some(state) = guard
            .states
            .iter_mut()
            .find(|x| x.0 == plan[t].1)
            .map(|x| &mut x.1)
        else {
            continue;
        };
        let Some(records) = crate::heap::kernel(|| state.owed(t, connector)) else {
            continue;
        };
        let dock = &mut docks[d];
        // the controller only while a frame goes out: between two frames the first core takes
        // what the input devices reported (a frame that finds it busy stays owed)
        let Some(mut hcs) = super::super::HC.try_lock() else {
            why(3);
            continue;
        };
        let Some(hc) = hcs.iter_mut().find(|h| h.index == dock.hc) else {
            continue;
        };
        let Some(stream) = dock.streams[usize::from(connector)].as_mut() else {
            continue;
        };
        match crate::heap::kernel(|| {
            video::present_then(
                hc,
                &mut dock.link,
                &mut dock.channel,
                connector,
                stream,
                &header,
                &records,
                0,
            )
        }) {
            Ok(()) => {
                HOT_UNTIL.store(now + HOT_MS, core::sync::atomic::Ordering::Relaxed);
                why(4);
                state.paid(t)
            }
            Err(e) => {
                crate::kprintln!("[dl3] slot {}: mirror stopped: {e}", dock.slot);
                dock.dead = true;
            }
        }
    }
    let Some(state) = guard.states.first_mut().map(|x| &mut x.1) else {
        return;
    };
    state.looks += 1;
    state.spent += crate::arch::uptime_ms() - now;
    if state.looks == 400 {
        crate::kprintln!(
            "[dl3] {} ms per look on average, {} screen(s), pictures {:?}",
            state.spent / 400,
            targets.len(),
            plan.iter().map(|p| p.1).collect::<Vec<_>>()
        );
        state.looks = 0;
        state.spent = 0;
    }
}
