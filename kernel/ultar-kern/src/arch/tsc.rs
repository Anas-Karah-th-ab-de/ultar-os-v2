//! The kernel's clock: the TSC, its rate (CPUID, hypervisor or a measurement at PIT channel 2) and the time
//! since start derived from it (`uptime_ns`, `CLOCK_MONOTONIC`).

use super::{inb, outb, pause};
use core::sync::atomic::{AtomicU64, Ordering};

static TSC_KHZ: AtomicU64 = AtomicU64::new(0);
static TSC_START: AtomicU64 = AtomicU64::new(0);

#[inline]
pub fn rdtsc() -> u64 {
    // SAFETY: `rdtsc` only reads the time stamp counter (CR4.TSD is never set by this kernel).
    unsafe { core::arch::x86_64::_rdtsc() }
}

/// TSC-Takt in kHz, wie ihn der Prozessor selbst nennt (CPUID 0x15 TSC/Quarz-Verhältnis, sonst 0x16 Grundtakt).
/// Moderne Intel-Rechner (z. B. Core Ultra / Arrow Lake) schalten den alten PIT oft ab – dann wäre die PIT-Eichung falsch.
fn tsc_khz_cpuid() -> u64 {
    use core::arch::x86_64::__cpuid;
    let max = __cpuid(0).eax;
    if max < 0x15 {
        return 0;
    }
    let r = __cpuid(0x15);
    if r.eax == 0 || r.ebx == 0 {
        return 0;
    }
    let quarz = r.ecx as u64;
    if quarz == 0 && max >= 0x16 {
        // Quarz unbekannt: aus dem Grundtakt zurückrechnen
        let basis_mhz = __cpuid(0x16).eax as u64 & 0xffff;
        if basis_mhz != 0 {
            return basis_mhz * 1000;
        }
    }
    quarz * r.ebx as u64 / r.eax as u64 / 1000
}

/// TSC-Takt in kHz laut Hypervisor (CPUID 0x4000_0010 der Signaturen KVM und VMware); 0: keiner oder keine Angabe.
fn tsc_khz_hypervisor() -> u64 {
    use core::arch::x86_64::__cpuid;
    if __cpuid(1).ecx & (1 << 31) == 0 {
        return 0;
    }
    let r = __cpuid(0x4000_0000);
    let mut sig = [0u8; 12];
    sig[..4].copy_from_slice(&r.ebx.to_le_bytes());
    sig[4..8].copy_from_slice(&r.ecx.to_le_bytes());
    sig[8..].copy_from_slice(&r.edx.to_le_bytes());
    if (&sig != b"KVMKVMKVM\0\0\0" && &sig != b"VMwareVMware") || r.eax < 0x4000_0010 {
        return 0;
    }
    __cpuid(0x4000_0010).eax as u64
}

/// TSC eichen: zuerst laut Prozessor (CPUID 0x15/0x16), dann laut Hypervisor (CPUID 0x4000_0010), sonst an
/// PIT-Kanal 2 (Messung mit Fehlerschranke, `calibrate_tsc_pit`), zuletzt Grundtakt
///
/// # Safety
/// As for `calibrate_tsc_pit`.
// SAFETY: (contract) see `# Safety`.
pub unsafe fn calibrate_tsc() {
    for (khz, quelle) in [(tsc_khz_cpuid(), 1), (tsc_khz_hypervisor(), 3)] {
        if (100_000..20_000_000).contains(&khz) {
            TSC_KHZ.store(khz, Ordering::Relaxed);
            TSC_START.store(rdtsc(), Ordering::Relaxed);
            TSC_QUELLE.store(quelle, Ordering::Relaxed);
            return;
        }
    }
    calibrate_tsc_pit();
}

/// 0 = PIT, 1 = CPUID, 2 = Grundtakt (PIT lief nicht), 3 = Hypervisor (CPUID 0x4000_0010)
pub static TSC_QUELLE: AtomicU64 = AtomicU64::new(0);
/// PIT-Eichung: Fehlerschranke der genommenen Messung in Millionstel und Zahl der Messungen (`tsc_bericht`)
static TSC_PIT_PPM: AtomicU64 = AtomicU64::new(0);
static TSC_PIT_MESSUNGEN: AtomicU64 = AtomicU64::new(0);

/// Wie der TSC-Takt geeicht wurde, für das Startprotokoll: Quelle, bei der PIT-Eichung mit Fehlerschranke.
pub fn tsc_bericht() -> alloc::string::String {
    match TSC_QUELLE.load(Ordering::Relaxed) {
        1 => alloc::string::String::from("cpuid"),
        2 => alloc::string::String::from("grundtakt (pit zaehlt nicht)"),
        3 => alloc::string::String::from("hypervisor"),
        _ => alloc::format!("pit, fehlerschranke {} ppm nach {} messung(en)", TSC_PIT_PPM.load(Ordering::Relaxed), TSC_PIT_MESSUNGEN.load(Ordering::Relaxed)),
    }
}

/// Fehlerschranke, ab der eine PIT-Messung genügt (Millionstel); sonst folgt eine weitere, höchstens `PIT_MESSUNGEN`,
/// und die engste zählt. Früher zählte ein einziger Ablauf des Zählers (10 ms): stand die virtuelle CPU unter KVM auf
/// einem belasteten Rechner zwischen Ablauf und Lesung still, war der Takt bis 66 % zu hoch und die Uhr des Gasts
/// lief entsprechend langsam (OFFEN-PLAN 7.28, TON-TREIBER „PCM: ALLES OK (x1, erwartet 2)“).
const PIT_PPM_GRENZE: u64 = 500;
const PIT_MESSUNGEN: u64 = 6;
/// PIT-Takte am Anfang und am Ende einer Messung, aus denen je die engste Lesung genommen wird (6000 = 5 ms).
const PIT_RAND: u16 = 6000;

/// Liest PIT-Kanal 2 (Zählerstand festhalten, dann unteres und oberes Byte).
///
/// # Safety
/// As for `calibrate_tsc_pit`.
// SAFETY: (contract) the PIT ports 0x42/0x43 are the kernel's alone then – see `# Safety`.
unsafe fn pit_lesen() -> u16 {
    outb(0x43, 0b1000_0000);
    let lo = inb(0x42) as u16;
    lo | (inb(0x42) as u16) << 8
}

/// Eine Messung über einen Abwärtslauf von PIT-Kanal 2 (Modus 0 ab 0xffff, 1193182 Hz, gut 50 ms): jede Lesung des
/// Zählers liegt zwischen zwei TSC-Lesungen; aus den ersten und den letzten `PIT_RAND` Takten zählt je die Lesung mit
/// der engsten Klammer. Was zwischen zwei Lesungen geschieht (eine angehaltene virtuelle CPU, eine SMI), macht nur
/// deren Klammer weit und fällt so heraus, statt die Messung zu verfälschen (wie `quick_pit_calibrate` in Linux).
/// `Ok((khz, ppm))` mit der Fehlerschranke in Millionstel; `Err(true)`: es fehlt ein Rand (nochmals messen),
/// `Err(false)`: der PIT zählt nicht.
///
/// # Safety
/// As for `calibrate_tsc_pit`.
// SAFETY: (contract) the PIT ports 0x42/0x43 and 0x61 are the kernel's alone then – see `# Safety`.
unsafe fn pit_messung() -> Result<(u64, u64), bool> {
    let gate = inb(0x61);
    outb(0x61, (gate & !0x02) | 0x01);
    outb(0x43, 0b1011_0000);
    outb(0x42, 0xff);
    outb(0x42, 0xff);
    // (Zählerstand, Mitte der Klammer, Breite der Klammer) der engsten Lesung am Anfang und am Ende
    let mut anfang: Option<(u16, u64, u64)> = None;
    let mut ende: Option<(u16, u64, u64)> = None;
    let mut vorher = 0xffffu16;
    // genug Lesungen für 55 ms, auch wenn eine nur 0,3 µs dauert; ein stehender PIT kostet so keine Sekunde
    for _ in 0..200_000u32 {
        let a = rdtsc();
        let z = pit_lesen();
        let b = rdtsc();
        // erst ab dem Anfang des Abwärtslaufs (davor kann noch der alte Stand stehen)
        if anfang.is_none() && z <= 0xffff - PIT_RAND {
            continue;
        }
        if z > vorher {
            break; // unter 0 gelaufen: die Messung ist zu Ende
        }
        vorher = z;
        let lesung = (z, a / 2 + b / 2, b - a);
        let rand = if z > 0xffff - PIT_RAND {
            &mut anfang
        } else if z < PIT_RAND {
            &mut ende
        } else {
            continue;
        };
        // (Modus 0: der Ausgang geht beim Ablauf hoch und bleibt es. Stand die virtuelle CPU länger als einen Ablauf still,
        // zählt der PIT von oben weiter und jeder Stand sieht gültig aus: Takt 5166 statt 2400 MHz, WSL 26.12.2026)
        if inb(0x61) & 0x20 != 0 {
            break;
        }
        if rand.is_none_or(|(_, _, breite)| lesung.2 < breite) {
            *rand = Some(lesung);
        }
        if z < PIT_RAND / 4 {
            break;
        }
    }
    let lief = vorher <= 0xffff - PIT_RAND || inb(0x61) & 0x20 != 0;
    match (anfang, ende) {
        (Some(a), Some(e)) => pit_rechnen(a, e).ok_or(true),
        _ => Err(lief),
    }
}

/// Aus der engsten Lesung am Anfang und am Ende `(Zählerstand, TSC-Mitte, Klammerbreite)`: `(khz, ppm)`.
fn pit_rechnen(anfang: (u16, u64, u64), ende: (u16, u64, u64)) -> Option<(u64, u64)> {
    let takte = anfang.0.checked_sub(ende.0)? as u64;
    let tsc = ende.1.checked_sub(anfang.1)?;
    if takte < 1000 || tsc == 0 {
        return None;
    }
    let khz = (tsc as u128 * 1_193_182 / (takte as u128 * 1000)) as u64;
    Some((khz.max(1000), (anfang.2 + ende.2) * 1_000_000 / tsc))
}

/// # Safety
/// Once at start-up on the boot core, before anything else drives the PIT or port 0x61 (speaker gate).
// SAFETY: (contract) the PIT ports 0x42/0x43 and 0x61 are the kernel's alone then – see `# Safety`.
unsafe fn calibrate_tsc_pit() {
    let mut beste: Option<(u64, u64)> = None;
    let mut n = 0;
    while n < PIT_MESSUNGEN {
        n += 1;
        match pit_messung() {
            Ok(m) if beste.is_none_or(|(_, ppm)| m.1 < ppm) => beste = Some(m),
            Ok(_) | Err(true) => {}
            Err(false) => break,
        }
        if beste.is_some_and(|(_, ppm)| ppm <= PIT_PPM_GRENZE) {
            break;
        }
    }
    let (mut khz, ppm) = beste.unwrap_or((1000, 1_000_000));
    TSC_PIT_PPM.store(ppm, Ordering::Relaxed);
    TSC_PIT_MESSUNGEN.store(n, Ordering::Relaxed);
    if beste.is_none() {
        // PIT zählt nicht (abgeschaltet): Grundtakt des Prozessors nehmen, sonst 2 GHz annehmen
        let max = core::arch::x86_64::__cpuid(0).eax;
        let basis = if max >= 0x16 { core::arch::x86_64::__cpuid(0x16).eax as u64 & 0xffff } else { 0 };
        khz = if basis != 0 { basis * 1000 } else { 2_000_000 };
        TSC_QUELLE.store(2, Ordering::Relaxed);
    }
    TSC_KHZ.store(khz, Ordering::Relaxed);
    TSC_START.store(rdtsc(), Ordering::Relaxed);
}

pub fn tsc_khz() -> u64 {
    TSC_KHZ.load(Ordering::Relaxed).max(1)
}

/// Millisekunden seit Kernstart
pub fn uptime_ms() -> u64 {
    (rdtsc() - TSC_START.load(Ordering::Relaxed)) / tsc_khz()
}

/// Nanosekunden seit Kernstart
pub fn uptime_ns() -> u64 {
    let t = rdtsc() - TSC_START.load(Ordering::Relaxed);
    (t as u128 * 1_000_000 / tsc_khz() as u128) as u64
}

pub fn sleep_us(us: u64) {
    let end = rdtsc() + us * tsc_khz() / 1000;
    while rdtsc() < end {
        pause();
    }
}
