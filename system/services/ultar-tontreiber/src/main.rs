//! `ultar-tontreiber`: drives an HDA sound controller from user mode, or an AC'97 one where there
//! is no HDA controller to drive (see the crate's documentation). Without a controller the kernel
//! leaves to user mode (`\ultar\treiberprozess` names none, or the kernel cannot isolate it) it ends
//! with success: there is nothing to drive.

mod ac97;
mod codec;
mod hda;

use std::io;
use std::process::ExitCode;
use std::time::Instant;
use ultar_hal_pci::{Device, Held, MAX_SOUND_IO, SND_PENDING};
use ultar_tontreiber::Progress;

/// PCI class of an HDA controller: multimedia, audio device (interface 0).
const HDA: u32 = 0x04_0300;
/// PCI class of an AC'97 controller: multimedia, audio (interface 0).
const AC97: u32 = 0x04_0100;
/// How often a controller without a usable interrupt is looked at.
const LOOK: std::time::Duration = std::time::Duration::from_millis(5);

/// What the loop needs of a sound controller.
pub trait Card {
    /// The controller still answers.
    fn alive(&self) -> bool;
    /// Takes the cause of an interrupt from the controller.
    fn acknowledge(&self);
    /// Starts the output, or stops it.
    fn play(&mut self, on: bool);
    /// Starts the input, or stops it; nothing happens on a card that has no way in.
    fn record(&mut self, on: bool);
    /// Output: clears what was played; how much may be queued now.
    fn out_room(&mut self) -> usize;
    /// Output: queues whole frames (at most [`Card::out_room`]).
    fn out_write(&mut self, data: &[u8]);
    /// Input: reads what was recorded into `out`; the bytes read.
    fn in_read(&mut self, out: &mut [u8]) -> usize;
    /// Output: bytes the card passed since the start, as of the last [`Card::out_room`].
    fn played(&self) -> u64;
    /// Where output and input are ([`ultar_tontreiber::place`]), as of the last looks.
    fn place(&self) -> [u64; 4];
}

impl Card for hda::Controller<'_> {
    fn alive(&self) -> bool {
        hda::Controller::alive(self)
    }
    fn acknowledge(&self) {
        hda::Controller::acknowledge(self)
    }
    fn play(&mut self, on: bool) {
        hda::Controller::play(self, on)
    }
    fn record(&mut self, on: bool) {
        hda::Controller::record(self, on)
    }
    fn out_room(&mut self) -> usize {
        hda::Controller::out_room(self)
    }
    fn out_write(&mut self, data: &[u8]) {
        hda::Controller::out_write(self, data)
    }
    fn in_read(&mut self, out: &mut [u8]) -> usize {
        hda::Controller::in_read(self, out)
    }
    fn played(&self) -> u64 {
        self.out.pos.hw
    }
    fn place(&self) -> [u64; 4] {
        let inn = self.inn.as_ref().map(|s| s.pos).unwrap_or_default();
        ultar_tontreiber::place(self.out.pos, inn)
    }
}

fn say(text: &str) {
    ultar_hal_pci::meldung!("tontreiber: {text}");
}

fn fail(what: &str, e: io::Error) -> io::Error {
    io::Error::new(e.kind(), format!("{what}: {e}"))
}

/// The first controller no other driver process holds and the kernel does not keep: HDA first,
/// then AC'97 (`true`).
fn bind() -> io::Result<Option<(Device, ultar_hal_pci::Address, bool)>> {
    let hda = ultar_hal_pci::find_class(HDA);
    let found: Vec<_> = hda
        .iter()
        .map(|a| (*a, false))
        .chain(
            ultar_hal_pci::find_class(AC97)
                .into_iter()
                .map(|a| (a, true)),
        )
        .collect();
    let mut kept = 0;
    for (at, ac97) in &found {
        match Device::bind(*at) {
            Ok(d) => return Ok(Some((d, *at, *ac97))),
            // EPERM/EACCES: the kernel keeps it or it is outside the window; EBUSY: another holder
            Err(e) if matches!(e.raw_os_error(), Some(1 | 13)) => kept += 1,
            Err(e) if e.raw_os_error() == Some(16) => {}
            Err(e) => return Err(fail("binden", e)),
        }
    }
    say(&format!(
        "kein freier ton-controller ({} gefunden, {kept} behaelt der kern) - nichts zu tun",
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
fn pump(dev: &Device, c: &mut dyn Card, buf: &mut [u8], moved: &mut Moved) -> io::Result<()> {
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
    // a look at the output right before: the kernel counts on from now
    c.out_room();
    dev.snd_position(c.place())
}

/// The directions that run, and whether the card moves while one does.
struct Running {
    held: Held,
    progress: Progress,
}

impl Running {
    /// Runs what programs hold (`held`) and nothing else. An error: the card stands still.
    fn follow(&mut self, c: &mut dyn Card, held: Held, moved: &mut Moved) -> io::Result<()> {
        let was = self.held;
        if was.any() {
            // (also when the program let go: a card that never moved wakes nobody before that)
            c.out_room();
            let at = if was.plays { c.played() } else { c.place()[2] };
            if !self.progress.look(at, Instant::now()) {
                return Err(hda::untrusted("der strom der karte steht still"));
            }
        }
        if held.plays != was.plays {
            c.play(held.plays);
            moved.starts += u64::from(held.plays);
        }
        if held.records != was.records {
            c.record(held.records);
        }
        if held != was {
            (self.held, self.progress) = (held, Progress::started(Instant::now()));
        }
        Ok(())
    }
}

/// Waits for interrupts and the kernel's nudges until the device or the handle fails (`look`: the
/// controller has no usable interrupt, it is looked at every [`LOOK`]).
fn serve(
    dev: &Device,
    c: &mut dyn Card,
    (input, look): (bool, bool),
    moved: &mut Moved,
) -> io::Result<()> {
    let mut buf = vec![0u8; MAX_SOUND_IO.min(ultar_tontreiber::AHEAD as usize)];
    let mut running = Running {
        held: Held::default(),
        progress: Progress::started(Instant::now()),
    };
    // a program may already hold the node (this process was restarted)
    let mut mask = SND_PENDING;
    loop {
        if !c.alive() {
            return Err(hda::untrusted("controller steht oder ist weg"));
        }
        if mask & 1 != 0 {
            c.acknowledge();
        }
        let mut held = dev.snd_held()?;
        held.records &= input;
        running.follow(c, held, moved)?;
        if held.any() {
            pump(dev, c, &mut buf, moved)?;
        }
        if look {
            std::thread::sleep(LOOK);
            mask = 1;
            continue;
        }
        mask = dev.wait().map_err(|e| fail("warten", e))?;
    }
}

/// The AC'97 controller: its line interrupt where the kernel can watch it.
fn run_ac97(dev: &Device, at: ultar_hal_pci::Address) -> io::Result<()> {
    let mut c = ac97::Ac97::open(dev).map_err(|e| fail("ac97", e))?;
    let look = dev.interrupt_line().is_err();
    dev.snd_attach(true).map_err(|e| fail("tonbruecke", e))?;
    say(&format!(
        "{:02x}:{:02x}.{} ac97 gebunden: codec {:08x}, 48 khz in beide richtungen, {}",
        at.bus,
        at.dev,
        at.func,
        c.codec,
        if look {
            "ohne unterbrechung (schaut alle 5 ms)"
        } else {
            "leitungsunterbrechung"
        }
    ));
    let mut moved = Moved::default();
    let r = serve(dev, &mut c, (true, look), &mut moved);
    say(&format!(
        "ende nach {} gespielten und {} aufgenommenen bytes, {} starts",
        moved.played, moved.recorded, moved.starts
    ));
    c.play(false);
    c.record(false);
    r
}

fn run() -> io::Result<()> {
    let Some((dev, at, ac97)) = bind()? else {
        return Ok(());
    };
    if ac97 {
        return run_ac97(&dev, at);
    }
    let mut c = hda::Controller::open(&dev).map_err(|e| fail("hda", e))?;
    let ways = c.ways().map_err(|e| fail("codec", e))?;
    let input = ways.adc.is_some();
    // one MSI for every stream; the handle has no line interrupts
    dev.interrupt_msi().map_err(|e| fail("unterbrechung", e))?;
    c.interrupts_on();
    dev.snd_attach(input).map_err(|e| fail("tonbruecke", e))?;
    if let Err(e) = dev.snd_name_n(0, &ways.about) {
        say(&format!("karte ohne namen: {e}"));
    }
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
    let r = serve(&dev, &mut c, (input, false), &mut moved);
    say(&format!(
        "ende nach {} gespielten und {} aufgenommenen bytes, {} starts",
        moved.played, moved.recorded, moved.starts
    ));
    c.play(false);
    c.record(false);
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
