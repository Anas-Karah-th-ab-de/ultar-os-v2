//! Intel display driver of the Ultar kernel (display 14: Meteor Lake / Arrow Lake, e.g. the Arc
//! 140T 8086:7d51 of the Beelink GTi15 Ultra; display 9 Comet Lake: takeover only).
//!
//! Stage A: takes over what the UEFI GOP set up without a visible change (pipes, ports, plane),
//! maps kernel buffers into the GGTT and flips the primary plane to them, reads vertical blanks
//! from the pipe's frame counter and time stamp, checks scan-out with the pipe CRC, watches
//! hot-plug and reads EDID over AUX/DDC. Stage B: DisplayPort mode set on the Type-C ports.
//! The logic lives in `drivers/kernel/intel-display` (pure, tested on the host); this module adds
//! MMIO, memory and the kernel interfaces. Documentation: `docs/archiv/integration/intel-display.md`.
//!
//! On by default with a start guard (`guard.rs`, rules in `ultar_intel_display::optin`): a start
//! with the driver that did not finish brings the next start back to the firmware picture; `off`
//! in `\ultar\intel-display` or the boot option `ultar.intel_display=off` keep it for good or for
//! one start. Then the driver only reads what the firmware runs, reports it, and the console
//! stays on the firmware framebuffer.

pub mod anzeige;
pub mod buffer;
pub mod connector;
pub mod device;
mod first;
pub mod gt;
pub mod gt_exec;
pub mod gt_hang;
pub mod gt_irq;
mod gt_power;
pub mod gt_job;
pub mod gt_mem;
pub mod gt_run;
pub mod gt_slpc;
pub mod gt_start;
pub mod gt_uapi;
pub mod gt_userptr;
pub mod gt_vm;
pub mod guard;
pub mod hdmi;
pub mod helligkeit;
pub mod ton;
mod leave;
pub mod mmio;
pub mod opregion;
mod panel;
pub mod second;
pub mod selftest;
pub mod sleep;
pub mod stage_b;

use crate::driver::{Driver, Result};
use crate::pci::PciDev;
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use device::Device;
use mmio::Mmio;
use spin::Mutex;
use ultar_intel_display::{optin, platform, readout, Platform};

/// The driver.
pub struct Drv;
/// The driver instance for `drivers::ALL`.
pub static DRV: Drv = Drv;

/// The bound device (one integrated GPU per machine).
pub static DEVICE: Mutex<Option<Device>> = Mutex::new(None);

/// Takes `ultar.intel_display=on|off` out of the first `n` UEFI load option units (the A/B start
/// chain refuses unknown `ultar.` words) and returns the remaining length.
pub fn take_boot_option(options: &mut [u16], n: usize) -> usize {
    // runs before the heap exists: in place, no allocation
    let n = n.min(options.len());
    let (len, on) = optin::take_option(&mut options[..n]);
    guard::boot_option(on);
    len
}

/// Not driven this start: identification and readout only (no PCI command, no register write).
fn read_only(d: &PciDev, plat: Platform, bar0: u64, size: u64, why: optin::Why) -> String {
    let how = format!("{}; console: anzeige treiber=auto|on|off", why.text());
    if d.r32(0x04) & 0x2 == 0 {
        return format!(
            "{} display {}: not driven, memory decoding off ({how})",
            plat.name, plat.display_ver
        );
    }
    let Some(mut mmio) = Mmio::new(bar0, size) else {
        return format!(
            "{} display {}: not driven, BAR0 too small",
            plat.name, plat.display_ver
        );
    };
    let pipes = match readout::read_all(&mut mmio, &plat) {
        Ok(r) => {
            let v: alloc::vec::Vec<String> = r
                .pipes
                .iter()
                .map(|a| {
                    format!(
                        "pipe {} -> port {} {}x{}",
                        a.pipe, a.port, a.timing.hdisplay, a.timing.vdisplay
                    )
                })
                .collect();
            if v.is_empty() {
                String::from("no active pipe")
            } else {
                v.join(", ")
            }
        }
        Err(e) => format!("readout: {e}"),
    };
    format!(
        "{} display {}: not driven, read only ({pipes}); {how}",
        plat.name, plat.display_ver
    )
}

impl Driver for Drv {
    fn name(&self) -> &'static str {
        "intel-display"
    }

    fn matches(&self, d: &PciDev) -> bool {
        d.vendor == 0x8086 && d.class == 0x03 && platform::lookup(d.device).is_ok()
    }

    fn probe(&self, d: &PciDev) -> Result<()> {
        let plat = platform::lookup(d.device).map_err(|e| format!("{e}"))?;
        let bar0 = d.bars[0].filter(|b| !b.io).ok_or("BAR0 missing")?;
        if let Err(why) = guard::allowed(d.device) {
            return Err(read_only(d, plat, bar0.addr, bar0.size, why));
        }
        if DEVICE.lock().is_some() {
            return Err(String::from("an Intel display device is bound already"));
        }
        d.enable();
        let mmio = Mmio::new(bar0.addr, bar0.size).ok_or("BAR0 smaller than 16 MiB")?;
        let aperture = d.bars[2]
            .filter(|b| !b.io && b.size > 0)
            .map(|b| (b.addr, b.size));
        let vbt = opregion::vbt(d);
        let mut dev = Device::takeover(mmio, plat, (d.bus, d.dev, d.func), vbt, aperture)
            .map_err(|e| format!("{e}"))?;
        dev.collect_modes();
        second::light_at_probe(&mut dev);
        // (the sound controller comes later on the bus: it finds the display's codec at its own start)
        dev.sound_power();
        // the GT with GMD_ID and GuC submission came with display 14 (Meteor Lake)
        if plat.display_ver >= 14 {
            gt::probe(&mut dev.mmio);
        }
        crate::kprintln!(
            "[intel-display] {} display {}: {}",
            plat.name,
            plat.display_ver,
            summary(&dev)
        );
        *DEVICE.lock() = Some(dev);
        crate::grafik::anmelden(Box::new(anzeige::IntelAnzeige));
        leave::back();
        Ok(())
    }

    fn can_remove(&self) -> core::result::Result<(), &'static str> {
        Ok(())
    }

    fn in_use(&self, _d: &PciDev) -> bool {
        leave::in_use()
    }

    fn remove(&self, d: &PciDev) -> Result<()> {
        leave::remove(d)
    }
}

fn summary(dev: &Device) -> String {
    let active: alloc::vec::Vec<String> = dev
        .boot
        .found
        .iter()
        .map(|a| {
            format!(
                "pipe {} -> port {} {}x{}",
                a.pipe, a.port, a.timing.hdisplay, a.timing.vdisplay
            )
        })
        .collect();
    let second = dev.second.as_ref().map_or(String::new(), |s| {
        let kind = match s.link {
            hdmi::Link::Dp(_) => "DP",
            hdmi::Link::Hdmi { dvi: false, .. } => "HDMI",
            hdmi::Link::Hdmi { dvi: true, .. } => "DVI",
        };
        format!(
            ", second: pipe {} -> port {} {}x{} {kind}",
            s.pipe, s.port, s.fb.width, s.fb.height
        )
    });
    format!(
        "{} output(s){}, {}, {} mode(s){second}",
        dev.outputs.len(),
        if dev.outputs_from_vbt {
            " from VBT"
        } else {
            ""
        },
        if active.is_empty() {
            String::from("no active pipe")
        } else {
            active.join(", ")
        },
        dev.sink.modes.len()
    )
}

/// One line for `/proc/ultar/geraet` style reports. Does not wait while a mode set holds the
/// device (that can take a second).
pub fn text() -> Option<String> {
    match DEVICE.try_lock() {
        Some(g) => g.as_ref().map(summary),
        None => Some(String::from("busy (mode set running)")),
    }
}

/// Registers of every active pipe, for checking a mode on the machine (`/proc/ultar/anzeige`
/// `intel-display-pipes=`): frame counter, TRANSCONF, pipe IIR (bit 31 = FIFO underrun since it was
/// last cleared; read and cleared here), PLANE_CTL, PLANE_SURFLIVE, PLANE_BUF_CFG, PLANE_WM0,
/// DP_TP_STATUS, CDCLK; on display 14 also the mode of every wired Type-C port (`tc=` port:
/// `legacy`, `dp-alt`, `tbt` or `none`, with `/tunnel` while its main link is routed to the
/// Thunderbolt controller). Does not wait for a running mode set.
pub fn pipes_text() -> Option<String> {
    use ultar_intel_display::phy::tbt;
    use ultar_intel_display::regs::{self, ddi, irq};
    use ultar_intel_display::{tc, Hw};
    let mut g = DEVICE.try_lock()?;
    let dev = g.as_mut()?;
    if sleep::resting() {
        return Some(String::from("at rest"));
    }
    let ver = dev.plat.display_ver;
    let mut out: alloc::vec::Vec<String> = alloc::vec::Vec::new();
    for p in 0..dev.plat.pipes {
        if !dev.pipes.get(p as usize).is_some_and(|r| r.active) {
            continue;
        }
        let m = &mut dev.mmio;
        let iir = m.read(irq::pipe_iir(p));
        m.write(irq::pipe_iir(p), iir & irq::PIPE_FIFO_UNDERRUN);
        out.push(format!(
            "pipe{p} frm={} conf={:#x} iir={:#x} plane={:#x} live={:#x} buf={:#x} wm0={:#x} tp={:#x}",
            m.read(regs::pipe(p, regs::FRMCOUNT)),
            m.read(regs::pipe(p, regs::TRANSCONF)),
            iir,
            m.read(regs::plane(p, 0, regs::PLANE_CTL)),
            m.read(regs::plane(p, 0, regs::PLANE_SURFLIVE)),
            m.read(regs::plane(p, 0, regs::PLANE_BUF_CFG)),
            m.read(regs::plane(p, 0, regs::PLANE_WM0)),
            m.read(ddi::dp_tp_status(p)),
        ));
    }
    let cd = ultar_intel_display::cdclk::read(&mut dev.mmio, ver).unwrap_or(0);
    out.push(format!("cdclk={cd}"));
    if dev.plat.is_xelpdp() {
        let wired = dev.tc_ports();
        let tc_text: alloc::vec::Vec<String> = wired
            .into_iter()
            .filter(|(p, _)| regs::port::is_tc(*p))
            .map(|(p, wiring)| {
                let mode = tc::live_mode(&mut dev.mmio, p, wiring).name();
                let lit = if tbt::selected(&mut dev.mmio, p) {
                    "/tunnel"
                } else {
                    ""
                };
                format!("{p}:{mode}{lit}")
            })
            .collect();
        if !tc_text.is_empty() {
            out.push(format!("tc={}", tc_text.join(",")));
        }
    }
    Some(out.join("; "))
}
