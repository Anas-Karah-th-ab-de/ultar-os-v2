//! Sound beside the picture (OFFEN-PLAN 4.12): tells the display engine which picture takes sound along
//! (`ultar_intel_display::audio`) and the sound driver what the monitor plays (`gen_hda/bild.rs` asks [`sink`]).
//!
//! On unless `-ton` stands in `\ultar\intel-display-mehr` (at run time `-ton` and `+ton`: `guard::choose`). The clock between
//! the two halves runs from the driver's start, before the sound controller looks for its codecs
//! ([`Device::sound_power`]). Then [`poll`] follows the screens: it switches sound on once a picture runs, and off when its
//! cable is pulled; whoever ends a picture ends its sound first ([`Device::sound_off`]).

use super::device::Device;
use super::hdmi::is_hdmi;
use super::{guard, sleep, DEVICE};
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use spin::Mutex;
use ultar_hda::eld::{Eld, Plug};
use ultar_intel_display::audio::{self, Out};
use ultar_intel_display::optin::More;
use ultar_intel_display::{cdclk, regs, tc};

/// A picture that takes sound along.
#[derive(Clone, Debug)]
struct Playing {
    /// Another one each time a sound starts.
    serial: u64,
    pipe: u8,
    port: u8,
    out: Out,
    eld: Eld,
    /// Nobody was at the port when it was looked at last.
    missed: bool,
}

static PLAYING: Mutex<Vec<Playing>> = Mutex::new(Vec::new());
static SERIAL: AtomicU64 = AtomicU64::new(1);
/// The display clock (kHz) the clock between the two halves was set up for; 0: that one does not run.
static CLOCK: AtomicU32 = AtomicU32::new(0);
/// How often that one was started.
static STARTS: AtomicU32 = AtomicU32::new(0);

/// A monitor that plays sound: (the serial number of its sound, the port, what it plays). Of two the one that was first.
pub fn sink() -> Option<(u64, u8, Eld)> {
    let playing = PLAYING.lock();
    playing.first().map(|p| (p.serial, p.port, p.eld.clone()))
}

/// While the clock between the two halves runs: which start of it this is. With each the display's codec comes up anew.
pub fn clock() -> Option<u32> {
    (CLOCK.load(Ordering::Relaxed) != 0).then(|| STARTS.load(Ordering::Relaxed))
}

/// Line for `/proc/ultar/anzeige`: `ton-bild=<name>`, nothing without a monitor that plays.
pub fn text() -> String {
    sink().map_or_else(String::new, |(_, _, e)| alloc::format!("ton-bild={}\n", e.name))
}

fn wanted() -> bool {
    guard::more().has(More::SOUND)
}

impl Device {
    /// The clock between display engine and sound controller: at the driver's start, before the controller looks for its
    /// codecs, and again when the display core had no power. It follows the display clock. Without a picture nothing here
    /// has power for certain; then it waits for one.
    pub(super) fn sound_power(&mut self) {
        if !wanted() || !self.plat.can_modeset() || !self.pipes.iter().any(|r| r.active) {
            return;
        }
        let ver = self.plat.display_ver;
        let clock = cdclk::read(&mut self.mmio, ver).or(self.boot.cdclk_khz).unwrap_or(192_000);
        match CLOCK.load(Ordering::Relaxed) {
            0 => {
                audio::power(&mut self.mmio, ver, clock);
                STARTS.fetch_add(1, Ordering::Relaxed);
            }
            before if before != clock => audio::stamps(&mut self.mmio, ver, clock),
            _ => return,
        }
        CLOCK.store(clock, Ordering::Relaxed);
    }

    /// A monitor is at the port of a running picture.
    fn there(&mut self, port: u8) -> bool {
        let wiring = self.wiring_of(port);
        self.is_panel(port) || tc::lit_fate(&mut self.mmio, port, wiring) == tc::Fate::Keep
    }

    /// The sound of a monitor whose cable was pulled ends, also where its picture runs on (the only screen). Seen twice: a
    /// monitor may let go for a moment.
    fn end_pulled(&mut self) {
        let mut gone = Vec::new();
        for s in PLAYING.lock().iter_mut() {
            let missed = !self.there(s.port);
            if missed && s.missed {
                gone.push(s.pipe);
            }
            s.missed = missed;
        }
        for p in gone {
            self.sound_off(p);
        }
    }

    /// The picture of pipe `p` is about to end: its sound first.
    pub(super) fn sound_off(&mut self, p: u8) {
        let ended = {
            let mut playing = PLAYING.lock();
            let at = playing.iter().position(|s| s.pipe == p);
            at.map(|i| playing.remove(i))
        };
        let Some(s) = ended else { return };
        let frames = regs::pipe(p, regs::FRMCOUNT);
        audio::off(&mut self.mmio, p, s.out, |hw| super::mmio::next_frame(hw, frames));
        crate::kprintln!("[intel-display] pipe {p}: sound off");
    }

    /// A running picture whose monitor plays sound and has none yet: (pipe, port, way out, what it plays).
    fn silent(&mut self) -> Option<Playing> {
        let first = sleep::first_pipe(self).filter(|_| !sleep::is_asleep(0)).map(|p| (p, self.sink.edid.clone()));
        let second = self.second.as_ref().filter(|_| !sleep::is_asleep(1)).map(|s| (s.pipe, s.sink.edid.clone()));
        for (pipe, edid) in first.into_iter().chain(second) {
            let Some(rt) = self.pipes.get(usize::from(pipe)).filter(|r| r.active).copied() else { continue };
            if PLAYING.lock().iter().any(|s| s.pipe == pipe) {
                continue;
            }
            let hdmi = self.outputs.iter().any(|o| o.port == rt.port && is_hdmi(o));
            let (plug, out) = match hdmi {
                true => (Plug::Hdmi, Out::Hdmi(rt.timing.clock)),
                false => (Plug::DisplayPort, Out::DisplayPort),
            };
            let eld = Eld::of_edid(edid.as_deref().unwrap_or_default(), plug).filter(Eld::plays);
            if let Some(eld) = eld.filter(|_| self.there(rt.port)) {
                let serial = SERIAL.fetch_add(1, Ordering::Relaxed);
                return Some(Playing { serial, pipe, port: rt.port, out, eld, missed: false });
            }
        }
        None
    }
}

/// From `devices::poll`, about twice a second: a picture that runs gets its sound, a pulled cable ends it. Never waits for a
/// mode set.
pub fn poll() {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let now = crate::arch::uptime_ms();
    if now < NEXT.load(Ordering::Relaxed) {
        return;
    }
    NEXT.store(now + 500, Ordering::Relaxed);
    let Some(mut g) = DEVICE.try_lock() else { return };
    // (asked under the lock, under which `-ton` ends every sound)
    let Some(dev) = g.as_mut().filter(|d| wanted() && d.plat.can_modeset() && !sleep::resting()) else { return };
    dev.sound_power();
    dev.end_pulled();
    let Some(s) = dev.silent() else { return };
    let frames = regs::pipe(s.pipe, regs::FRMCOUNT);
    audio::on(&mut dev.mmio, s.pipe, s.out, |hw| super::mmio::next_frame(hw, frames));
    crate::kprintln!("[intel-display] pipe {} port {}: sound to {:?}, {:?}", s.pipe, s.port, s.eld.name, s.out);
    PLAYING.lock().push(s);
}

/// The display core loses its power, and the clock between the two halves with it.
pub(super) fn core_off() {
    CLOCK.store(0, Ordering::Relaxed);
}

/// `-ton`: every sound ends, the pictures stay (and the clock, which nobody hears).
pub(super) fn switched_off() {
    if let Some(dev) = DEVICE.lock().as_mut() {
        for p in 0..dev.plat.pipes {
            dev.sound_off(p);
        }
    }
}
