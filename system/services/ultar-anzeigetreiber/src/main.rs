//! `ultar-anzeigetreiber`: drives a virtio-gpu from user mode (SECURITY-AUDIT V-07, ADR
//! `docs/architecture/adr-treiber-benutzermodus.md`, `docs/integration/anzeige-treiber.md`). The
//! picture memory is the kernel's (the console, the start page and `/dev/fb0` draw into it, over the
//! display bridge `svcdev/pci/anzeige.rs`); this process shows the console's mode and sends what
//! changed to the host every 16 ms. Without a virtio-gpu the kernel leaves to user mode
//! (`\ultar\treiberprozess` names none, or the kernel cannot isolate it) it ends with success.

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
    eprintln!("anzeigetreiber: {text}");
}

fn fail(what: &str, e: io::Error) -> io::Error {
    io::Error::new(e.kind(), format!("{what}: {e}"))
}

/// The picture as last sent: a hash per band, all to be sent after a mode change.
struct Sent {
    hashes: Vec<u64>,
    fresh: bool,
    frames: u32,
}

/// One look: the bands that changed since the last one go to the host.
fn refresh(g: &mut gpu::Gpu<'_>, pic: &DmaBuffer<'_>, sent: &mut Sent) -> io::Result<()> {
    if g.resource == 0 {
        return Ok(());
    }
    let (width, height) = g.mode;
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
        g.present(y, rows)?;
        sent.hashes[first..=last].copy_from_slice(&seen[first..=last]);
    }
    if !runs.is_empty() {
        sent.fresh = false;
        sent.frames = sent.frames.wrapping_add(1);
    }
    Ok(())
}

/// Hands the modes to the kernel; waits while a program uses the screen.
fn announce(dev: &Device, g: &gpu::Gpu<'_>, bytes: u64) -> io::Result<()> {
    let modes = rules::modes(g.preferred, bytes);
    let mut said = false;
    loop {
        match dev.fb_modes(&modes, &g.edid) {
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

fn drive(dev: &Device) -> io::Result<()> {
    let mut g = gpu::Gpu::start(dev).map_err(|e| fail("start", e))?;
    let pic = dev
        .fb_attach(rules::backing_pages(g.preferred))
        .map_err(|e| fail("bildspeicher", e))?;
    let bytes = pic.len() as u64;
    say(&format!(
        "virtio-gpu gebunden: scanout {} von {}, wunsch {}x{}, bildspeicher {} MB, edid {} bytes",
        g.scanout,
        g.scanouts,
        g.preferred.0,
        g.preferred.1,
        bytes >> 20,
        g.edid.len()
    ));
    announce(dev, &g, bytes)?;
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
                dev.fb_shown(g.mode, sent.frames)?;
            }
        }
        refresh(&mut g, &pic, &mut sent)?;
        looks = looks.wrapping_add(1);
        if looks % EVENT_EVERY == 0 {
            if g.display_event()? {
                say(&format!(
                    "anzeige geaendert: der host wuenscht {}x{}",
                    g.preferred.0, g.preferred.1
                ));
                dev.fb_modes(&rules::modes(g.preferred, bytes), &g.edid)?;
            }
            dev.fb_shown(g.mode, sent.frames)?;
        }
        // a slow look (emulation without KVM) must not eat the core: at most a quarter of its time
        let spent = start.elapsed();
        std::thread::sleep(PERIOD.max(spent * 3));
    }
}

fn run() -> io::Result<()> {
    let (v, d) = rules::VIRTIO_GPU;
    let Some(at) = ultar_hal_pci::find(v, d) else {
        say("keine virtio-gpu - nichts zu tun");
        return Ok(());
    };
    let dev = match Device::bind(at) {
        Ok(d) => d,
        Err(e) if matches!(e.raw_os_error(), Some(1 | 13)) => {
            say(&format!(
                "{:02x}:{:02x}.{}: der kern behaelt das geraet (\\ultar\\treiberprozess nennt es nicht oder es ist nicht abgeschottet) - nichts zu tun",
                at.bus, at.dev, at.func
            ));
            return Ok(());
        }
        Err(e) => return Err(fail("binden", e)),
    };
    drive(&dev)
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
