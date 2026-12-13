//! PS/2-Maus (i8042, Hilfsanschluss, Abfragebetrieb): VMs (VMware, QEMU) und viele Laptops (Touchpad im PS/2-Modus).
//! Die Tastaturabfrage (`ps2kbd::poll`) reicht Bytes des Hilfsanschlusses hierher weiter.

use super::ps2kbd::{i8042_data, i8042_status, i8042_write};
use core::sync::atomic::{AtomicBool, AtomicI32, AtomicU8, AtomicUsize, Ordering};

static AKTIV: AtomicBool = AtomicBool::new(false);
static X: AtomicI32 = AtomicI32::new(0);
static Y: AtomicI32 = AtomicI32::new(0);
static MAX_X: AtomicI32 = AtomicI32::new(1023);
static MAX_Y: AtomicI32 = AtomicI32::new(767);
static TASTEN: AtomicU8 = AtomicU8::new(0);
/// Mausrad (vmmouse), seit der letzten Abfrage
static RAD: AtomicI32 = AtomicI32::new(0);
/// Zähler für Ereignisse (Bewegung/Klick), damit die Oberfläche weiß, wann sie neu zeichnen muss
static EREIGNIS: AtomicUsize = AtomicUsize::new(0);

/// absolute Maus (vmmouse) aktiv: Zeiger folgt genau dem Mauszeiger des Gastgebers
static ABSOLUT: AtomicBool = AtomicBool::new(false);
/// ein Kern holt gerade vmmouse-Daten ab (`abfragen`): Status lesen und Daten holen gehören zusammen
static ABFRAGE: AtomicBool = AtomicBool::new(false);

/// Die Tastenwechsel seit der letzten Abfrage (`eingabe::pumpen`), in ihrer Reihenfolge: der
/// letzte Stand allein verlor einen Klick, dessen Drücken und Loslassen zwischen zwei Abfragen kamen
static WECHSEL: spin::Mutex<ultar_zeiger::Folge> = spin::Mutex::new(ultar_zeiger::Folge::new());

static mut PAKET: [u8; 3] = [0; 3];

/// Diagnose (ein Klick muss immer ankommen): wie oft ein Tastenwechsel nicht in die Folge kam
/// (sie war belegt), wie oft die vmmouse einen Fehler meldete und neu eingeschaltet wurde, wie
/// oft sie eine Abfrage abwies. Jeder Zähler meldet sich beim 1., 2., 4., 8. … Mal einmal.
static VERWORFEN: AtomicUsize = AtomicUsize::new(0);
static NEU_AN: AtomicUsize = AtomicUsize::new(0);
static ABGEWIESEN: AtomicUsize = AtomicUsize::new(0);

/// Zählt `zaehler` hoch; `Some(n)` beim 1., 2., 4., 8. … Mal (dann eine Zeile, nie ein Schwall).
pub(crate) fn selten(zaehler: &AtomicUsize) -> Option<usize> {
    let n = zaehler.fetch_add(1, Ordering::Relaxed) + 1;
    n.is_power_of_two().then_some(n)
}

const VMW_MAGIC: u32 = 0x564D_5868;
const VMW_PORT: u16 = 0x5658;

/// VMware-Hintertür: (eax, ebx, ecx, edx)
fn hintertuer(cmd: u32, arg: u32) -> (u32, u32, u32, u32) {
    let (a, b, c, d): (u32, u64, u32, u32);
    // SAFETY: the VMware/QEMU backdoor port: `in` with the magic number returns its answer in the four
    // registers named; rbx is saved through `t` (LLVM reserves it), rsi/rdi are declared clobbered. On
    // a machine without the backdoor the `in` returns junk and nothing else happens.
    unsafe {
        core::arch::asm!(
            "xchg {t}, rbx",
            "in eax, dx",
            "xchg {t}, rbx",
            t = inout(reg) arg as u64 => b,
            inout("eax") VMW_MAGIC => a,
            inout("ecx") cmd => c,
            inout("edx") VMW_PORT as u32 => d,
            // die Hintertür (QEMU vmport, VMware) schreibt auch ESI/EDI zurück
            out("rsi") _,
            out("rdi") _,
            options(nostack),
        );
    }
    (a, b as u32, c, d)
}

fn ist_vmware() -> bool {
    // nur auf x86-Gästen mit Hypervisor-Bit sinnvoll – sonst löst `in` auf echter Hardware nichts Schlimmes aus,
    // liefert aber keine Kennung
    let hv = core::arch::x86_64::__cpuid(1).ecx & (1 << 31) != 0;
    hv && hintertuer(10, !VMW_MAGIC).1 == VMW_MAGIC
}

fn vmmouse_an() -> bool {
    if !ist_vmware() {
        return false;
    }
    // READ_ID hängt die Kennung HINTEN an die Warteschlange (QEMU hw/i386/vmmouse.c leert sie
    // bei einem Fehler nicht): erst leeren, sonst ist das gelesene Wort ein altes Paket, die
    // Kennung stimmt nicht und die absolute Maus bliebe aus
    let alt = leeren();
    if alt > 0 {
        crate::kprintln!("[maus] vmmouse: {alt} alte Woerter vor dem Einschalten verworfen");
    }
    hintertuer(41, 0x4541_4552); // READ_ID (schaltet ein)
    let st = hintertuer(40, 0).0;
    if st == 0xffff_0000 || st & 0xffff == 0 {
        return false;
    }
    let id = hintertuer(39, 1).0;
    if id != 0x3442_554a {
        return false;
    }
    hintertuer(41, 0x5342_4152); // REQUEST_ABSOLUTE
    true
}

/// Leert die Warteschlange der vmmouse (höchstens 1024 Wörter); die Zahl der verworfenen Wörter.
fn leeren() -> u32 {
    let mut weg = 0;
    for _ in 0..256 {
        let n = hintertuer(40, 0).0 & 0xffff;
        if n == 0 {
            break;
        }
        let k = n.min(4);
        hintertuer(39, k);
        weg += k;
    }
    weg
}

/// Ob die Antwort auf DATA (Befehl 39) ein Paket ist: die Kennzeichen eines Pakets sind 16 Bit breit. Hat
/// das Gerät die Abfrage abgewiesen (QEMU: „driver requested too much data“, es setzt sich dann zurück),
/// stehen die Register so da, wie sie hineingingen – EAX ist die Kennung 0x564D5868, deren Bits 0x20/0x08
/// als linke/mittlere Taste gelesen würden (bei x = 4, y = 39: ein Klick in der Ecke links oben).
fn ist_paket(fl: u32) -> bool {
    fl & 0xffff_0000 == 0
}

/// absolute Mausdaten abholen (vmmouse); ruft die Oberfläche regelmäßig auf – von jedem Kern aus
/// (`eingabe::pumpen`): nur einer zugleich, sonst lesen zwei Kerne dieselben vier Wörter der Warteschlange
/// und der zweite holt mehr ab, als da ist.
pub fn abfragen() {
    if !ABSOLUT.load(Ordering::Relaxed) {
        return;
    }
    if ABFRAGE
        .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
        .is_err()
    {
        return; // ein anderer Kern holt gerade ab
    }
    abholen();
    ABFRAGE.store(false, Ordering::Release);
}

/// Die vmmouse meldete einen Fehler (QEMU: nach einer abgewiesenen Abfrage; bis dahin gingen
/// Klicks an die PS/2-Maus, die im absoluten Betrieb nicht zählt): neu einschalten.
fn neu_einschalten(st: u32) {
    let an = vmmouse_an();
    ABSOLUT.store(an, Ordering::Relaxed);
    if let Some(n) = selten(&NEU_AN) {
        crate::kprintln!(
            "[maus] vmmouse meldete Fehler (Status {st:#x}), neu eingeschaltet: {an} ({n}. Mal)"
        );
    }
}

fn abholen() {
    loop {
        let st = hintertuer(40, 0).0;
        // ganze Pakete erst abholen, auch bei Fehlerstatus: darin kann ein Klick stehen
        if st & 0xffff < 4 {
            if st & 0xffff_0000 == 0xffff_0000 {
                neu_einschalten(st);
            }
            return;
        }
        let (fl, x, y, z) = hintertuer(39, 4);
        if !ist_paket(fl) {
            if let Some(n) = selten(&ABGEWIESEN) {
                crate::kprintln!("[maus] vmmouse wies eine Abfrage ab (Status {st:#x}, {n}. Mal)");
            }
            return; // abgewiesen: der nächste Status meldet den Fehler, das Gerät wird neu eingeschaltet
        }
        RAD.fetch_add(z as i8 as i32, Ordering::Relaxed);
        let mx = MAX_X.load(Ordering::Relaxed) + 1;
        let my = MAX_Y.load(Ordering::Relaxed) + 1;
        X.store(
            ((x as i64 & 0xffff) * mx as i64 / 0x10000) as i32,
            Ordering::Relaxed,
        );
        Y.store(
            ((y as i64 & 0xffff) * my as i64 / 0x10000) as i32,
            Ordering::Relaxed,
        );
        let mut t = 0u8;
        if fl & 0x20 != 0 {
            t |= 1;
        }
        if fl & 0x10 != 0 {
            t |= 2;
        }
        if fl & 0x08 != 0 {
            t |= 4;
        }
        TASTEN.store(t, Ordering::Relaxed);
        merken(t);
        EREIGNIS.fetch_add(1, Ordering::Relaxed);
    }
}

/// Nimmt den Stand eines Pakets in die Folge der Tastenwechsel auf. Nie wartend: auch der
/// Zeitgeber eines Kerns pumpt (`proc` → `socket::poll`), mitten in einer Abfrage dieses Kerns;
/// ist die Folge gerade belegt, bleibt dieser Wechsel nur im letzten Stand (wie bisher jeder).
fn merken(tasten: u8) {
    let stand = ultar_zeiger::Stand {
        x: X.load(Ordering::Relaxed),
        y: Y.load(Ordering::Relaxed),
        tasten,
    };
    if let Some(mut folge) = WECHSEL.try_lock() {
        folge.paket(stand);
    } else if let Some(n) = selten(&VERWORFEN) {
        crate::kprintln!(
            "[maus] Tastenwechsel nicht gemerkt (Folge belegt, Tasten {tasten:#x}, {n}. Mal)"
        );
    }
}

/// Der älteste Tastenwechsel, den noch niemand gemeldet hat (nie wartend, siehe `merken`).
pub fn wechsel() -> Option<ultar_zeiger::Stand> {
    WECHSEL.try_lock()?.naechster()
}

/// Verwirft die wartenden Tastenwechsel (ein Programm übernimmt die Eingabe).
pub fn wechsel_verwerfen() {
    WECHSEL.lock().leeren();
}

#[allow(dead_code)] // nothing uses it yet; kept, see docs/OFFEN-WARNUNGEN.md
pub fn absolut() -> bool {
    ABSOLUT.load(Ordering::Relaxed)
}
static mut POS: usize = 0;

fn warte_schreiben() -> bool {
    for _ in 0..200_000 {
        if i8042_status() & 2 == 0 {
            return true;
        }
        core::hint::spin_loop();
    }
    false
}

fn warte_lesen() -> Option<u8> {
    for _ in 0..400_000 {
        if i8042_status() & 1 != 0 {
            return Some(i8042_data());
        }
        core::hint::spin_loop();
    }
    None
}

fn befehl(cmd: u8) -> bool {
    warte_schreiben();
    i8042_write(0x64, 0xd4);
    warte_schreiben();
    i8042_write(0x60, cmd);
    warte_lesen() == Some(0xfa)
}

/// Maus einschalten (einmalig); Bildschirmgröße für die Begrenzung des Zeigers
pub fn init(breite: usize, hoehe: usize) -> bool {
    MAX_X.store(breite as i32 - 1, Ordering::Relaxed);
    MAX_Y.store(hoehe as i32 - 1, Ordering::Relaxed);
    if AKTIV.load(Ordering::Relaxed) {
        return true;
    }
    X.store(breite as i32 / 2, Ordering::Relaxed);
    Y.store(hoehe as i32 / 2, Ordering::Relaxed);
    // the whole exchange with the controller without a poller in between (see `ps2kbd::I8042`)
    let _port = crate::drivers::ps2kbd::I8042.lock();
    if AKTIV.load(Ordering::Relaxed) {
        return true; // another core set it up while this one waited
    }
    // kein Tastaturcontroller (Port liest 0xFF, z. B. Beelink GTi15 ohne i8042): Maus nur über USB
    if i8042_status() == 0xff {
        return false;
    }
    // liegengebliebene Bytes verwerfen (begrenzt, falls der Controller hängt)
    for _ in 0..64 {
        if i8042_status() & 1 == 0 {
            break;
        }
        i8042_data();
    }
    warte_schreiben();
    i8042_write(0x64, 0xa8); // Hilfsanschluss an
    warte_schreiben();
    i8042_write(0x64, 0x20); // Steuerbyte lesen
    let Some(mut c) = warte_lesen() else {
        return false;
    };
    let gelesen = c;
    c &= !0x20; // Maus-Takt nicht sperren
    c &= !0x02; // kein IRQ12 (Abfragebetrieb)
    c &= !0x10; // Tastatur-Takt nie sperren (die Tastatur bleibt an, was auch immer gelesen wurde)
    warte_schreiben();
    i8042_write(0x64, 0x60);
    warte_schreiben();
    i8042_write(0x60, c);
    crate::kprintln!("[maus] i8042-Steuerbyte {gelesen:#04x} -> {c:#04x}");
    // Standardwerte, 200 Meldungen/s, 8 Zählschritte/mm, Daten senden
    let ok =
        befehl(0xf6) && befehl(0xf3) && befehl(200) && befehl(0xe8) && befehl(3) && befehl(0xf4);
    let abs = vmmouse_an();
    ABSOLUT.store(abs, Ordering::Relaxed);
    if abs {
        crate::kprintln!("[maus] absolute Maus (VMware-Schnittstelle) aktiv");
    }
    // SAFETY: `POS` is only touched with `ps2kbd::I8042` held (`_port` above; `byte`'s callers poll
    // under it), so no other core reads or writes it now.
    unsafe {
        POS = 0;
    }
    AKTIV.store(ok, Ordering::Relaxed);
    if ok {
        crate::kprintln!("[maus] PS/2-Maus bereit");
    }
    ok
}

/// Ein Byte vom Hilfsanschluss (aus der Tastaturabfrage)
/// Callers hold `ps2kbd::I8042` (the keyboard poll and `eingabe::pumpen` read the byte under it).
pub fn byte(b: u8) {
    if !AKTIV.load(Ordering::Relaxed) {
        return;
    }
    // SAFETY: `PAKET` and `POS` are touched only here and in `init`, all with `ps2kbd::I8042` held,
    // so these are the only references; `*pos < 3` before each store into the 3-byte packet.
    unsafe {
        let p = &mut *core::ptr::addr_of_mut!(PAKET);
        let pos = &mut *core::ptr::addr_of_mut!(POS);
        if *pos == 0 && b & 0x08 == 0 {
            return; // nicht synchron: erstes Byte hat immer Bit 3
        }
        p[*pos] = b;
        *pos += 1;
        if *pos < 3 {
            return;
        }
        *pos = 0;
        let f = p[0];
        if f & 0xc0 != 0 {
            return; // Überlauf
        }
        if ABSOLUT.load(Ordering::Relaxed) {
            return; // Position kommt aus der vmmouse-Schnittstelle
        }
        // Beschleunigung: langsame Bewegungen fein, schnelle weit
        let beschl = |d: i32| {
            if d.abs() > 12 {
                d * 3
            } else if d.abs() > 4 {
                d * 2
            } else {
                d
            }
        };
        let dx = beschl(p[1] as i32 - (((f as i32) << 4) & 0x100));
        let dy = beschl(p[2] as i32 - (((f as i32) << 3) & 0x100));
        let x = (X.load(Ordering::Relaxed) + dx).clamp(0, MAX_X.load(Ordering::Relaxed));
        let y = (Y.load(Ordering::Relaxed) - dy).clamp(0, MAX_Y.load(Ordering::Relaxed));
        X.store(x, Ordering::Relaxed);
        Y.store(y, Ordering::Relaxed);
        TASTEN.store(f & 7, Ordering::Relaxed);
        merken(f & 7);
        EREIGNIS.fetch_add(1, Ordering::Relaxed);
    }
}

/// (x, y, linke Taste gedrückt, Ereigniszähler)
pub fn zustand() -> (i32, i32, bool, usize) {
    (
        X.load(Ordering::Relaxed),
        Y.load(Ordering::Relaxed),
        TASTEN.load(Ordering::Relaxed) & 1 != 0,
        EREIGNIS.load(Ordering::Relaxed),
    )
}

/// Mausrad-Schritte seit dem letzten Aufruf (positiv = nach unten)
pub fn rad() -> i32 {
    RAD.swap(0, Ordering::Relaxed)
}

/// gedrückte Tasten (Bit 0 links, 1 rechts, 2 Mitte)
pub fn tasten() -> u8 {
    TASTEN.load(Ordering::Relaxed)
}
