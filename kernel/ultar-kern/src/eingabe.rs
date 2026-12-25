//! Geräte für Oberflächenprogramme (wie Linux): Bildspeicher `/dev/fb0` (fbdev) und Eingaben
//! `/dev/input/event0` (Maus, absolute Achsen in Bildpunkten) und `/dev/input/event1` (Tastatur, Linux-Tastencodes).
//!
//! Damit läuft die Ultar-Oberfläche (ultar-shell, statisches Linux-Programm) unverändert auf dem Ultar-Kern.
//! Solange ein Programm den Bildspeicher offen hat, schreibt die Konsole nur seriell; solange eine Eingabe offen ist,
//! gehen Tasten roh an das Programm statt an die Konsole.

use alloc::collections::VecDeque;
use core::sync::atomic::{AtomicBool, AtomicI32, AtomicUsize, Ordering};
use spin::Mutex;

pub const MAUS: u8 = 0;
pub const TASTATUR: u8 = 1;

/// Zahl offener Eingabe-Deskriptoren (> 0: Tasten gehen roh an Programme)
static ROH: AtomicUsize = AtomicUsize::new(0);
/// Zahl offener Bildspeicher-Deskriptoren
static FB_OFFEN: AtomicUsize = AtomicUsize::new(0);
/// Leser-Nummer, Gerät, Ereignisse
type Leser = (u32, u8, VecDeque<[u8; 24]>);
/// Eine Warteschlange je lesendem Deskriptor wie bei Linux'
/// evdev: jeder Leser bekommt jedes Ereignis. Eine gemeinsame Schlange ließ einen zweiten Leser
/// (die Notausstieg-Überwachung von ultar-init als PID 1) dem Compositor die Tasten wegnehmen.
static QUEUES: Mutex<alloc::vec::Vec<Leser>> = Mutex::new(alloc::vec::Vec::new());
/// Nächste Leser-Nummer (0 = nur schreibend).
static NAECHSTER: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(1);
static E0: AtomicBool = AtomicBool::new(false);
static ERSTE_TASTE: AtomicBool = AtomicBool::new(false);
static ERSTE_GELESEN: AtomicBool = AtomicBool::new(false);
/// Events were queued since the last pass: `pumpen` moves `Key::INPUT_NODES` once for them
static NEU: AtomicBool = AtomicBool::new(false);
/// letzter gemeldeter Mauszustand
static MX: AtomicI32 = AtomicI32::new(-1);
static MY: AtomicI32 = AtomicI32::new(-1);
static MT: AtomicI32 = AtomicI32::new(0);
#[allow(dead_code)] // nothing uses it yet; kept, see docs/referenz/WARNUNGEN.md
static MRAD: AtomicI32 = AtomicI32::new(0);
static MEREIGNIS: AtomicUsize = AtomicUsize::new(usize::MAX);
/// Diagnose: Ereignisse, die keinen Platz in der Schlange eines Lesers fanden
static VERLOREN: AtomicUsize = AtomicUsize::new(0);
/// ein Kern meldet gerade die Maus (`pumpen`): Wechsel und letzter Stand in ihrer Reihenfolge
static MAUS_MELDEN: Mutex<()> = Mutex::new(());

/// Hat gerade ein Programm den Bildspeicher offen?
pub fn fb_offen() -> bool {
    FB_OFFEN.load(Ordering::Relaxed) > 0
}

pub fn roh() -> bool {
    ROH.load(Ordering::Relaxed) > 0
}

/// Besitz eines Eingabe-Deskriptors (beim Schließen wieder Konsole)
/// .1: liest (Tasten gehen roh an Programme); false = nur schreibend (Ereignisse einspeisen)
/// .2: Leser-Nummer (eigene Warteschlange; 0 = nur schreibend)
pub struct EingabeFd(pub u8, bool, pub u32);

impl EingabeFd {
    /// nur zum Einspeisen geöffnet (O_WRONLY): Konsole bleibt, wie sie ist
    pub fn schreibend(art: u8) -> EingabeFd {
        EingabeFd(art, false, 0)
    }
    pub fn neu(art: u8) -> EingabeFd {
        let leser = NAECHSTER.fetch_add(1, Ordering::Relaxed).max(1);
        if ROH.fetch_add(1, Ordering::SeqCst) == 0 {
            QUEUES.lock().iter_mut().for_each(|(_, _, q)| q.clear());
            crate::input::clear();
            crate::drivers::ps2maus::wechsel_verwerfen();
            MEREIGNIS.store(usize::MAX, Ordering::Relaxed);
        }
        if art >= crate::input::FIRST {
            // ohne Speicher keine Schlange: das Lesen meldet dann ENODEV (fail closed, kein Hänger)
            crate::input::attach(art, leser);
        } else {
            let mut q = QUEUES.lock();
            if crate::heap::kernel(|| crate::mem::try_reserve(&mut *q, 1)) {
                q.push((leser, art, VecDeque::new()));
            }
        }
        if art == MAUS {
            if let Some(fb) = crate::console::framebuffer() {
                crate::drivers::ps2maus::init(fb.width as usize, fb.height as usize);
            }
        }
        EingabeFd(art, true, leser)
    }
}

impl Drop for EingabeFd {
    fn drop(&mut self) {
        if self.1 {
            if self.0 >= crate::input::FIRST {
                crate::input::detach(self.0, self.2);
            } else {
                QUEUES.lock().retain(|(l, _, _)| *l != self.2);
            }
            ROH.fetch_sub(1, Ordering::SeqCst);
        }
    }
}

/// Besitz des Bildspeichers
/// .0: Besitzer (Konsole schreibt nur noch seriell); false = nur lesend (Bildschirmfoto)
/// A descriptor of `/dev/fb<idx>`: `.0` written by it (fb0: the console steps back), `.1` the screen.
pub struct FbFd(bool, pub u8);

impl FbFd {
    pub fn neu(idx: u8) -> Option<FbFd> {
        crate::grafik::fb(idx)?;
        if idx == 0 && FB_OFFEN.fetch_add(1, Ordering::SeqCst) == 0 {
            crate::console::grafik(true);
        }
        Some(FbFd(idx == 0, idx))
    }
    /// nur lesend (O_RDONLY): Bildschirm bleibt, wie er ist
    pub fn lesend(idx: u8) -> Option<FbFd> {
        crate::grafik::fb(idx)?;
        Some(FbFd(false, idx))
    }
}

impl Drop for FbFd {
    fn drop(&mut self) {
        if self.0 && FB_OFFEN.fetch_sub(1, Ordering::SeqCst) == 1 {
            crate::console::grafik(false);
        }
    }
}

fn ereignis(art: u8, typ: u16, code: u16, wert: i32) {
    let us = crate::arch::uptime_ms() * 1000;
    let mut e = [0u8; 24];
    e[0..8].copy_from_slice(&(us / 1_000_000).to_le_bytes());
    e[8..16].copy_from_slice(&(us % 1_000_000).to_le_bytes());
    e[16..18].copy_from_slice(&typ.to_le_bytes());
    e[18..20].copy_from_slice(&code.to_le_bytes());
    e[20..24].copy_from_slice(&wert.to_le_bytes());
    for (l, a, q) in QUEUES.lock().iter_mut() {
        if *a != art {
            continue;
        }
        if q.len() < 4096 && crate::heap::kernel(|| q.try_reserve(1)).is_ok() {
            q.push_back(e);
            NEU.store(true, Ordering::Relaxed);
        } else if let Some(n) = crate::drivers::ps2maus::selten(&VERLOREN) {
            // ohne SYN_DROPPED: der Leser erführe es nie (ein Klick wäre still weg)
            crate::kprintln!("[eingabe] Schlange von Leser {l} voll, Ereignis verworfen ({n}. Mal)");
        }
    }
}

fn taste(code: u16, gedrueckt: bool) {
    crate::ferntest::taste(code, gedrueckt);
    ereignis(TASTATUR, 1, code, gedrueckt as i32);
    ereignis(TASTATUR, 0, 0, 0);
}

/// Zeichen einer USB-Tastatur (US-Belegung) → Linux-Tastencode (+ Umschalt)
fn zeichen_code(c: char) -> Option<(u16, bool)> {
    const REIHEN: [(u16, &str, &str); 4] = [(2, "1234567890-=", "!@#$%^&*()_+"), (16, "qwertyuiop[]", "QWERTYUIOP{}"), (30, "asdfghjkl;'`", "ASDFGHJKL:\"~"), (44, "zxcvbnm,./", "ZXCVBNM<>?")];
    match c {
        '\n' | '\r' => return Some((28, false)),
        ' ' => return Some((57, false)),
        '\u{8}' | '\u{7f}' => return Some((14, false)),
        '\t' => return Some((15, false)),
        '\u{1b}' => return Some((1, false)),
        '\\' => return Some((43, false)),
        '|' => return Some((43, true)),
        crate::drivers::ps2kbd::HOCH => return Some((103, false)),
        crate::drivers::ps2kbd::RUNTER => return Some((108, false)),
        crate::drivers::ps2kbd::LINKS => return Some((105, false)),
        crate::drivers::ps2kbd::RECHTS => return Some((106, false)),
        _ => {}
    }
    for (start, lo, hi) in REIHEN {
        if let Some(i) = lo.chars().position(|x| x == c) {
            return Some((start + i as u16, false));
        }
        if let Some(i) = hi.chars().position(|x| x == c) {
            return Some((start + i as u16, true));
        }
    }
    None
}

/// Hardware abfragen und Ereignisse einreihen (aus read/poll der Eingabe-Deskriptoren)
pub fn pumpen() {
    if !roh() {
        return;
    }
    // USB-Tastaturen liefern Zeichen: als Drücken/Loslassen melden
    for _ in 0..16 {
        let Some(c) = crate::drivers::gen_xhci::poll_key() else { break };
        if let Some((code, shift)) = zeichen_code(c) {
            if shift {
                taste(42, true);
            }
            taste(code, true);
            taste(code, false);
            if shift {
                taste(42, false);
            }
        }
    }
    // i8042: Tastatur roh (Satz 1 = Linux-Tastencode), Bytes der Maus an den Maustreiber;
    // nur ein Leser zugleich (`ps2kbd::I8042`) – belegt: ein anderer Kern liest gerade
    let port = crate::drivers::ps2kbd::I8042.try_lock();
    for _ in 0..if port.is_some() { 64 } else { 0 } {
        let st = crate::drivers::ps2kbd::i8042_status();
        // 0xff: no i8042 there (modern machines such as server3) – an absent port reads all ones,
        // which looked like a mouse byte waiting: 64 bytes 0xff per poll went to the mouse driver as
        // packets with every button held, burying the real clicks
        if st == 0xff || st & 1 == 0 {
            break;
        }
        let b = crate::drivers::ps2kbd::i8042_data();
        if st & 0x20 != 0 {
            crate::drivers::ps2maus::byte(b);
            continue;
        }
        // one line for the record: the first key byte the programs get (tells a dead keyboard apart
        // from keys lost above the kernel)
        if !ERSTE_TASTE.swap(true, Ordering::Relaxed) {
            crate::kprintln!("[eingabe] i8042: erste Taste roh (Byte {b:#04x}, Status {st:#04x})");
        }
        if b == 0xe0 {
            E0.store(true, Ordering::Relaxed);
            continue;
        }
        let e0 = E0.swap(false, Ordering::Relaxed);
        let los = b & 0x80 != 0;
        let sc = (b & 0x7f) as u16;
        let code = if e0 {
            match sc {
                0x1c => 96,  // KP Enter
                0x1d => 97,  // Strg rechts
                0x38 => 100, // AltGr
                0x47 => 102, // Pos1
                0x48 => 103, // hoch
                0x49 => 104, // Bild hoch
                0x4b => 105, // links
                0x4d => 106, // rechts
                0x4f => 107, // Ende
                0x50 => 108, // runter
                0x51 => 109, // Bild runter
                0x52 => 110, // Einfg
                0x53 => 111, // Entf
                0x5b => 125, // Windows-Taste
                0x35 => 98,  // KP /
                _ => continue,
            }
        } else {
            sc
        };
        taste(code, !los);
    }
    drop(port);
    // Maus: erst jeder Tastenwechsel seit der letzten Abfrage (ein Klick, dessen Drücken und
    // Loslassen beide dazwischen kamen, bleibt ein Klick), dann der letzte Stand; ein Kern zugleich
    if let Some(_melden) = MAUS_MELDEN.try_lock() {
        crate::drivers::ps2maus::abfragen();
        let mut alt = ultar_zeiger::Stand {
            x: MX.load(Ordering::Relaxed),
            y: MY.load(Ordering::Relaxed),
            tasten: MT.load(Ordering::Relaxed) as u8,
        };
        let mut aus = |e: ultar_zeiger::Ereignis| match e {
            ultar_zeiger::Ereignis::Achse(achse, wert) => ereignis(MAUS, 3, achse, wert),
            ultar_zeiger::Ereignis::Taste(code, unten) => ereignis(MAUS, 1, code, unten as i32),
        };
        while let Some(stand) = crate::drivers::ps2maus::wechsel() {
            if ultar_zeiger::melden(&mut alt, stand, &mut aus) {
                ereignis(MAUS, 0, 0, 0);
            }
        }
        let (x, y, _, n) = crate::drivers::ps2maus::zustand();
        let rad = crate::drivers::ps2maus::rad();
        if n != MEREIGNIS.swap(n, Ordering::Relaxed) || rad != 0 {
            let t = crate::drivers::ps2maus::tasten();
            ultar_zeiger::melden(&mut alt, ultar_zeiger::Stand { x, y, tasten: t }, &mut aus);
            if rad != 0 {
                ereignis(MAUS, 2, 8, -rad); // REL_WHEEL: hoch = positiv
            }
            ereignis(MAUS, 0, 0, 0);
        }
        MX.store(alt.x, Ordering::Relaxed);
        MY.store(alt.y, Ordering::Relaxed);
        MT.store(i32::from(alt.tasten), Ordering::Relaxed);
    }
    // a reader waiting in poll/read on event0/event1 waits on this key (`waitkey`): without the
    // move it saw the event only at the recheck after a second, or when another reader pumped
    if NEU.swap(false, Ordering::Relaxed) {
        crate::waitkey::Key::INPUT_NODES.changed(crate::kernspeed::Src::Input);
    }
}

/// Ereignisse des Lesers `leser` lesen (24 Byte je Ereignis); None = nichts da
pub fn lesen(leser: u32, max: usize) -> Option<alloc::vec::Vec<u8>> {
    pumpen();
    let mut q = QUEUES.lock();
    let q = &mut q.iter_mut().find(|(l, _, _)| *l == leser)?.2;
    if q.is_empty() {
        return None;
    }
    let mut out = alloc::vec::Vec::new();
    while out.len() + 24 <= max {
        let Some(e) = q.pop_front() else { break };
        out.extend_from_slice(&e);
    }
    if !ERSTE_GELESEN.load(Ordering::Relaxed) && out.chunks_exact(24).any(|e| e[16] == 1 && e[17] == 0 && e[19] == 0) {
        ERSTE_GELESEN.store(true, Ordering::Relaxed);
        crate::kprintln!("[eingabe] erste Taste gelesen (Leser {leser})");
    }
    Some(out)
}

pub fn bereit(art: u8, leser: u32) -> bool {
    if art >= crate::input::FIRST {
        return crate::input::ready(art, leser);
    }
    pumpen();
    QUEUES.lock().iter().find(|(l, _, _)| *l == leser).is_some_and(|(_, _, q)| !q.is_empty())
}

/// ioctl auf einem Eingabe-Deskriptor; None = unbekannt
pub fn ioctl(art: u8, req: u64) -> Option<alloc::vec::Vec<u8>> {
    if art >= crate::input::FIRST {
        return crate::input::ioctl(art, req);
    }
    let fb = crate::console::framebuffer()?;
    // EVIOCGABS(ABS_X/ABS_Y): input_absinfo {value, min, max, fuzz, flat, resolution}
    if art == MAUS && (req == 0x8018_4540 || req == 0x8018_4541) {
        let max = if req & 1 == 0 { fb.width as i32 - 1 } else { fb.height as i32 - 1 };
        let v = if req & 1 == 0 { MX.load(Ordering::Relaxed).max(0) } else { MY.load(Ordering::Relaxed).max(0) };
        let mut b = alloc::vec![0u8; 24];
        for (i, x) in [v, 0, max, 0, 0, 0].iter().enumerate() {
            b[i * 4..i * 4 + 4].copy_from_slice(&x.to_le_bytes());
        }
        return Some(b);
    }
    // EVIOCGNAME(len)
    if req & 0xffff == 0x4506 && req >> 30 == 2 {
        let name: &[u8] = if art == MAUS { b"Ultar Maus\0" } else { b"Ultar Tastatur\0" };
        return Some(name.to_vec());
    }
    crate::input::ioctl(art, req)
}

/// Asks and sets the brightness of the monitor behind a frame buffer (`drivers/intel_display/helligkeit.rs`).
pub const FBIO_ULTAR_BRIGHTNESS: u64 = 0x5546_4201;
pub const FBIO_ULTAR_BRIGHTNESS_SET: u64 = 0x5546_4202;

/// ioctl auf dem Bildspeicher `idx` (FBIOGET/FBIOPUT_VSCREENINFO, FSCREENINFO, VBLANK); None = unbekannt
pub fn fb_ioctl(idx: u8, req: u64, arg: u64) -> Option<alloc::vec::Vec<u8>> {
    let fb = crate::grafik::fb(idx)?;
    match req {
        0x4600 => Some(crate::grafik::var_bytes(&fb, crate::grafik::rate(idx))),
        // FBIOPUT_VSCREENINFO: another mode (refused: the program keeps the one it has)
        0x4601 => crate::grafik::fb_put(idx, arg),
        0x4602 => {
            let mut f = alloc::vec![0u8; 80];
            f[..9].copy_from_slice(b"ultar-fb\0");
            f[16..24].copy_from_slice(&fb.base.to_le_bytes());
            f[24..28].copy_from_slice(&(fb.stride * fb.height * 4).to_le_bytes());
            f[32..36].copy_from_slice(&2u32.to_le_bytes()); // FB_VISUAL_TRUECOLOR
            f[48..52].copy_from_slice(&(fb.stride * 4).to_le_bytes());
            Some(f)
        }
        // FBIOGET_VBLANK: struct fb_vblank, with FB_VBLANK_HAVE_COUNT and the count of the simulated blanks
        0x8020_4612 => {
            let mut v = alloc::vec![0u8; 32];
            v[0..4].copy_from_slice(&0x10u32.to_le_bytes());
            v[4..8].copy_from_slice(&(crate::shm::vblank_count() as u32).to_le_bytes());
            Some(v)
        }
        0x4611 => crate::grafik::fb_blank(idx, arg),
        // Ultar: the monitor's brightness, two `u32` (now, most); set: the value itself. Without such a control: ENOTTY
        FBIO_ULTAR_BRIGHTNESS => crate::grafik::helligkeit(idx).map(|(now, most)| [u32::from(now), u32::from(most)].iter().flat_map(|w| w.to_le_bytes()).collect()),
        FBIO_ULTAR_BRIGHTNESS_SET => crate::grafik::helligkeit_setzen(idx, arg).then(alloc::vec::Vec::new),
        0x4606 => Some(alloc::vec::Vec::new()),
        _ => None,
    }
}

/// in den Bildspeicher schreiben (pwrite/write ab Versatz)
pub fn fb_schreiben(idx: u8, off: u64, daten: &[u8]) -> i64 {
    let Some(fb) = crate::grafik::fb(idx) else { return -5 };
    let groesse = (fb.stride as u64) * (fb.height as u64) * 4;
    if off >= groesse {
        return 0;
    }
    let n = (daten.len() as u64).min(groesse - off) as usize;
    // SAFETY: `fb` is a framebuffer the display layer mapped (identity, `grafik::fb`) of
    // `stride * height * 4` bytes; `off + n` stays inside (clamped above).
    unsafe { core::ptr::copy_nonoverlapping(daten.as_ptr(), (fb.base + off) as *mut u8, n) };
    crate::drivers::virtio_gpu::wrote(idx, off, n as u64, u64::from(fb.stride) * 4);
    n as i64
}

/// aus dem Bildspeicher lesen (pread ab Versatz) – Bildschirmfoto für den Entwickler-Zugang und den System-Assistenten.
/// `None`: kein Speicher für die Kopie (ein ganzes Bild sind bis zu 32 MiB).
pub fn fb_lesen(idx: u8, off: u64, n: usize) -> Option<alloc::vec::Vec<u8>> {
    let Some(fb) = crate::grafik::fb(idx) else { return Some(alloc::vec::Vec::new()) };
    let groesse = (fb.stride as u64) * (fb.height as u64) * 4;
    if off >= groesse {
        return Some(alloc::vec::Vec::new());
    }
    let n = (n as u64).min(groesse - off) as usize;
    let mut v = crate::mem::try_vec(n)?;
    // SAFETY: as in `fb_schreiben`: `off + n` lies inside the mapped framebuffer, `v` holds `n` bytes.
    unsafe { core::ptr::copy_nonoverlapping((fb.base + off) as *const u8, v.as_mut_ptr(), n) };
    Some(v)
}

/// Ereignisse einspeisen (write auf /dev/input/eventN wie unter Linux): Fernsteuerung über den Entwickler-Zugang.
/// Je 24 Byte ein `struct input_event`; die Zeit setzt der Kern.
pub fn einspeisen(art: u8, daten: &[u8]) -> usize {
    if art >= crate::input::FIRST {
        crate::input::inject(art, daten);
        return daten.len() / 24 * 24;
    }
    let mut n = 0;
    for e in daten.chunks_exact(24) {
        let typ = u16::from_le_bytes([e[16], e[17]]);
        let code = u16::from_le_bytes([e[18], e[19]]);
        let wert = i32::from_le_bytes([e[20], e[21], e[22], e[23]]);
        if art == MAUS && typ == 3 {
            if code == 0 { MX.store(wert, Ordering::Relaxed) } else if code == 1 { MY.store(wert, Ordering::Relaxed) }
        }
        ereignis(art, typ, code, wert);
        n += 24;
    }
    crate::waitkey::Key::INPUT_NODES.changed(crate::kernspeed::Src::InputInject);
    n
}
