//! USB4/Thunderbolt host interfaces (NHI) driven by a process instead of by the kernel (ADR
//! `adr-treiber-benutzermodus`, SECURITY-AUDIT V-07): the kernel driver `usb4`'s connection manager
//! (`ultar-usb4`, the same code) over the device handle `/dev/ultar/pci`. BAR 0 mapped, the two
//! rings of hop 0 in DMA buffers of the host interface's own IOMMU domain, the integrated ones'
//! firmware powered up through the one configuration register the kernel allows. It sets up USB3
//! and DisplayPort tunnels, never PCIe tunnels (those stay with the kernel driver), and polls for
//! hot plug every 20 ms. Without a host interface it can take it ends with success.

use std::io;
use std::time::{Duration, Instant};
use ultar_hal_pci::{Address, Device, DmaBuffer, Registers};
use ultar_usb4::chan::{Chan, Clock};
use ultar_usb4::cm::Cm;
use ultar_usb4::ident;
use ultar_usb4::nhi::{self, Dma, Link, Regs};
use ultar_usb4treiber::{force_value, integrated, new_lines, policy, ready, takes};
use ultar_usb4treiber::{BAR_MIN, FW_STEPS, POLL_MS, RING_SIZE};

fn say(s: &str) {
    println!("usb4treiber: {s}");
}

/// BAR 0 of the host interface; an access the window refuses reads all ones (as a missing device).
struct Mmio(Registers);

impl Regs for Mmio {
    fn read32(&mut self, off: u32) -> u32 {
        self.0.read32(off as usize).unwrap_or(u32::MAX)
    }
    fn write32(&mut self, off: u32, v: u32) {
        let _ = self.0.write32(off as usize, v);
    }
}

/// One ring's DMA buffer (in the host interface's own IOMMU domain).
struct Pages<'a>(DmaBuffer<'a>);

impl Dma for Pages<'_> {
    fn phys(&self) -> u64 {
        self.0.device_address(0)
    }
    fn size(&self) -> usize {
        self.0.len()
    }
    fn read(&mut self, off: usize, out: &mut [u8]) {
        let n = out.len().min(self.0.len().saturating_sub(off));
        self.0.read_bytes(off, &mut out[..n]);
    }
    fn write(&mut self, off: usize, data: &[u8]) {
        let n = data.len().min(self.0.len().saturating_sub(off));
        self.0.write_bytes(off, &data[..n]);
    }
}

/// The process's time for the control channel.
struct Time(Instant);

impl Clock for Time {
    fn now_us(&mut self) -> u64 {
        self.0.elapsed().as_micros() as u64
    }
    fn delay_us(&mut self, us: u32) {
        std::thread::sleep(Duration::from_micros(us as u64));
    }
}

type Channel<'a> = Chan<Link<Mmio, Pages<'a>>, Time>;

/// A running domain: its channel, its connection manager, the log lines already shown.
struct Run<'a> {
    at: Address,
    chan: Channel<'a>,
    cm: Cm,
    shown: usize,
}

impl Run<'_> {
    fn show(&mut self) {
        for l in new_lines(&self.cm.log, self.shown) {
            say(&format!("{}: {l}", name(self.at)));
        }
        self.shown = self.cm.log.len();
    }
}

fn name(at: Address) -> String {
    format!("{:02x}:{:02x}.{}", at.bus, at.dev, at.func)
}

/// Integrated host interfaces: power on until the firmware reports ready (at most 350 ms).
fn firmware_ready(dev: &Device) -> io::Result<()> {
    let fw = || dev.config_read(ident::FW_READY_REG, 4).map(ready);
    if fw()? {
        return Ok(());
    }
    let cur = dev.config_read(ident::FORCE_POWER_REG, 4)?;
    dev.config_write32(ident::FORCE_POWER_REG, force_value(cur))?;
    for _ in 0..FW_STEPS {
        std::thread::sleep(Duration::from_millis(10));
        if fw()? {
            return Ok(());
        }
    }
    Err(io::Error::other("firmware nicht bereit nach force power"))
}

/// Sets up the host interface `dev` and starts its connection manager.
fn start(dev: &Device, at: Address) -> io::Result<Run<'_>> {
    let info = dev.info()?;
    let bar = info.bars[0];
    if bar.io || !bar.mappable || bar.size < BAR_MIN {
        return Err(io::Error::other("BAR0 (256 KiB) fehlt"));
    }
    // memory decoding and bus mastering (the only command bits a process may set)
    dev.set_command(0b110)?;
    if integrated(info.vendor, info.device) {
        firmware_ready(dev)?;
    }
    let mut mmio = Mmio(dev.map_bar(0, 0, bar.size as usize)?);
    let rings = nhi::ring_count(mmio.read32(nhi::CAPS));
    let pages = nhi::ring_bytes(RING_SIZE).div_ceil(4096);
    let (tx, rx) = (Pages(dev.dma(pages)?), Pages(dev.dma(pages)?));
    let mut link =
        Link::new(mmio, RING_SIZE, tx, rx).map_err(|e| io::Error::other(format!("{e}")))?;
    link.start();
    let mut chan = Chan::new(link, Time(Instant::now()));
    let mut cm = Cm::new(policy());
    if let Err(e) = cm.start(&mut chan) {
        chan.t.stop();
        return Err(io::Error::other(format!(
            "host router: {e} (broken {})",
            chan.broken
        )));
    }
    say(&format!(
        "{} {:04x}:{:04x} gebunden, {rings} ringe, tunnel usb3 und dp",
        name(at),
        info.vendor,
        info.device
    ));
    let mut run = Run {
        at,
        chan,
        cm,
        shown: 0,
    };
    run.show();
    Ok(run)
}

/// Binds every USB4 host interface no other process holds and the kernel leaves to user mode.
fn bind_all() -> io::Result<Vec<(Device, Address)>> {
    let found = ultar_hal_pci::find_class(ident::CLASS_USB4_NHI);
    let (mut out, mut kept) = (Vec::new(), 0);
    for at in &found {
        match Device::bind(*at) {
            Ok(d) => out.push((d, *at)),
            // EPERM: the kernel keeps it (no switch, or it cannot isolate it); EBUSY: another process
            Err(e) if e.raw_os_error() == Some(1) => kept += 1,
            Err(e) if e.raw_os_error() == Some(16) => {}
            Err(e) => return Err(e),
        }
    }
    if out.is_empty() {
        say(&format!(
            "kein freier host-anschluss ({} gefunden, {kept} behaelt der kern) - nichts zu tun",
            found.len()
        ));
    }
    Ok(out)
}

fn run() -> io::Result<()> {
    let devs = bind_all()?;
    let mut runs = Vec::new();
    for (dev, at) in &devs {
        let info = dev.info()?;
        let class = u32::from_be_bytes([0, info.class[0], info.class[1], info.class[2]]);
        if !takes(info.vendor, info.device, class) {
            continue;
        }
        match start(dev, *at) {
            Ok(r) => runs.push(r),
            Err(e) => say(&format!("{}: {e}", name(*at))),
        }
    }
    if runs.is_empty() {
        return if devs.is_empty() {
            Ok(())
        } else {
            Err(io::Error::other("kein host-anschluss laeuft"))
        };
    }
    loop {
        for r in runs.iter_mut() {
            r.cm.poll(&mut r.chan);
            r.show();
        }
        std::thread::sleep(Duration::from_millis(POLL_MS));
    }
}

fn main() {
    if let Err(e) = run() {
        say(&format!("fehler: {e}"));
        std::process::exit(1);
    }
}
