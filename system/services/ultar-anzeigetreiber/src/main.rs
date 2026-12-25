//! `ultar-anzeigetreiber`: drives a virtio-gpu from user mode (SECURITY-AUDIT V-07, ADR
//! `docs/archiv/architecture/adr-treiber-benutzermodus.md`, `docs/archiv/integration/anzeige-treiber.md`). The
//! picture memory is the kernel's (the console, the start page and `/dev/fb0` draw into it, over the
//! display bridge `svcdev/pci/anzeige.rs`); this process shows the console's mode and sends what
//! changed to the host every 16 ms – or, for QEMU's standard VGA (`bochs.rs`), copies it into the
//! device's framebuffer. Without a display the kernel leaves to user mode
//! (`\ultar\treiberprozess` names none, or the kernel cannot isolate it) it ends with success.

mod bochs;
mod gpu;

use std::io;
use std::process::ExitCode;
use std::time::{Duration, Instant};
use ultar_anzeigetreiber as rules;
use ultar_hal_pci::{Device, DmaBuffer};

/// Time between two looks at the picture.
const PERIOD: Duration = Duration::from_millis(16);
/// Every this many looks: the device's events, and a report to the kernel.
const EVENT_EVERY: u32 = 16;
/// Wait between two tries to put the console on the device while a program uses the screen.
const RETRY: Duration = Duration::from_secs(1);
/// `EBUSY`: a program uses the screen.
const EBUSY: i32 = 16;

fn say(text: &str) {
    ultar_hal_pci::meldung!("anzeigetreiber: {text}");
}

fn fail(what: &str, e: io::Error) -> io::Error {
    io::Error::new(e.kind(), format!("{what}: {e}"))
}

/// What the loop needs of a display device.
pub trait Screen {
    /// For the log.
    fn name(&self) -> String;
    /// The mode the host or the monitor wishes.
    fn wish(&self) -> (u32, u32);
    fn edid(&self) -> &[u8];
    /// Largest picture the device can show (bytes).
    fn limit(&self) -> u64;
    /// Mode shown (0 × 0: none yet).
    fn mode(&self) -> (u32, u32);
    /// Shows `mode` from the picture memory.
    fn set_mode(&mut self, pic: &DmaBuffer<'_>, mode: (u32, u32)) -> io::Result<()>;
    /// Lines `y..y + rows` of the picture memory onto the screen.
    fn present(&mut self, pic: &DmaBuffer<'_>, y: u32, rows: u32) -> io::Result<()>;
    /// The display changed (another wish, another EDID): `true`.
    fn changed(&mut self) -> io::Result<bool>;
}

/// The picture as last sent: a hash per band, all to be sent after a mode change.
struct Sent {
    hashes: Vec<u64>,
    fresh: bool,
    frames: u32,
}

/// One look: the bands that changed since the last one go to the host.
fn refresh(g: &mut dyn Screen, pic: &DmaBuffer<'_>, sent: &mut Sent) -> io::Result<()> {
    let (width, height) = g.mode();
    if width == 0 {
        return Ok(());
    }
    let bands = height.div_ceil(rules::BAND_ROWS) as usize;
    sent.hashes.resize(bands, 0);
    let mut seen = vec![0u64; bands];
    let mut changed = vec![false; bands];
    for band in 0..bands {
        let (y, rows) = rules::lines(band, band, height);
        let offset = (y * width * 4) as usize;
        seen[band] = pic.hash(offset, (rows * width * 4) as usize).unwrap_or(0);
        changed[band] = sent.fresh || seen[band] != sent.hashes[band];
    }
    let runs = rules::runs(&changed);
    for &(first, last) in &runs {
        let (y, rows) = rules::lines(first, last, height);
        g.present(pic, y, rows)?;
        sent.hashes[first..=last].copy_from_slice(&seen[first..=last]);
    }
    if !runs.is_empty() {
        sent.fresh = false;
        sent.frames = sent.frames.wrapping_add(1);
    }
    Ok(())
}

/// Hands the modes to the kernel; waits while a program uses the screen.
fn announce(dev: &Device, g: &dyn Screen, bytes: u64) -> io::Result<()> {
    let modes = rules::modes(g.wish(), bytes);
    let mut said = false;
    loop {
        match dev.fb_modes(&modes, g.edid()) {
            Err(e) if e.raw_os_error() == Some(EBUSY) => {
                if !said {
                    say("ein programm benutzt den bildschirm - die konsole kommt danach");
                    said = true;
                }
                std::thread::sleep(RETRY);
            }
            other => return other.map_err(|e| fail("modi melden", e)),
        }
    }
}

fn drive(dev: &Device, g: &mut dyn Screen) -> io::Result<()> {
    let pages = rules::backing_pages(g.wish()).min(g.limit().div_ceil(4096) as usize);
    let pic = dev.fb_attach(pages).map_err(|e| fail("bildspeicher", e))?;
    let bytes = (pic.len() as u64).min(g.limit());
    say(&format!(
        "{} gebunden: wunsch {}x{}, bildspeicher {} MB, edid {} bytes",
        g.name(),
        g.wish().0,
        g.wish().1,
        pic.len() >> 20,
        g.edid().len()
    ));
    announce(dev, g, bytes)?;
    let mut sent = Sent {
        hashes: Vec::new(),
        fresh: true,
        frames: 0,
    };
    let (mut serial, mut looks) = (0u32, 0u32);
    loop {
        let start = Instant::now();
        if let Some((w, h, s)) = dev.fb_want()? {
            if s != serial {
                serial = s;
                g.set_mode(&pic, (w, h))
                    .map_err(|e| fail(&format!("modus {w}x{h}"), e))?;
                sent.fresh = true;
                say(&format!("zeigt {w}x{h}"));
                dev.fb_shown(g.mode(), sent.frames)?;
            }
        }
        refresh(g, &pic, &mut sent)?;
        looks = looks.wrapping_add(1);
        if looks % EVENT_EVERY == 0 {
            if g.changed()? {
                say(&format!(
                    "anzeige geaendert: der host wuenscht {}x{}",
                    g.wish().0,
                    g.wish().1
                ));
                dev.fb_modes(&rules::modes(g.wish(), bytes), g.edid())?;
            }
            dev.fb_shown(g.mode(), sent.frames)?;
        }
        // a slow look (emulation without KVM) must not eat the core: at most a quarter of its time
        let spent = start.elapsed();
        std::thread::sleep(PERIOD.max(spent * 3));
    }
}

/// Binds `at`; `None` where the kernel keeps the device.
fn bind(at: ultar_hal_pci::Address) -> io::Result<Option<Device>> {
    match Device::bind(at) {
        Ok(d) => Ok(Some(d)),
        Err(e) if matches!(e.raw_os_error(), Some(1 | 13)) => {
            say(&format!(
                "{:02x}:{:02x}.{}: der kern behaelt das geraet (\\ultar\\treiberprozess nennt es nicht oder es ist nicht abgeschottet) - nichts zu tun",
                at.bus, at.dev, at.func
            ));
            Ok(None)
        }
        Err(e) => Err(fail("binden", e)),
    }
}

fn run() -> io::Result<()> {
    let (v, d) = rules::VIRTIO_GPU;
    if let Some(at) = ultar_hal_pci::find(v, d) {
        let Some(dev) = bind(at)? else { return Ok(()) };
        let mut g = gpu::Gpu::start(&dev).map_err(|e| fail("start", e))?;
        return drive(&dev, &mut g);
    }
    let (v, d) = bochs::BOCHS;
    if let Some(at) = ultar_hal_pci::find(v, d) {
        let Some(dev) = bind(at)? else { return Ok(()) };
        let Some(mut b) = bochs::Bochs::open(&dev)? else {
            say("bochs-vga ohne registerfenster - nichts zu tun");
            return Ok(());
        };
        return drive(&dev, &mut b);
    }
    say("keine anzeige fuer den prozess (virtio-gpu, bochs-vga) - nichts zu tun");
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            say(&format!("FEHLER: {e}"));
            ExitCode::FAILURE
        }
    }
}
