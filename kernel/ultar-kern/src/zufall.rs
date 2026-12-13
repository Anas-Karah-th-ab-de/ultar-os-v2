//! The kernel's random service: a ChaCha20 DRBG behind a SHA-256 entropy pool.
//!
//! Before this file the kernel drew its random numbers from a xorshift state mixed with the time
//! stamp counter, RDRAND on top where the processor has it. That is no cryptographic generator:
//! without RDRAND the state is small and guessable, the load/store of the state was no atomic
//! update on several cores, and nothing said whether enough entropy was in it (audit of
//! 2026-12-05, docs/SECURITY-THREAT-MODEL.md). A second audit found that the first version of
//! this file counted timing jitter alone as 256 bits without any health test; that is fixed here.
//!
//! The logic lives in the host-tested crate `ultar-zufall` (`system/core/ultar-zufall`): SHA-256,
//! ChaCha20, the generator with credit, reseed counter and fast key erasure, the health tests of
//! NIST SP 800-90B for the jitter source and the check of RDRAND/RDSEED values. This module adds
//! the processor instructions, the lock and the interface.
//!
//! * **Sources** feed the pool: RDSEED (credit 64 bits per value) and RDRAND (32 bits per value)
//!   where the processor has them - each batch checked for the known failures (all ones, all
//!   zeros, repeated values: `ultar_zufall::cpu`), a failing instruction is not used again until
//!   the next start; timing jitter of the processor through the health tests (Repetition Count
//!   Test, Adaptive Proportion Test, start-up test over 1024 samples; credit 1/16 bit per sample,
//!   `ultar_zufall::gesundheit`); virtio-rng (`drivers/virtio_rng.rs`) and whatever a driver hands
//!   in later. The generator counts as **seeded** at 256 credited bits.
//! * **Not seeded** (no RDSEED/RDRAND that passed, the jitter source failed its tests, no
//!   virtio-rng yet): no output at all. [`versuchen`] says so (getrandom with `GRND_NONBLOCK`
//!   answers `EAGAIN`, without it the caller sleeps and the call is repeated); [`bytes`]/[`u64`]
//!   for the kernel's own callers wait until a source delivers. Never a weak fallback.
//! * **One lock** (`spin::Mutex`, interrupts off while held) around the whole state - generator,
//!   health-test state and the last processor values: a request on one core cannot overwrite the
//!   update of another, the jitter samples of one collection come from one core without another
//!   core's test state in between, and an interrupt handler that asks for random numbers cannot
//!   dead-lock on its own core. The price: while the generator seeds (a few thousand jitter
//!   samples) other cores that want random numbers spin.

use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use ultar_zufall::{cpu, jitter_sammeln, Ausfall, Drbg, Gesundheit, SEED_BITS};

/// Bit flags of the sources that contributed so far (for `sicherheit`).
static QUELLEN: AtomicU32 = AtomicU32::new(0);
const Q_RDSEED: u32 = 1;
const Q_RDRAND: u32 = 2;
const Q_JITTER: u32 = 4;
const Q_VIRTIO: u32 = 8;
const Q_ANDERE: u32 = 16;

/// State of one processor instruction (RDSEED or RDRAND).
struct CpuQuelle {
    /// Off after a batch failed the check (until the next start).
    aus: bool,
    /// The last value of the last batch (a repeat across batches is a failure too).
    letzter: Option<u64>,
}

struct Zustand {
    drbg: Drbg,
    jitter: Gesundheit,
    rdseed: CpuQuelle,
    rdrand: CpuQuelle,
    /// A message for the log, written after the lock is released.
    meldung: Option<&'static str>,
}

static ZUSTAND: spin::Mutex<Zustand> = spin::Mutex::new(Zustand {
    drbg: Drbg::neu(),
    jitter: Gesundheit::neu(),
    rdseed: CpuQuelle {
        aus: false,
        letzter: None,
    },
    rdrand: CpuQuelle {
        aus: false,
        letzter: None,
    },
    meldung: None,
});

/// The state's lock with interrupts off on this core while it is held (an interrupt handler that
/// asks for random numbers would otherwise spin on a lock its own core holds).
/// Fields are dropped in declaration order: the lock is released first, then IF is restored.
struct Sperre {
    guard: spin::MutexGuard<'static, Zustand>,
    _irq: IrqZurueck,
}

/// Restores the interrupt flag of this core when dropped (after the lock of [`Sperre`]).
struct IrqZurueck {
    war_an: bool,
}

impl Sperre {
    fn nehmen() -> Self {
        let flags: u64;
        // SAFETY: reads RFLAGS through the stack and clears IF; no memory of the program is touched.
        unsafe { core::arch::asm!("pushfq", "pop {}", "cli", out(reg) flags) };
        let irq = IrqZurueck {
            war_an: flags & (1 << 9) != 0,
        };
        Self {
            guard: ZUSTAND.lock(),
            _irq: irq,
        }
    }

    /// Releases the lock (then restores IF) and writes the message the state collected, if any.
    fn freigeben(mut self) {
        let m = self.meldung.take();
        drop(self);
        if let Some(m) = m {
            crate::kprintln!("[zufall] {m}");
        }
    }
}

impl core::ops::Deref for Sperre {
    type Target = Zustand;
    fn deref(&self) -> &Zustand {
        &self.guard
    }
}

impl core::ops::DerefMut for Sperre {
    fn deref_mut(&mut self) -> &mut Zustand {
        &mut self.guard
    }
}

impl Drop for IrqZurueck {
    fn drop(&mut self) {
        if self.war_an {
            // SAFETY: restores IF to what it was when the lock was taken.
            unsafe { core::arch::asm!("sti") };
        }
    }
}

// ------------------------------------------------------------------ sources

/// Whether the processor reports RDRAND (`rdrand`: CPUID.1.ECX[30]) or RDSEED (CPUID.7.EBX[18]).
fn cpu_has(rdrand: bool) -> bool {
    // CPUID is available on every x86_64 processor (safe intrinsic)
    if rdrand {
        core::arch::x86_64::__cpuid(1).ecx & (1 << 30) != 0
    } else {
        core::arch::x86_64::__cpuid_count(7, 0).ebx & (1 << 18) != 0
    }
}

/// Fills `out` from RDSEED (true entropy) and reports how many values it got (packed at the front).
fn rdseed(out: &mut [u64]) -> usize {
    if !cpu_has(false) {
        return 0;
    }
    let mut n = 0;
    for _ in 0..out.len() {
        let mut v = 0u64;
        // RDSEED may say "no entropy yet" a few times in a row
        for _ in 0..64 {
            // SAFETY: the processor reports RDSEED in CPUID.7.EBX[18].
            if unsafe { core::arch::x86_64::_rdseed64_step(&mut v) } == 1 {
                out[n] = v;
                n += 1;
                break;
            }
            crate::arch::pause();
        }
    }
    n
}

/// Fills `out` from RDRAND and reports how many values it got (packed at the front).
fn rdrand(out: &mut [u64]) -> usize {
    if !cpu_has(true) {
        return 0;
    }
    let mut n = 0;
    for _ in 0..out.len() {
        let mut v = 0u64;
        for _ in 0..16 {
            // SAFETY: the processor reports RDRAND in CPUID.1.ECX[30].
            if unsafe { core::arch::x86_64::_rdrand64_step(&mut v) } == 1 {
                out[n] = v;
                n += 1;
                break;
            }
        }
    }
    n
}

/// One batch of RDSEED (`seed`) or RDRAND values into the pool, checked first
/// (`ultar_zufall::cpu::pruefen`); a failing batch is discarded and switches the instruction off.
/// Returns whether values went in.
fn cpu_mischen(z: &mut Zustand, seed: bool, credit_je_wert: u32) -> bool {
    let q = if seed { &mut z.rdseed } else { &mut z.rdrand };
    if q.aus {
        return false;
    }
    let mut buf = [0u64; 8];
    let n = if seed {
        rdseed(&mut buf)
    } else {
        rdrand(&mut buf)
    };
    if n == 0 {
        return false;
    }
    if let Err(v) = cpu::pruefen(&buf[..n], q.letzter) {
        q.aus = true;
        z.meldung = Some(match (seed, v) {
            (true, cpu::Verdacht::Festwert) => {
                "RDSEED verworfen: Festwert (0 oder alle Bits 1) - nicht mehr benutzt"
            }
            (true, cpu::Verdacht::Wiederholung) => {
                "RDSEED verworfen: Werte wiederholen sich - nicht mehr benutzt"
            }
            (false, cpu::Verdacht::Festwert) => {
                "RDRAND verworfen: Festwert (0 oder alle Bits 1) - nicht mehr benutzt"
            }
            (false, cpu::Verdacht::Wiederholung) => {
                "RDRAND verworfen: Werte wiederholen sich - nicht mehr benutzt"
            }
        });
        return false;
    }
    q.letzter = Some(buf[n - 1]);
    let bytes: [u8; 64] = core::array::from_fn(|i| buf[i / 8].to_le_bytes()[i % 8]);
    z.drbg.mischen(&bytes[..n * 8], n as u32 * credit_je_wert);
    buf.fill(0);
    QUELLEN.fetch_or(if seed { Q_RDSEED } else { Q_RDRAND }, Ordering::Relaxed);
    true
}

/// One collection of timing jitter worth `bits` credited bits, through the health tests; a failed
/// collection is discarded (nothing goes into the pool) and noted for the log.
///
/// A raw sample is the difference of two time stamp counter readings around a little memory work
/// whose address depends on the previous samples (cache, pipeline and interrupt state vary it).
fn jitter_mischen(z: &mut Zustand, bits: u32) {
    let mut last = crate::arch::rdtsc();
    let mut acc = [0u64; 8];
    let mut i = 0usize;
    let probe = || {
        let k = (acc[i & 7] as usize) & 7;
        acc[k] = acc[k]
            .wrapping_mul(0x9E37_79B9_7F4A_7C15)
            .wrapping_add(last);
        let now = crate::arch::rdtsc();
        let d = now.wrapping_sub(last);
        acc[i & 7] ^= d.rotate_left((i & 63) as u32);
        last = now;
        i += 1;
        d
    };
    match jitter_sammeln(&mut z.jitter, bits, probe) {
        Ok((h, credit)) => {
            z.drbg.mischen(&h, credit);
            QUELLEN.fetch_or(Q_JITTER, Ordering::Relaxed);
        }
        Err(a) => {
            z.meldung = Some(match a {
                Ausfall::Wiederholung => {
                    "Jitter verworfen: Repetition Count Test (SP 800-90B 4.4.1) nicht bestanden"
                }
                Ausfall::Anteil => {
                    "Jitter verworfen: Adaptive Proportion Test (SP 800-90B 4.4.2) nicht bestanden"
                }
                Ausfall::Abgeschaltet => {
                    "Jitter-Quelle abgeschaltet (Gesundheitstests mehrfach nicht bestanden)"
                }
            });
        }
    }
}

// ------------------------------------------------------------------ seeding and output

/// Seeds from the processor's own sources until the credit is full or no source is left. Called
/// under the lock while the generator is not seeded.
fn saeen(z: &mut Zustand) {
    // RDSEED is conditioned true entropy: full credit; RDRAND is DRBG output of the processor: half
    cpu_mischen(z, true, 64);
    cpu_mischen(z, false, 32);
    // jitter until the credit is full (a processor without RDSEED/RDRAND, or a hypervisor that
    // hides them); every failed round counts towards the switch-off of the source, so this ends
    while !z.drbg.gesaet() && !z.jitter.abgeschaltet() {
        jitter_mischen(z, SEED_BITS);
    }
    // some jitter on top, so two machines with the same hardware state differ
    if z.drbg.gesaet() && !z.jitter.abgeschaltet() {
        jitter_mischen(z, 16);
    }
}

/// Output under the lock: seeds first when needed, fresh processor entropy before a reseed by
/// amount; `false` (nothing written) while not seeded.
fn fuellen(z: &mut Zustand, out: &mut [u8]) -> bool {
    if !z.drbg.gesaet() {
        saeen(z);
    }
    if z.drbg.gesaet() && z.drbg.reseed_faellig() {
        // fresh processor entropy on the way (no credit), then a new key from the pool
        if !cpu_mischen(z, true, 0) {
            cpu_mischen(z, false, 0);
        }
    }
    z.drbg.erzeugen(out).is_ok()
}

// ------------------------------------------------------------------ interface

/// Seeds the generator early in the start (processor sources, jitter) so that the first consumer
/// does not pay for it, and reports the sources.
pub fn init() {
    let mut z = Sperre::nehmen();
    if !z.drbg.gesaet() {
        saeen(&mut z);
    }
    let gesaet = z.drbg.gesaet();
    z.freigeben();
    let q = quellen_text(QUELLEN.load(Ordering::Relaxed));
    if gesaet {
        crate::kprintln!("[zufall] chacha20-drbg gesaet, quellen: {q}");
    } else {
        crate::kprintln!("[zufall] WARNUNG: chacha20-drbg NICHT gesaet (quellen: {q}) - Zufall wartet auf eine Quelle (virtio-rng)");
    }
}

/// Random bytes if the generator is seeded (seeds first when it can); `false` and nothing written
/// otherwise. For callers that can wait or report an error (getrandom, /dev/random).
pub fn versuchen(out: &mut [u8]) -> bool {
    let mut z = Sperre::nehmen();
    let ok = fuellen(&mut z, out);
    z.freigeben();
    ok
}

/// Random bytes from the DRBG for the kernel's own callers: waits until the generator is seeded
/// (the lock is free and interrupts are as before while it waits, so virtio-rng can deliver).
/// Never a weak fallback.
pub fn bytes(out: &mut [u8]) {
    static GEMELDET: AtomicBool = AtomicBool::new(false);
    while !versuchen(out) {
        if !GEMELDET.swap(true, Ordering::Relaxed) {
            crate::kprintln!("[zufall] nicht gesaet: Aufrufer wartet auf Entropie (keine Quelle hat die Pruefung bestanden)");
        }
        for _ in 0..100_000 {
            crate::arch::pause();
        }
    }
}

/// A random 64-bit value from the DRBG (waits for the seeding like [`bytes`]).
pub fn u64() -> u64 {
    let mut b = [0u8; 8];
    bytes(&mut b);
    u64::from_le_bytes(b)
}

/// Entropy from outside (virtio-rng, a hardware source, a driver): hashed into the pool with
/// `credit` bits (how many of the bits the source vouches for). `virtio` marks the virtio-rng
/// device for `sicherheit`.
pub fn mischen(data: &[u8], credit: u32, virtio: bool) {
    let mut z = Sperre::nehmen();
    z.drbg.mischen(data, credit);
    QUELLEN.fetch_or(if virtio { Q_VIRTIO } else { Q_ANDERE }, Ordering::Relaxed);
}

/// Bytes a program wrote to `/dev/random` (the user-mode virtio-rng driver, `rngd`-like tools):
/// hashed into the pool without credit, as on Linux – they can add to the pool, never take from
/// it, and they mark no source in `sicherheit`.
pub fn von_programm(data: &[u8]) {
    let mut z = Sperre::nehmen();
    z.drbg.mischen(data, 0);
    VON_PROGRAMM.fetch_add(data.len() as u64, Ordering::Relaxed);
}

/// Bytes programs wrote to `/dev/random` since the start.
pub static VON_PROGRAMM: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// Whether the key came from a pool with a full credit.
pub fn seeded() -> bool {
    Sperre::nehmen().drbg.gesaet()
}

fn quellen_text(q: u32) -> &'static str {
    // every combination as one static text (no allocation in `sicherheit` paths); index bits:
    // rdseed, rdrand, jitter, virtio-rng
    const T: [&str; 16] = [
        "keine",
        "rdseed",
        "rdrand",
        "rdseed+rdrand",
        "jitter",
        "rdseed+jitter",
        "rdrand+jitter",
        "rdseed+rdrand+jitter",
        "virtio-rng",
        "rdseed+virtio-rng",
        "rdrand+virtio-rng",
        "rdseed+rdrand+virtio-rng",
        "jitter+virtio-rng",
        "rdseed+jitter+virtio-rng",
        "rdrand+jitter+virtio-rng",
        "rdseed+rdrand+jitter+virtio-rng",
    ];
    T[(q & (Q_RDSEED | Q_RDRAND | Q_JITTER | Q_VIRTIO)) as usize]
}

/// The sources that fed the pool so far, for `sicherheit`.
pub fn quellen() -> &'static str {
    quellen_text(QUELLEN.load(Ordering::Relaxed))
}
