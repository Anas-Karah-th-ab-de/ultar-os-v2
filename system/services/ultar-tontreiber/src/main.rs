//! `ultar-tontreiber`: drives an HDA sound controller from user mode (see the crate's
//! documentation). Without a controller the kernel leaves to user mode (`\ultar\treiberprozess`
//! names none, or the kernel cannot isolate it) it ends with success: there is nothing to drive.

mod codec;
mod hda;

use std::io;
use std::process::ExitCode;
use ultar_hal_pci::{Device, MAX_SOUND_IO, SND_PENDING};

/// PCI class of an HDA controller: multimedia, audio device (interface 0).
const HDA: u32 = 0x04_0300;

fn say(text: &str) {
    eprintln!("tontreiber: {text}");
}

fn fail(what: &str, e: io::Error) -> io::Error {
    io::Error::new(e.kind(), format!("{what}: {e}"))
}

/// The first controller no other driver process holds and the kernel does not keep.
fn bind() -> io::Result<Option<(Device, ultar_hal_pci::Address)>> {
    let found = ultar_hal_pci::find_class(HDA);
    let mut kept = 0;
    for at in &found {
        match Device::bind(*at) {
            Ok(d) => return Ok(Some((d, *at))),
            // EPERM/EACCES: the kernel keeps it or it is outside the window; EBUSY: another holder
            Err(e) if matches!(e.raw_os_error(), Some(1 | 13)) => kept += 1,
            Err(e) if e.raw_os_error() == Some(16) => {}
            Err(e) => return Err(fail("binden", e)),
        }
    }
    say(&format!(
        "kein freier hda-controller ({} gefunden, {kept} behaelt der kern) - nichts zu tun",
        found.len()
    ));
    Ok(None)
}

/// Counters for the last line.
#[derive(Default)]
struct Moved {
    played: u64,
    recorded: u64,
    starts: u64,
}

/// Moves sound between the kernel's queues and the card's rings while a program holds them.
fn pump(
    dev: &Device,
    c: &mut hda::Controller,
    buf: &mut [u8],
    moved: &mut Moved,
) -> io::Result<()> {
    loop {
        let room = c.out_room().min(buf.len());
        if room < 4 {
            break;
        }
        let Some(n) = dev.snd_fetch(&mut buf[..room])? else {
            break;
        };
        c.out_write(&buf[..n]);
        moved.played += n as u64;
    }
    loop {
        let n = c.in_read(buf);
        if n == 0 {
            break;
        }
        dev.snd_deliver(&buf[..n])?;
        moved.recorded += n as u64;
    }
    Ok(())
}

/// Waits for interrupts and the kernel's nudges until the device or the handle fails.
fn serve(dev: &Device, c: &mut hda::Controller, input: bool, moved: &mut Moved) -> io::Result<()> {
    let mut buf = vec![0u8; MAX_SOUND_IO.min(ultar_tontreiber::AHEAD as usize)];
    let mut running = false;
    // a program may already hold the node (this process was restarted)
    let mut mask = SND_PENDING;
    loop {
        if !c.alive() {
            return Err(hda::untrusted("controller steht oder ist weg"));
        }
        if mask & 1 != 0 {
            c.acknowledge();
        }
        let open = dev.snd_open()?;
        if open && !running {
            c.start(input);
            moved.starts += 1;
        } else if !open && running {
            c.stop();
        }
        running = open;
        if running {
            pump(dev, c, &mut buf, moved)?;
        }
        mask = dev.wait().map_err(|e| fail("warten", e))?;
    }
}

fn run() -> io::Result<()> {
    let Some((dev, at)) = bind()? else {
        return Ok(());
    };
    let mut c = hda::Controller::open(&dev).map_err(|e| fail("hda", e))?;
    let ways = c.ways().map_err(|e| fail("codec", e))?;
    let input = ways.adc.is_some();
    // one MSI for every stream; the handle has no line interrupts
    dev.interrupt_msi().map_err(|e| fail("unterbrechung", e))?;
    c.interrupts_on();
    dev.snd_attach(input).map_err(|e| fail("tonbruecke", e))?;
    say(&format!(
        "{:02x}:{:02x}.{} hda gebunden: codec {} {:04x}:{:04x}, ausgang pin {} <- dac {}, eingang {}, stroeme {}/{}",
        at.bus,
        at.dev,
        at.func,
        c.codec,
        ways.id >> 16,
        ways.id & 0xffff,
        ways.pin,
        ways.dac,
        match (ways.way_in, ways.adc) {
            (Some(p), Some(a)) => format!("pin {p} -> adc {a}"),
            _ => "keiner".into(),
        },
        c.streams.0,
        c.streams.1
    ));
    let mut moved = Moved::default();
    let r = serve(&dev, &mut c, input, &mut moved);
    say(&format!(
        "ende nach {} gespielten und {} aufgenommenen bytes, {} starts",
        moved.played, moved.recorded, moved.starts
    ));
    c.stop();
    r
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
