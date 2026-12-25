//! Sound beside the picture (OFFEN-PLAN 4.12): tells the display engine which picture takes sound along
//! (`ultar_intel_display::audio`) and the sound driver what the monitor plays (`gen_hda/bild.rs` asks [`sink`]).
//!
//! Off until the word `ton` is named (`\ultar\intel-display-mehr`, or `+ton` at run time: `guard::choose`) – no
//! machine has proven it yet. [`poll`] follows the screens: it switches sound on once a picture runs; whoever ends a
//! picture ends its sound first ([`Device::sound_off`]).

use super::device::Device;
use super::hdmi::is_hdmi;
use super::{guard, sleep, DEVICE};
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use spin::Mutex;
use ultar_hda::eld::{Eld, Plug};
use ultar_intel_display::audio::{self, Out};
use ultar_intel_display::optin::More;
use ultar_intel_display::regs;

/// A picture that takes sound along.
#[derive(Clone, Debug)]
struct Playing {
    pipe: u8,
    port: u8,
    out: Out,
    eld: Eld,
}

static PLAYING: Mutex<Vec<Playing>> = Mutex::new(Vec::new());
/// Counts what starts and ends: a number seen before means the same monitor.
static SERIAL: AtomicU64 = AtomicU64::new(1);
/// The clock between the two halves runs.
static POWERED: AtomicBool = AtomicBool::new(false);

/// A monitor that plays sound: (its serial number, the port, what it plays).
pub fn sink() -> Option<(u64, u8, Eld)> {
    let playing = PLAYING.lock();
    playing.first().map(|p| (SERIAL.load(Ordering::Relaxed), p.port, p.eld.clone()))
}

/// Line for `/proc/ultar/anzeige`: `ton-bild=<name>`, nothing without a monitor that plays.
pub fn text() -> String {
    sink().map_or_else(String::new, |(_, _, e)| alloc::format!("ton-bild={}\n", e.name))
}

fn wanted() -> bool {
    guard::more().has(More::SOUND)
}

impl Device {
    /// The clock between display engine and sound controller; before the controller looks for its codecs.
    pub(super) fn sound_power(&mut self) {
        if wanted() && self.plat.can_modeset() && !POWERED.swap(true, Ordering::Relaxed) {
            let clock = self.boot.cdclk_khz.unwrap_or(192_000);
            audio::power(&mut self.mmio, self.plat.display_ver, clock);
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
        SERIAL.fetch_add(1, Ordering::Relaxed);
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
            if let Some(eld) = Eld::of_edid(edid.as_deref().unwrap_or_default(), plug).filter(Eld::plays) {
                return Some(Playing { pipe, port: rt.port, out, eld });
            }
        }
        None
    }
}

/// From `devices::poll`, about twice a second: a picture that runs gets its sound. Never waits for a mode set.
pub fn poll() {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let now = crate::arch::uptime_ms();
    if !wanted() || now < NEXT.load(Ordering::Relaxed) {
        return;
    }
    NEXT.store(now + 500, Ordering::Relaxed);
    let Some(mut g) = DEVICE.try_lock() else { return };
    let Some(dev) = g.as_mut().filter(|d| d.plat.can_modeset() && !sleep::resting()) else { return };
    dev.sound_power();
    let Some(s) = dev.silent() else { return };
    let frames = regs::pipe(s.pipe, regs::FRMCOUNT);
    audio::on(&mut dev.mmio, s.pipe, s.out, |hw| super::mmio::next_frame(hw, frames));
    crate::kprintln!("[intel-display] pipe {} port {}: sound to {:?}, {:?}", s.pipe, s.port, s.eld.name, s.out);
    PLAYING.lock().push(s);
    SERIAL.fetch_add(1, Ordering::Relaxed);
}

/// The display core loses its power, and the clock between the two halves with it.
pub(super) fn core_off() {
    POWERED.store(false, Ordering::Relaxed);
}

/// `-ton`: every sound ends, the pictures stay.
pub(super) fn switched_off() {
    if let Some(dev) = DEVICE.lock().as_mut() {
        for p in 0..dev.plat.pipes {
            dev.sound_off(p);
        }
    }
    POWERED.store(false, Ordering::Relaxed);
}
