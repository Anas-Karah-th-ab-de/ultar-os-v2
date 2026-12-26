//! A second monitor (extended desktop): a further output whose monitor answers (DisplayPort over
//! AUX, HDMI/DVI over DDC) is lit on a free pipe at its preferred EDID mode, with its own kernel
//! buffer. The kernel's display layer offers it as `/dev/fb1` (`grafik::fb`); the compositor
//! places it next to the first one.
//!
//! Lit at probe and when a monitor is plugged in later: [`hotplug_poll`] looks at the connectors
//! from the kernel's polling path (at most every 500 ms) and turns the second monitor on or off;
//! each change is a uevent (`graphics`, `fb1`), on which the compositor looks for displays again.
//! Both pipes take their own half of the display buffer (DDB), so the first picture is not
//! touched; the display clock is not raised while a pipe runs – a second mode that needs more
//! clock is refused (and reported).

use super::device::{Device, Output, Sink};
use super::hdmi::Link;
use super::DEVICE;
use crate::efi::Framebuffer;
use alloc::format;
use alloc::string::String;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use ultar_intel_display::hotplug;
use ultar_intel_display::mode::Timing;
use ultar_intel_display::modelist;
use ultar_intel_display::plane::{self, PlaneConfig};
use ultar_intel_display::tc;

/// The lit second monitor.
#[derive(Clone)]
pub struct Second {
    /// Pipe it runs on.
    pub pipe: u8,
    /// Output (port).
    pub port: u8,
    /// What the CPU draws into (aperture).
    pub fb: Framebuffer,
    /// Its modes and EDID.
    pub sink: Sink,
    /// How it is driven.
    pub link: Link,
}

/// A new buffer of the size of `t`, lit on pipe `p` / output `o` over `link`. The buffer stays
/// with the device (released once no plane shows it); a failed mode set restored the previous
/// mode.
pub fn light(
    dev: &mut Device,
    p: u8,
    o: Output,
    t: Timing,
    link: Link,
) -> Result<Framebuffer, String> {
    let (w, h) = (u32::from(t.hdisplay), u32::from(t.vdisplay));
    let mut buf = dev.new_buffer(w, h).map_err(|e| format!("{e}"))?;
    let Some(cpu) = dev.aperture_addr(&buf) else {
        dev.free_buffer(buf);
        return Err(String::from("the processor cannot draw into a new picture on this graphics chip"));
    };
    buf.draw(|_, _| 0);
    let cfg = PlaneConfig {
        surf: buf.gtt,
        pitch: buf.pitch,
        width: buf.width,
        height: buf.height,
        format: plane::XRGB8888,
    };
    let r = dev.modeset_link(p, o, t, cfg, link);
    let fb = Framebuffer {
        base: cpu,
        width: w,
        height: h,
        stride: buf.pitch / 4,
        bgr: true,
    };
    // kept in both cases: after a failure the plane may still scan it out until the next
    // blank; it is released once nothing shows it
    dev.hold(buf);
    match r {
        Ok(()) => Ok(fb),
        Err(e) => {
            dev.release_unshown(&[]);
            Err(format!("mode set failed: {e}"))
        }
    }
}

/// The first output no pipe drives whose monitor answers, with its link.
pub(super) fn free_output(dev: &mut Device) -> Option<(Output, Link)> {
    let mut busy: alloc::vec::Vec<u8> = dev
        .pipes
        .iter()
        .filter(|r| r.active)
        .map(|r| r.port)
        .collect();
    busy.extend(super::sleep::held().1);
    let candidates: alloc::vec::Vec<Output> = dev
        .outputs
        .iter()
        .copied()
        .filter(|o| (o.dp || o.hdmi) && !busy.contains(&o.port))
        .collect();
    candidates
        .into_iter()
        .find_map(|o| dev.link_of(o).map(|l| (o, l)))
}

/// Lights a second monitor when one is attached (probe).
pub fn light_at_probe(dev: &mut Device) {
    match light_free(dev) {
        Ok(Some(s)) => crate::kprintln!(
            "[intel-display] second monitor: pipe {} port {} {}x{}",
            s.pipe,
            s.port,
            s.fb.width,
            s.fb.height
        ),
        Ok(None) => {}
        Err(e) => crate::kprintln!("[intel-display] second monitor not lit: {e}"),
    }
}

fn light_free(dev: &mut Device) -> Result<Option<Second>, String> {
    if dev.second.is_some() || !dev.plat.can_modeset() || !dev.pipes.iter().any(|r| r.active) {
        return Ok(None);
    }
    let Some((o, link)) = free_output(dev) else {
        return Ok(None);
    };
    let held = super::sleep::held().0;
    let p = dev
        .pipes
        .iter()
        .enumerate()
        .position(|(q, r)| !r.active && !held.contains(&(q as u8)))
        .ok_or("no free pipe")? as u8;
    let mut sink = dev.read_sink(o, None);
    sink.modes.retain(|t| link.carries(t));
    let t = *sink.modes.first().ok_or("the monitor has no usable mode")?;
    let fb = light(dev, p, o, t, link)?;
    let s = Second {
        pipe: p,
        port: o.port,
        fb,
        sink,
        link,
    };
    dev.second = Some(s.clone());
    crate::grafik::zweiter_setzen(Some((fb, &SCREEN)));
    Ok(Some(s))
}

/// The computer started without a monitor (`grafik::ersatz_einrichten`): the first one that answers now
/// is lit on the first pipe – in the size of the stand-in where it has it – and takes `/dev/fb0`
/// over. `None`: no monitor, or not needed.
fn light_first(dev: &mut Device) -> Option<Result<Framebuffer, String>> {
    if !crate::grafik::ersatz_zeigt() || !dev.plat.can_modeset() || dev.pipes.iter().any(|r| r.active) {
        return None;
    }
    let (o, link) = free_output(dev)?;
    let mut sink = dev.read_sink(o, None);
    sink.modes.retain(|t| link.carries(t));
    let Some(first) = sink.modes.first().copied() else {
        return Some(Err(String::from("the monitor has no usable mode")));
    };
    let size = |t: &Timing| (u32::from(t.hdisplay), u32::from(t.vdisplay));
    let sizes: alloc::vec::Vec<(u32, u32)> = sink.modes.iter().map(size).collect();
    let (w, h) = crate::grafik::erste_groesse(&sizes, size(&first));
    let t = modelist::pick(&sink.modes, w, h, 0).unwrap_or(first);
    let fb = super::guard::around_switch(|| light(dev, 0, o, t, link));
    if fb.is_ok() {
        dev.sink = sink;
    }
    Some(fb)
}

/// Turns the second monitor off (unplugged): `/dev/fb1` gone, pipe off, buffer released.
fn turn_off(dev: &mut Device) {
    let Some(s) = dev.second.take() else {
        return;
    };
    crate::grafik::zweiter_setzen(None);
    dev.disable_pipe(s.pipe);
    dev.release_unshown(&[]);
    crate::kprintln!("[intel-display] second monitor on port {} gone", s.port);
}

/// The driver leaves the device: `/dev/fb1` goes; its pipe goes off with the others (`leave.rs`).
pub(super) fn leave(dev: &mut Device) {
    PULLED.store(false, Ordering::Relaxed);
    if dev.second.take().is_some() {
        crate::grafik::zweiter_setzen(None);
        uevent("remove");
    }
}

/// The second monitor was pulled while it was off: `/dev/fb1` goes (pipe is off already).
pub(super) fn forget(dev: &mut Device) {
    if let Some(s) = dev.second.take() {
        crate::grafik::zweiter_setzen(None);
        uevent("remove");
        crate::kprintln!(
            "[intel-display] second monitor on port {} gone while off",
            s.port
        );
    }
}

/// Tells programs that `/dev/fb1` came or went.
fn uevent(action: &str) {
    crate::grafik::zweiter_ereignis(action);
}

/// The second monitor was pulled and only put to sleep: `/dev/fb1` and its buffer stay, so the
/// compositor keeps drawing into the same memory. Taking `/dev/fb1` away while it was drawn into
/// froze the whole machine on the Beelink (30.11.2026, DP on port 6 pulled).
static PULLED: AtomicBool = AtomicBool::new(false);

/// The second monitor is gone: its pipe sleeps (as with Super+P); when that is not possible it is
/// turned off for good.
fn pulled(dev: &mut Device) {
    let port = dev.second.as_ref().map_or(0, |s| s.port);
    match super::sleep::sleep(dev, 1) {
        Ok(()) => {
            PULLED.store(true, Ordering::Relaxed);
            crate::kprintln!("[intel-display] second monitor on port {port} pulled; /dev/fb1 stays");
        }
        Err(e) => {
            crate::kprintln!("[intel-display] second monitor on port {port} pulled ({e})");
            turn_off(dev);
            uevent("remove");
        }
    }
}

/// A pulled second monitor answers again on its port: its pipe wakes with the old picture.
fn replugged(dev: &mut Device) {
    let Some(port) = dev.second.as_ref().map(|s| s.port) else {
        PULLED.store(false, Ordering::Relaxed);
        return;
    };
    if !hotplug::connected(&mut dev.mmio, port) {
        return;
    }
    PULLED.store(false, Ordering::Relaxed);
    match super::sleep::wake(dev, 1) {
        Ok(()) => crate::kprintln!("[intel-display] second monitor on port {port} back"),
        Err(e) => crate::kprintln!("[intel-display] second monitor on port {port} not lit again: {e}"),
    }
}

/// Earliest uptime (ms) of the next look at the connectors.
static NEXT_POLL: AtomicU64 = AtomicU64::new(0);

/// What became of the second monitor that is lit; `true`: the look at the connectors ends here.
fn lit_changed(dev: &mut Device) -> bool {
    // a second monitor switched off is not looked at (its port is disconnected on purpose)
    let lit = dev
        .second
        .as_ref()
        .map(|s| s.port)
        .filter(|p| !super::sleep::is_asleep(1) && !dev.is_panel(*p));
    if let Some(p) = lit {
        let wiring = dev.wiring_of(p);
        match tc::lit_fate(&mut dev.mmio, p, wiring) {
            tc::Fate::Keep => {}
            tc::Fate::Gone => {
                pulled(dev);
                return true;
            }
            tc::Fate::Rerouted => {
                // a dock took the place of the monitor on this socket (or the reverse): the link
                // is taken down and built again on the other route
                pulled(dev);
                replugged(dev);
                return true;
            }
        }
    }
    false
}

/// Lights a second monitor that was plugged in.
fn light_plugged(dev: &mut Device) {
    match light_free(dev) {
        Ok(Some(s)) => {
            crate::kprintln!(
                "[intel-display] monitor plugged in: pipe {} port {} {}x{}",
                s.pipe,
                s.port,
                s.fb.width,
                s.fb.height
            );
            uevent("add");
        }
        Ok(None) => {}
        Err(e) => crate::kprintln!("[intel-display] plugged-in monitor not lit: {e}"),
    }
}

/// Hot-plug at run time, from the kernel's polling path: a second monitor that was plugged in is
/// lit, one that was pulled is turned off. Never waits for a running mode set.
pub fn hotplug_poll() {
    let now = crate::arch::uptime_ms();
    if now < NEXT_POLL.load(Ordering::Relaxed) {
        return;
    }
    NEXT_POLL.store(now + 500, Ordering::Relaxed);
    let Some(mut g) = DEVICE.try_lock() else {
        return;
    };
    let Some(dev) = g.as_mut() else {
        return;
    };
    super::sleep::again(dev);
    if super::sleep::resting() {
        return;
    }
    super::first::look(dev);
    if dev.poll_hotplug() == 0 {
        return;
    }
    if lit_changed(dev) {
        return;
    }
    if PULLED.load(Ordering::Relaxed) {
        replugged(dev);
        return;
    }
    match light_first(dev) {
        Some(Ok(fb)) => {
            // (the display layer asks this driver for its modes: not under the device's lock)
            drop(g);
            if !crate::grafik::ersatz_abloesen("intel-display", fb) {
                crate::kprintln!("[intel-display] first monitor lit, /dev/fb0 stays: a program maps it");
            }
            return;
        }
        Some(Err(e)) => {
            crate::kprintln!("[intel-display] first monitor not lit: {e}");
            return;
        }
        None => {}
    }
    light_plugged(dev);
}

/// `anzeige zweiter`: looks for a second monitor again.
pub fn search() -> String {
    let mut g = DEVICE.lock();
    let Some(dev) = g.as_mut() else {
        return String::from("no Intel display device");
    };
    match light_free(dev) {
        Ok(Some(s)) => {
            uevent("add");
            format!(
                "pipe {} port {} {}x{}",
                s.pipe, s.port, s.fb.width, s.fb.height
            )
        }
        Ok(None) if dev.second.is_some() => String::from("a second monitor runs already"),
        Ok(None) => String::from("no further monitor answers"),
        Err(e) => e,
    }
}

/// Switches the second monitor to `w`×`h` at `mhz` (0: its preferred rate for that size).
pub fn switch(w: u32, h: u32, mhz: u32) -> Result<Framebuffer, String> {
    let mut g = DEVICE.lock();
    let dev = g.as_mut().ok_or("no Intel display device")?;
    let s = dev.second.clone().ok_or("no second monitor")?;
    if super::sleep::is_asleep(1) {
        return Err(String::from("the second monitor is off"));
    }
    let t = modelist::pick(&s.sink.modes, w, h, mhz)
        .ok_or_else(|| format!("{w}x{h} is not a mode of this monitor"))?;
    let rt = dev.pipes[s.pipe as usize];
    if rt.active && rt.timing.same_signal(&t) {
        return Ok(s.fb);
    }
    let o = dev
        .outputs
        .iter()
        .copied()
        .find(|o| o.port == s.port)
        .ok_or("output gone")?;
    let link = dev.link_of(o).ok_or("the monitor does not answer")?;
    let same_size = (t.hdisplay, t.vdisplay) == (rt.timing.hdisplay, rt.timing.vdisplay);
    let fb = match rt.plane.filter(|_| rt.active && same_size) {
        // another refresh rate only: the surface stays
        Some(plane) => {
            dev.modeset_link(s.pipe, o, t, plane, link)
                .map_err(|e| format!("mode set failed: {e}"))?;
            s.fb
        }
        None => light(dev, s.pipe, o, t, link)?,
    };
    if let Some(sec) = dev.second.as_mut() {
        sec.fb = fb;
    }
    Ok(fb)
}

/// The buffer the second monitor showed before a switch may go once the program draws into the
/// new one.
pub fn switched() {
    if let Some(dev) = DEVICE.lock().as_mut() {
        dev.release_unshown(&[]);
    }
}

/// Modes (as listed to a person) and EDID of the second monitor.
fn sink() -> Option<Sink> {
    DEVICE
        .try_lock()?
        .as_ref()?
        .second
        .as_ref()
        .map(|s| s.sink.clone())
}

/// The second monitor as the display layer sees it.
struct Screen;
static SCREEN: Screen = Screen;

impl crate::grafik::Zweiter for Screen {
    fn modi(&self) -> alloc::vec::Vec<(u32, u32, u32)> {
        let l = modelist::entries(&sink().map(|s| s.modes).unwrap_or_default());
        l.iter().map(|e| (e.width, e.height, e.refresh_mhz)).collect()
    }
    fn edid(&self) -> Option<alloc::vec::Vec<u8>> {
        sink()?.edid
    }
    fn schalten(&self, w: u32, h: u32, mhz: u32) -> Result<Framebuffer, String> {
        super::guard::around_switch(|| switch(w, h, mhz))
    }
    fn umgeschaltet(&self) {
        switched();
    }
}
