//! Neustart und Ausschalten. Zuerst ACPI (FADT + \_S5 der DSDT, Reset-Register), dann PCI-Reset (0xCF9) und
//! Tastaturcontroller, die Laufzeitdienste der Firmware (ResetSystem) nur als Rückfall.
//!
//! Alles läuft auf der Seitentabelle des Kerns: im Adressraum eines Prozesses ersetzt das Benutzerfenster
//! [4 MiB, 256 MiB) die 1:1-Abbildung – dort liegende Firmware-Laufzeitdienste (VMware: 0xe08_xxxx) oder
//! ACPI-Tabellen wären sonst Benutzerseiten (Absturz „ungültiger Befehl“ in ResetSystem).
//! Eine Ausnahme während des Firmware-Aufrufs endet nicht im Fehlerbild, sondern in [`firmware_fehler`].

use crate::arch::{inb, outb, outl};
use core::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};

static RSDP: AtomicU64 = AtomicU64::new(0);
/// Datei `ultar-kern/aus-firmware` auf der Startpartition: Firmware zuerst (Diagnose, Rechner ohne ACPI-S5)
static FIRMWARE_ZUERST: AtomicBool = AtomicBool::new(false);
/// 0 = kein Firmware-Aufruf, 1 = Ausschalten, 2 = Neustart läuft gerade in der Firmware
static IN_FIRMWARE: AtomicU8 = AtomicU8::new(0);

pub fn init(rsdp: u64) {
    RSDP.store(rsdp, Ordering::Relaxed);
}

/// nach dem Einhängen der Startpartition
pub fn optionen() {
    if crate::fs::fat_has("ultar-kern/aus-firmware") {
        FIRMWARE_ZUERST.store(true, Ordering::Relaxed);
    }
}

/// 16-bit port write.
///
/// # Safety
/// `port` is an ACPI PM register named by the FADT or a known power-off port of an emulator, and
/// the machine is on its way down (`vorbereiten` ran).
// SAFETY: (contract) see `# Safety`; `out` touches no memory.
unsafe fn outw(port: u16, v: u16) {
    core::arch::asm!("out dx, ax", in("dx") port, in("ax") v, options(nomem, nostack, preserves_flags));
}
/// 16-bit port read.
///
/// # Safety
/// As for [`outw`].
// SAFETY: (contract) see `# Safety`; `in` touches no memory.
unsafe fn inw(port: u16) -> u16 {
    let v: u16;
    core::arch::asm!("in ax, dx", in("dx") port, out("ax") v, options(nomem, nostack, preserves_flags));
    v
}

/// Reads of ACPI table memory (FADT, DSDT).
///
/// # Safety
/// `a` lies in (or a few bytes behind) a table `acpi::find_table` found, i.e. in firmware memory
/// the kernel's identity map covers; the kernel's page table is loaded (`vorbereiten`), so no
/// user window hides it.
// SAFETY: (contract) see `# Safety`.
unsafe fn r8(a: u64) -> u8 {
    core::ptr::read_volatile(a as *const u8)
}
/// # Safety
/// As for [`r8`].
// SAFETY: (contract) see `# Safety` of `r8`; read unaligned (ACPI packs its fields).
unsafe fn r32(a: u64) -> u32 {
    core::ptr::read_unaligned(a as *const u32)
}
/// # Safety
/// As for [`r8`].
// SAFETY: (contract) see `# Safety` of `r8`; read unaligned (ACPI packs its fields).
unsafe fn r64(a: u64) -> u64 {
    core::ptr::read_unaligned(a as *const u64)
}

/// Unterbrechungen aus, Seitentabelle des Kerns (volle 1:1-Abbildung) laden
///
/// # Safety
/// Only on the way to restart or power-off: afterwards interrupts stay off and nothing returns to
/// a program.
// SAFETY: (contract) see `# Safety`; the kernel table maps everything the kernel uses (`arch::kernel_cr3`).
unsafe fn vorbereiten() {
    core::arch::asm!("cli");
    // the data key does not survive the power-off or restart in memory
    crate::crypt::wipe_keys();
    // the hardware watchdog must not restart the machine on its way down (or into another system)
    crate::wachhund::stop();
    let k = crate::paging::kernel_pml4();
    if k != 0 {
        core::arch::asm!("mov cr3, {}", in(reg) k);
    }
    // the SSDs learn that their power goes (as on any orderly power-off or restart)
    crate::drivers::nvme::herunterfahren();
}

fn warte(ms: u64) {
    crate::arch::sleep_us(ms * 1000);
}

/// FADT mit Länge
///
/// # Safety
/// After `vorbereiten` (kernel page table); `RSDP` is 0 or the firmware's RSDP (`init`).
// SAFETY: (contract) see `# Safety` and `acpi::find_table`.
unsafe fn fadt() -> Option<(u64, u32)> {
    let f = crate::acpi::find_table(RSDP.load(Ordering::Relaxed), b"FACP")?;
    Some((f, r32(f + 4)))
}

/// Adresse aus einer Generic Address Structure (Port-Raum) oder der alten 32-Bit-Angabe
///
/// # Safety
/// `f`/`len` from [`fadt`]; `alt + 4` and `gas + 12` lie inside the FADT's fixed part.
// SAFETY: (contract) see `# Safety`; the GAS is read only when `len` covers it.
unsafe fn port(f: u64, len: u32, alt: u64, gas: u64) -> u16 {
    let a = r32(f + alt) as u16;
    if a != 0 {
        return a;
    }
    if len as u64 >= gas + 12 && r8(f + gas) == 1 {
        return r64(f + gas + 4) as u16;
    }
    0
}

/// Ausnahme während ResetSystem: kein Fehlerbild, sondern eine klare Meldung (bzw. Neustart erzwingen)
pub fn firmware_fehler() -> bool {
    match IN_FIRMWARE.swap(0, Ordering::Relaxed) {
        0 => false,
        // SAFETY: a fault inside the firmware's ResetSystem during a restart: the machine is to restart
        // anyway, and nothing runs on after the triple fault.
        2 => unsafe { dreifachfehler() },
        _ => {
            crate::kprintln!("\n{}", crate::sprache::t("aus_von_hand"));
            crate::arch::halt_forever()
        }
    }
}

/// UEFI ResetSystem (0 = kalt neu starten, 2 = aus), korrekt aufgerufen: Kern-Seitentabelle, Unterbrechungen aus
///
/// # Safety
/// After `vorbereiten`, as `efi::reset` asks (kernel page table, interrupts off).
// SAFETY: (contract) see `# Safety`; a null runtime table is refused.
unsafe fn firmware(kind: u32) {
    let rt = crate::efi::runtime();
    if rt.is_null() {
        return;
    }
    IN_FIRMWARE.store(if kind == 2 { 1 } else { 2 }, Ordering::Relaxed);
    crate::efi::reset(rt, kind);
    // die Firmware kehrte zurück (nicht unterstützt): weiter mit dem nächsten Weg
    IN_FIRMWARE.store(0, Ordering::Relaxed);
}

/// Restarts the processor through a triple fault (empty IDT, then `int3`).
///
/// # Safety
/// Only as the last way to restart: everything not written to disk is lost.
// SAFETY: (contract) see `# Safety`; `idt` lives on the stack across `lidt`/`int3`.
unsafe fn dreifachfehler() -> ! {
    let idt: [u64; 2] = [0, 0];
    core::arch::asm!("lidt [{}]", "int3", in(reg) idt.as_ptr(), options(nostack));
    crate::arch::halt_forever()
}

/// Reset-Register der FADT (ACPI 2+, Flags-Bit 10 RESET_REG_SUP)
///
/// # Safety
/// After `vorbereiten`: the reset register restarts the machine (memory, port or PCI config space,
/// as the FADT names it).
// SAFETY: (contract) see `# Safety`; the FADT is read only up to its `len`.
unsafe fn acpi_reset() {
    let Some((f, len)) = fadt() else { return };
    let flags = if len >= 116 { r32(f + 112) } else { 0 };
    if len < 129 || flags & (1 << 10) == 0 {
        return;
    }
    let space = r8(f + 116);
    let addr = r64(f + 120);
    let val = r8(f + 128);
    match space {
        1 => outb(addr as u16, val),
        0 if addr != 0 => core::ptr::write_volatile(addr as *mut u8, val),
        2 => {
            // PCI-Konfigurationsraum, Bus 0: Gerät (Bits 32–47), Funktion (16–31), Versatz (0–15)
            let dev = (addr >> 32) & 0x1f;
            let func = (addr >> 16) & 7;
            let off = addr & 0xff;
            outl(
                0xcf8,
                0x8000_0000 | (dev << 11) as u32 | (func << 8) as u32 | (off & 0xfc) as u32,
            );
            outb(0xcfc + (off & 3) as u16, val);
        }
        _ => return,
    }
    warte(200);
}

/// Restart into the same boot entry again (developer: a new kernel just written into the running
/// slot, without the firmware's first entry in between): BootNext = BootCurrent, then cold restart.
pub fn neustart_ultar() -> ! {
    // SAFETY: as for `neustart_kalt`; the runtime calls run with the kernel's page table, interrupts off.
    unsafe {
        vorbereiten();
        let rt = crate::efi::runtime();
        let mut cur = [0u8; 2];
        if crate::efi::get_variable(rt, "BootCurrent", &crate::efi::GLOBAL, &mut cur) == Some(2) {
            crate::efi::set_variable(rt, "BootNext", &crate::efi::GLOBAL, &cur);
        }
    }
    neustart_kalt()
}

/// Cold restart for the remote test: the firmware's cold reset first, then the full reset of the
/// chipset (0xCF9 = 0x0E, power cycle), then the usual ways. After a warm restart a firmware may not
/// find a disk the kernel had in use (server3 started Ultar again instead of its first entry).
pub fn neustart_kalt() -> ! {
    // SAFETY: the machine is restarted: kernel page table and interrupts off (vorbereiten), then the
    // firmware's reset and the chipset's reset port – nothing runs on after this.
    unsafe {
        vorbereiten();
        firmware(0);
        outb(0xcf9, 0x02);
        warte(5);
        outb(0xcf9, 0x0e);
        warte(200);
    }
    neustart()
}

// SAFETY: (contract) ports 0x70/0x71 are the CMOS clock of a PC; called with interrupts off.
unsafe fn cmos_r(i: u8) -> u8 {
    outb(0x70, i);
    inb(0x71)
}
// SAFETY: (contract) as `cmos_r`; only the alarm and status registers are written.
unsafe fn cmos_w(i: u8, v: u8) {
    outb(0x70, i);
    outb(0x71, v);
}

/// End of the remote test: power off (ACPI S5) with the clock's alarm `secs` ahead, so the machine
/// starts again from power-off and the firmware finds every disk fresh (after a warm or cold restart
/// server3's firmware missed the Ubuntu disk once Ultar had used it). When S5 does not take, the cold
/// restart follows.
pub fn aus_mit_wecker(secs: u32) -> ! {
    // SAFETY: the machine is switched off: kernel page table and interrupts off (vorbereiten), the
    // clock's alarm registers and the ACPI PM1 registers of the FADT – nothing runs on after S5.
    unsafe {
        vorbereiten();
        wecker(secs);
        acpi_aus();
    }
    neustart_kalt()
}

/// CMOS clock alarm `secs` from now (hour, minute, second; day and month alarm when the FADT has
/// them) and RTC_EN in PM1_EN, the wake event from soft-off.
// SAFETY: (contract) on the way to power-off, interrupts off: CMOS alarm registers and the PM1 event
// block named by the FADT.
unsafe fn wecker(secs: u32) {
    let Some((f, len)) = fadt() else { return };
    for _ in 0..100_000 {
        if cmos_r(0x0a) & 0x80 == 0 {
            break;
        }
    }
    let b = cmos_r(0x0b);
    let bin = b & 4 != 0;
    let h24 = b & 2 != 0;
    let dec = |v: u8| if bin { v } else { (v & 0xf) + (v >> 4) * 10 };
    let enc = |v: u8| if bin { v } else { ((v / 10) << 4) | (v % 10) };
    let sek = dec(cmos_r(0x00)) as u32;
    let min = dec(cmos_r(0x02)) as u32;
    let roh = cmos_r(0x04);
    let mut std = dec(roh & 0x7f) as u32;
    if !h24 {
        std = std % 12 + if roh & 0x80 != 0 { 12 } else { 0 };
    }
    let tag = dec(cmos_r(0x07));
    let monat = dec(cmos_r(0x08));
    let t = std * 3600 + min * 60 + sek + secs;
    let morgen = t >= 86_400;
    let t = t % 86_400;
    let (ah, am, asek) = ((t / 3600) as u8, ((t / 60) % 60) as u8, (t % 60) as u8);
    let ah_reg = if h24 {
        enc(ah)
    } else {
        enc(if ah % 12 == 0 { 12 } else { ah % 12 }) | if ah >= 12 { 0x80 } else { 0 }
    };
    cmos_w(0x01, enc(asek));
    cmos_w(0x03, enc(am));
    cmos_w(0x05, ah_reg);
    let tag_idx = if len > 106 { r8(f + 106) } else { 0 };
    let monat_idx = if len > 107 { r8(f + 107) } else { 0 };
    // near the end of a month the next day is not known here: the day alarm stays as it is
    if tag_idx != 0 && (!morgen || tag < 28) {
        cmos_w(tag_idx, enc(if morgen { tag + 1 } else { tag }));
    }
    if monat_idx != 0 {
        cmos_w(monat_idx, enc(monat));
    }
    cmos_w(0x0b, cmos_r(0x0b) | 0x20); // AIE
    let _ = cmos_r(0x0c); // pending flags off
    let evt_a = port(f, len, 56, 148);
    let evt_len = r8(f + 88) as u16;
    if evt_a != 0 && evt_len >= 4 {
        outw(evt_a, (1 << 10) | (1 << 15)); // RTC_STS, WAK_STS
        let en = evt_a + evt_len / 2;
        outw(en, inw(en) | (1 << 10)); // RTC_EN
    }
}

/// Neustart: ACPI-Reset-Register, PCI-Reset (0xCF9), Tastaturcontroller, Firmware, zuletzt Dreifachfehler
pub fn neustart() -> ! {
    // SAFETY: the machine is restarted: `vorbereiten` first (kernel page table, interrupts off), then
    // the reset registers and ports one after the other – nothing runs on after the last one.
    unsafe {
        vorbereiten();
        if FIRMWARE_ZUERST.load(Ordering::Relaxed) {
            firmware(0);
        }
        acpi_reset();
        outb(0xcf9, 0x02);
        warte(5);
        outb(0xcf9, 0x06);
        warte(200);
        for _ in 0..100_000 {
            if inb(0x64) & 2 == 0 {
                break;
            }
        }
        outb(0x64, 0xfe);
        warte(200);
        firmware(0);
        dreifachfehler()
    }
}

/// Ganzzahl eines AML-Paketelements; `None` bei unbekannter Kodierung
///
/// # Safety
/// `*q` points into the DSDT (from [`s5_typ`]); at most 5 bytes are read from there.
// SAFETY: (contract) see `# Safety` and [`r8`].
unsafe fn aml_zahl(q: &mut u64) -> Option<u16> {
    let b = r8(*q);
    let (v, n) = match b {
        0x00 => (0, 1),                                            // ZeroOp
        0x01 => (1, 1),                                            // OneOp
        0xff => (0xff, 1),                                         // OnesOp
        0x0a => (r8(*q + 1) as u16, 2),                            // BytePrefix
        0x0b => (r8(*q + 1) as u16 | (r8(*q + 2) as u16) << 8, 3), // WordPrefix
        0x0c => (r32(*q + 1) as u16, 5),                           // DWordPrefix
        _ => return None,
    };
    *q += n;
    Some(v)
}

/// SLP_TYPa/b für S5 aus der DSDT (`Name (_S5, Package () {a, b, …})`)
///
/// # Safety
/// `dsdt` is the DSDT address the FADT names, after `vorbereiten`.
// SAFETY: (contract) see `# Safety`; the scan stays below the header's length (at most 64 MiB).
unsafe fn s5_typ(dsdt: u64) -> Option<(u16, u16)> {
    let len = r32(dsdt + 4) as u64;
    if &[r8(dsdt), r8(dsdt + 1), r8(dsdt + 2), r8(dsdt + 3)] != b"DSDT"
        || !(36..(64 << 20)).contains(&len)
    {
        return None;
    }
    let ende = dsdt + len;
    let mut p = dsdt + 36;
    while p + 12 < ende {
        // NameOp (0x08), optional „\“, dann _S5_ und PackageOp (0x12)
        let name_davor = r8(p - 1) == 0x08 || (r8(p - 1) == b'\\' && r8(p - 2) == 0x08);
        if name_davor
            && r8(p) == b'_'
            && r8(p + 1) == b'S'
            && r8(p + 2) == b'5'
            && r8(p + 3) == b'_'
            && r8(p + 4) == 0x12
        {
            let mut q = p + 5;
            q += 1 + (r8(q) >> 6) as u64; // PkgLength
            let anzahl = r8(q);
            q += 1;
            if anzahl >= 1 {
                let a = aml_zahl(&mut q)?;
                let b = if anzahl >= 2 {
                    aml_zahl(&mut q).unwrap_or(0)
                } else {
                    0
                };
                return Some((a & 7, b & 7));
            }
        }
        p += 1;
    }
    None
}

/// ACPI S5 (Soft-Off); kehrt zurück, wenn die Maschine danach noch läuft
///
/// # Safety
/// After `vorbereiten`: the PM1 control or sleep control register the FADT names switches off.
// SAFETY: (contract) see `# Safety`; the FADT is read only up to its `len`.
unsafe fn acpi_aus() {
    let Some((f, len)) = fadt() else { return };
    let dsdt = if len >= 148 && r64(f + 140) != 0 {
        r64(f + 140)
    } else {
        r32(f + 40) as u64
    };
    let (a, b) = if dsdt != 0 {
        s5_typ(dsdt).unwrap_or((0, 0))
    } else {
        (0, 0)
    };
    let flags = if len >= 116 { r32(f + 112) } else { 0 };
    // hardware-reduziert (Flags-Bit 20): Sleep Control Register (Versatz 244)
    if flags & (1 << 20) != 0 && len >= 256 {
        let sc = r64(f + 248);
        let v = ((a as u8 & 7) << 2) | (1 << 5);
        match r8(f + 244) {
            1 => outb(sc as u16, v),
            0 if sc != 0 => core::ptr::write_volatile(sc as *mut u8, v),
            _ => {}
        }
        warte(500);
        return;
    }
    let pm1a = port(f, len, 64, 172);
    let pm1b = port(f, len, 68, 184);
    if pm1a == 0 {
        return;
    }
    // ACPI-Modus einschalten, falls die Firmware ihn nicht schon gesetzt hat (SCI_EN)
    let smi = r32(f + 48) as u16;
    let enable = r8(f + 52);
    if inw(pm1a) & 1 == 0 && smi != 0 && enable != 0 {
        outb(smi, enable);
        for _ in 0..300 {
            if inw(pm1a) & 1 != 0 {
                break;
            }
            warte(10);
        }
    }
    // Wake-Status löschen (PM1-Statusregister, Bit 15)
    let evt_a = port(f, len, 56, 148);
    if evt_a != 0 {
        outw(evt_a, 1 << 15);
    }
    let setzen = |p: u16, typ: u16| {
        let v = (inw(p) & !(0x3c00)) | (typ << 10);
        outw(p, v);
        outw(p, v | (1 << 13));
    };
    if pm1b != 0 {
        setzen(pm1b, b);
    }
    setzen(pm1a, a);
    warte(1000);
}

/// Ausschalten: ACPI S5, QEMU-/Bochs-/VirtualBox-Anschlüsse, Firmware; sonst Meldung und anhalten
pub fn aus() -> ! {
    // SAFETY: the machine is switched off: `vorbereiten` first, then S5 and the emulators' power-off
    // ports (0x604 QEMU, 0xB004 Bochs, 0x4004 VirtualBox); halted if all of them fail.
    unsafe {
        vorbereiten();
        if FIRMWARE_ZUERST.load(Ordering::Relaxed) {
            firmware(2);
        }
        acpi_aus();
        outw(0x604, 0x2000);
        outw(0xb004, 0x2000);
        outw(0x4004, 0x3400);
        warte(200);
        firmware(2);
    }
    crate::kprintln!("\n{}", crate::sprache::t("aus_von_hand"));
    crate::arch::halt_forever()
}
