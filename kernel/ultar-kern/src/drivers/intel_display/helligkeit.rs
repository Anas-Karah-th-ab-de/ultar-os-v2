//! Brightness of the monitors (DDC/CI, `ultar_intel_display::ddcci`; OFFEN-PLAN 4.15): over the AUX channel of a
//! DisplayPort output, over GMBUS of an HDMI one – the wires their EDID came from. Programs ask and set it at their
//! frame buffer (`/dev/fb0`, `/dev/fb1`: `FBIO_ULTAR_BRIGHTNESS_*`, `eingabe.rs`): whoever may draw on a screen may
//! dim it, nobody else.
//!
//! A monitor needs 50 ms for each step, so nobody waits for it: a wish is noted ([`want`]) and [`poll`] sends it. Asked
//! once when a monitor is lit; a panel without the command (a laptop's own) is left alone after a few tries. While a
//! screen is off its monitor is not spoken to.

use super::device::{Device, Output};
use super::mmio::Mmio;
use super::{sleep, DEVICE};
use core::sync::atomic::{AtomicU64, Ordering};
use spin::Mutex;
use ultar_intel_display::ddcci::{Brightness, Line, ADDRESS};
use ultar_intel_display::dp::aux;
use ultar_intel_display::{gmbus, Error};

/// Screens (`/dev/fb0`, `/dev/fb1`).
const SCREENS: usize = 2;
/// Time between two turns.
const TURN_MS: u64 = 10;
static NEXT: AtomicU64 = AtomicU64::new(0);

/// The monitor of a screen: the port it hangs on (another port, or none in between: another monitor).
#[derive(Clone, Copy)]
struct Monitor {
    port: u8,
    state: Brightness,
}

static MONITORS: Mutex<[Option<Monitor>; SCREENS]> = Mutex::new([None; SCREENS]);

/// The two wires of an output.
struct Wires<'a> {
    hw: &'a mut Mmio,
    out: Output,
    ver: u8,
}

impl Line for Wires<'_> {
    fn send(&mut self, data: &[u8]) -> Result<(), Error> {
        if self.out.dp {
            aux::i2c_write(self.hw, self.out.port, self.ver, ADDRESS, data)
        } else {
            gmbus::write(self.hw, self.out.ddc_pin, ADDRESS, data)
        }
    }

    fn receive(&mut self, buf: &mut [u8]) -> Result<(), Error> {
        if self.out.dp {
            aux::i2c_receive(self.hw, self.out.port, self.ver, ADDRESS, buf)
        } else {
            gmbus::receive(self.hw, self.out.ddc_pin, ADDRESS, buf)
        }
    }
}

/// `(now, most)` of screen `idx`; `None`: its monitor has no such control, or has not said so yet.
pub fn value(idx: u8) -> Option<(u16, u16)> {
    if let Some(b) = test::monitor(idx) {
        return b;
    }
    MONITORS.lock().get(usize::from(idx))?.and_then(|m| m.state.value())
}

/// The brightness of screen `idx` shall be `value`; `false`: it cannot be set.
pub fn want(idx: u8, value: u16) -> bool {
    if let Some(done) = test::want(idx, value) {
        return done;
    }
    MONITORS.lock().get_mut(usize::from(idx)).and_then(|m| m.as_mut()).is_some_and(|m| m.state.want(value))
}

/// The output that lights screen `idx`, while it is on.
fn lit(dev: &Device, idx: usize) -> Option<Output> {
    if sleep::is_asleep(idx as u8) {
        return None;
    }
    let pipe = match idx {
        0 => sleep::first_pipe(dev)?,
        _ => dev.second.as_ref()?.pipe,
    };
    let rt = dev.pipes.get(usize::from(pipe)).filter(|r| r.active)?;
    dev.outputs.iter().copied().find(|o| o.port == rt.port && (o.dp || o.ddc_pin != 0))
}

/// From `devices::poll`: at most one short transfer, never while a mode set runs.
pub fn poll() {
    test::poll();
    let now = crate::arch::uptime_ms();
    if now < NEXT.load(Ordering::Relaxed) {
        return;
    }
    NEXT.store(now + TURN_MS, Ordering::Relaxed);
    let Some(mut g) = DEVICE.try_lock() else { return };
    let Some(dev) = g.as_mut().filter(|d| d.plat.is_xelpdp()) else { return };
    let Some(mut monitors) = MONITORS.try_lock() else { return };
    for (idx, place) in monitors.iter_mut().enumerate() {
        let Some(out) = lit(dev, idx) else {
            // (a screen that is only off keeps its monitor)
            if !sleep::is_asleep(idx as u8) {
                *place = None;
            }
            continue;
        };
        let m = match place {
            Some(m) if m.port == out.port => m,
            _ => place.insert(Monitor { port: out.port, state: Brightness::default() }),
        };
        if !m.state.busy() {
            continue;
        }
        let first = m.state.value().is_none();
        let ver = dev.plat.display_ver;
        m.state.turn(now, &mut Wires { hw: &mut dev.mmio, out, ver });
        if let (true, Some((is, most))) = (first, m.state.value()) {
            crate::kprintln!("[intel-display] screen {idx}: brightness {is} of {most} (DDC/CI, port {})", out.port);
            crate::grafik::bildschirm_ereignis(idx as u8);
        }
        return;
    }
}

/// Test kernels only (`testfehler schirm`): a monitor made of memory behind screen 0, for the way from a program to the
/// state machine and back (QEMU has no monitor that speaks DDC/CI).
mod test {
    use super::{Brightness, Line};
    use crate::testfehler::AN;
    use spin::Mutex;
    use ultar_intel_display::Error;

    /// Its brightness and what it was asked last.
    struct Memory(u16);
    static SCREEN: Mutex<Option<(Brightness, Memory)>> = Mutex::new(None);

    impl Line for Memory {
        fn send(&mut self, data: &[u8]) -> Result<(), Error> {
            if data.len() == 7 {
                self.0 = u16::from_be_bytes([data[4], data[5]]);
            }
            Ok(())
        }

        fn receive(&mut self, buf: &mut [u8]) -> Result<(), Error> {
            let [high, low] = self.0.to_be_bytes();
            let mut b = [0x6e, 0x88, 2, 0, 0x10, 0, 0, 100, high, low, 0];
            b[10] = b[..10].iter().fold(0x50, |a, x| a ^ x);
            buf.copy_from_slice(&b);
            Ok(())
        }
    }

    /// Puts the monitor there, at 30 of 100.
    pub fn plug() {
        *SCREEN.lock() = Some((Brightness::default(), Memory(30)));
        crate::grafik::bildschirm_ereignis(0);
    }

    pub fn monitor(idx: u8) -> Option<Option<(u16, u16)>> {
        if !AN || idx != 0 {
            return None;
        }
        SCREEN.lock().as_ref().map(|s| s.0.value())
    }

    pub fn want(idx: u8, value: u16) -> Option<bool> {
        if !AN || idx != 0 {
            return None;
        }
        SCREEN.lock().as_mut().map(|s| s.0.want(value))
    }

    pub fn poll() {
        if let Some((state, line)) = AN.then(|| SCREEN.try_lock()).flatten().as_mut().and_then(|s| s.as_mut()) {
            state.turn(crate::arch::uptime_ms(), line);
        }
    }
}
pub use test::plug as test_monitor;
