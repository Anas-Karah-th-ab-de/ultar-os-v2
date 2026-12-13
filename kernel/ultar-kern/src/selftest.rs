//! Selbsttest auf echter Hardware: läuft beim Start, wenn auf einer FAT-Partition (z. B. dem USB-Stick)
//! die Datei `ultar-kern/selbsttest.txt` liegt. Prüft Prozessor, Speicher, Geräte, Datenträger, Netz und
//! Programme in Ring 3 und schreibt das ganze Kernprotokoll in diese Datei (an Ort und Stelle, ohne die
//! FAT-Verwaltung zu ändern). Auf den Datenträgern des Rechners wird nichts geschrieben.

use crate::driver::{BLOCK, DEVICES, NET};
use crate::{kprintln, shell};
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

const DATEI: &str = "ultar-kern/selbsttest.txt";

/// Before each longer step: names it and writes the log so far into the file, so a step that hangs on
/// a machine is seen in the file after the restart (OFFEN-PLAN 3.25: the remote-test kernel ran into its
/// 15-minute limit and left no protocol, it was written only at the end).
fn zwischenstand(step: &str) {
    kprintln!("[test] Schritt: {step}");
    write_log();
}

/// The log so far into the file. The buffer may be refused (a test program has taken the memory on
/// purpose): then this copy is left out.
fn write_log() {
    LAST_COPY.store(crate::arch::uptime_ms(), Ordering::Relaxed);
    let Some(mut log) = crate::mem::try_with_capacity::<u8>(crate::klog::GROESSE) else {
        return;
    };
    crate::klog::dump(|b| log.extend_from_slice(b));
    let _ = crate::fs::fat_overwrite(DATEI, &log);
}

/// The self test runs (set by [`run`] until its end).
static RUNNING: AtomicBool = AtomicBool::new(false);
/// Uptime (ms) of the last copy of the log into the file.
static LAST_COPY: AtomicU64 = AtomicU64::new(0);

/// From the kernel's process loop (`proc::run_all`): while the self test runs, the log goes into the
/// file every 10 s – also in the middle of a test program, so a program that hangs on a machine shows
/// how far it got (OFFEN-PLAN 3.25: the remote test stood in `grenztest` with nothing after the step
/// line). Cheap when no self test runs.
pub fn tick() {
    if RUNNING.load(Ordering::Relaxed)
        && crate::arch::uptime_ms().saturating_sub(LAST_COPY.load(Ordering::Relaxed)) >= 10_000
    {
        write_log();
    }
}

pub fn wanted() -> bool {
    #[cfg(feature = "remote-test")]
    return true;
    #[allow(unreachable_code)]
    crate::fs::fat_has(DATEI)
}

fn programm(name: &str) -> Option<String> {
    ["/bin/", "/boot/efi/bin/"]
        .iter()
        .map(|d| alloc::format!("{d}{name}"))
        .find(|p| matches!(crate::fs::stat(p), Some((0, _))))
}

/// One more program, named by the test medium in `ultar/testprogramm`: the first line is the
/// command line, every further line `NAME=value` for its environment, the word `spur` (log its
/// system calls) or `abgewiesen` (log the requests the graphics node refuses). Runs after the
/// graphics tests, e.g. a Vulkan probe from a package disk.
fn extra_program() {
    let Some(text) = ["/ultar/testprogramm", "/boot/efi/ultar/testprogramm"]
        .iter()
        .find_map(|p| crate::fs::read_all(p))
    else {
        return;
    };
    let text = String::from_utf8_lossy(&text).into_owned();
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    let argv: Vec<String> = lines
        .next()
        .unwrap_or("")
        .split_whitespace()
        .map(String::from)
        .collect();
    let Some(path) = argv.first().cloned() else {
        return;
    };
    let mut env = Vec::new();
    let mut trace = false;
    for l in lines {
        if l == "spur" {
            trace = true;
        } else if l == "abgewiesen" {
            crate::svcdev::dri::LOG_REFUSED.store(true, core::sync::atomic::Ordering::Relaxed);
        } else {
            env.push(String::from(l));
        }
    }
    kprintln!("[test] extra program {path}:");
    crate::syscall::TRACE.store(trace, core::sync::atomic::Ordering::Relaxed);
    match crate::proc::spawn(&path, argv, env) {
        Ok(_) => crate::proc::run_all(),
        Err(e) => kprintln!("  error: {e}"),
    }
    crate::syscall::TRACE.store(false, core::sync::atomic::Ordering::Relaxed);
    kprintln!("[test] extra program done");
}

pub fn run() {
    // Only for proving the restart deadline in the emulator: hang on purpose.
    if option_env!("ULTAR_TEST_HANG").is_some() {
        kprintln!("[test] hanging on purpose");
        loop {
            core::hint::spin_loop();
        }
    }
    // Only for proving the hardware watchdog in the emulator: hang with interrupts off.
    if option_env!("ULTAR_TEST_WDT_HANG").is_some() {
        crate::testfehler::wachhund();
    }
    // Only for proving the guard page in the emulator: run a stack over its bottom on purpose.
    if option_env!("ULTAR_TEST_KSTACK_OVERRUN").is_some() {
        crate::testfehler::kstapel();
    }
    let t0 = crate::arch::uptime_ms();
    RUNNING.store(true, Ordering::Relaxed);
    kprintln!(
        "=== Ultar-Kern Selbsttest (Version {}) ===",
        env!("CARGO_PKG_VERSION")
    );
    kprintln!(
        "Zeit (RTC, UTC): {} s seit 1970",
        crate::syscall::epoch_secs()
    );
    shell::info();
    let (on, all) = crate::apic::cpu_count();
    kprintln!(
        "[test] Prozessorkerne: {on} von {all} gestartet {}",
        if on as usize == all {
            "OK"
        } else {
            "– TEILWEISE"
        }
    );
    match crate::kstack::KStack::new(4096) {
        Some(s) => {
            let guard = s.as_ptr() as u64 - crate::kstack::GUARD as u64;
            let on = s.guarded() && crate::paging::is_guard(guard);
            drop(s);
            let off = !crate::paging::is_guard(guard);
            kprintln!(
                "[test] Kernel-Stapel: Schutzseite {}",
                if on && off { "OK" } else { "FEHLER" }
            );
        }
        None => kprintln!("[test] Kernel-Stapel: kein Speicher"),
    }
    kprintln!(
        "[test] Hardware-Wachhund: {}",
        if crate::wachhund::armed() {
            "aktiv"
        } else {
            "nicht vorhanden"
        }
    );
    kprintln!("[test] PCI-Geräte:");
    for b in DEVICES.lock().iter() {
        let d = &b.dev;
        kprintln!(
            "  {}  {:<28} {}",
            d.id(),
            d.class_name(),
            b.driver
                .unwrap_or(if b.error.is_some() { "FEHLER" } else { "-" })
        );
        if let Some(e) = &b.error {
            kprintln!("      Fehler: {e}");
        }
    }
    // ECAM: jedes Gerät muss über das Speicherfenster dieselbe Kennung liefern wie über die Ports
    if crate::pci::ecam_available() {
        let mut gleich = 0;
        let mut fehler = 0;
        let mut ext = 0;
        for b in DEVICES.lock().iter() {
            let d = &b.dev;
            if d.r32x(0) == Some(d.r32(0)) {
                gleich += 1;
            } else {
                fehler += 1;
                kprintln!("  ECAM-Abweichung bei {}", d.id());
            }
            ext += d.ext_caps().len();
        }
        kprintln!("[test] ECAM: {gleich} Geräte gleich, {fehler} abweichend, {ext} erweiterte Fähigkeiten {}", if fehler == 0 { "OK" } else { "FEHLER" });
    } else {
        kprintln!("[test] ECAM: nicht verfügbar");
    }
    kprintln!("[test] Datenträger (nur lesen):");
    let n = BLOCK.lock().len();
    for i in 0..n {
        let r = {
            let mut bl = BLOCK.lock();
            let d = &mut bl[i];
            let mut buf = vec![0u8; d.sector_size().max(512)];
            let t = crate::arch::uptime_ms();
            let ok = d.read(0, &mut buf).is_ok();
            (
                d.name(),
                d.sectors() * d.sector_size() as u64 >> 20,
                ok,
                crate::arch::uptime_ms() - t,
            )
        };
        kprintln!(
            "  {}: {} MB, Sektor 0 lesen {} ({} ms)",
            r.0,
            r.1,
            if r.2 { "OK" } else { "FEHLER" },
            r.3
        );
        shell::partitions(i);
    }
    kprintln!("[test] Dateisysteme:");
    for (p, t, rw) in crate::fs::mounts() {
        kprintln!("  {p} ({t}{})", if rw { "" } else { ", read only" });
    }
    if NET.lock().is_empty() {
        kprintln!("[test] Netz: kein Netzwerkgerät mit Treiber");
    } else {
        let cfg = *crate::net::CONFIG.lock();
        match cfg {
            Some(c) => kprintln!(
                "[test] Netz: DHCP OK, IP {}.{}.{}.{}",
                c.ip[0],
                c.ip[1],
                c.ip[2],
                c.ip[3]
            ),
            None => kprintln!("[test] Netz: DHCP ohne Antwort (Kabel gesteckt?)"),
        }
        if let Some(c) = cfg {
            match crate::net::ping(crate::net::active_nic(), c.gw) {
                Some(ms) => kprintln!("[test] Ping Router: {ms} ms OK"),
                None => kprintln!("[test] Ping Router: keine Antwort"),
            }
        }
    }
    // Programme in Ring 3 (vom Stick): Fäden, Signale, Sockets, epoll, glibc; zelltest = escape tests of the isolation;
    // grenztest = resource groups, limits and the attacks that must not stop the machine;
    // ultar-compositor-testclient kerncheck = compositor on fb0 + two app processes (verdict COMPOSITOR-CHECK:)
    for (p, args) in [
        ("kerntest", vec!["kerntest"]),
        ("ereignis", vec!["ereignis"]),
        ("hallo-glibc", vec!["hallo-glibc"]),
        ("busck", vec!["busck"]),
        ("zelltest", vec!["zelltest"]),
        ("rechtetest", vec!["rechtetest"]),
        ("geraetetest", vec!["geraetetest"]),
        ("weckertest", vec!["weckertest"]),
        ("spawntest", vec!["spawntest"]),
        ("fenstertest", vec!["fenstertest"]),
        ("grenztest", vec!["grenztest"]),
        (
            "ultar-compositor-testclient",
            vec![
                "ultar-compositor-testclient",
                "/tmp/ultar-ui",
                "kerncheck",
                "/bin/ultar-compositor",
            ],
        ),
    ] {
        match programm(p) {
            Some(path) => {
                zwischenstand(p);
                kprintln!("[test] Programm {p}:");
                // argv[0] is where the program lies: on a test medium that is /boot/efi/bin, and a
                // program that starts itself again (spawntest) needs it (SPAWNTEST on the Beelink)
                let argv = core::iter::once(path.clone())
                    .chain(args.into_iter().skip(1).map(String::from))
                    .collect();
                match crate::proc::spawn(&path, argv, vec![String::from("PATH=/bin")]) {
                    Ok(_) => crate::proc::run_all(),
                    Err(e) => kprintln!("  Fehler: {e}"),
                }
                // a removed group that still holds memory after this program: which step left it (HW-9 E3:
                // 4112 bytes of a cell were there before `grenztest`, from one of the steps before)
                let (groups, bytes) = crate::groups::lingering();
                if groups != 0 {
                    kprintln!(
                        "[test] nach {p}: entfernte Gruppen mit Rest {groups}, {bytes} Bytes:{}",
                        crate::groups::lingering_text()
                    );
                }
            }
            None => kprintln!("[test] Programm {p}: nicht auf dem Stick"),
        }
    }
    // Intel display: takeover, flips with CRC proof, vblank rate, hot-plug, EDID (INTELTEST: …)
    zwischenstand("intel-display");
    crate::drivers::intel_display::selftest::run();
    // Intel GT (render/compute side): identification, engines, GuC image and signature (GTTEST: …)
    zwischenstand("intel-gt");
    crate::drivers::intel_display::gt::selftest();
    // a program on the GPU render node the GT test published (DRITEST: …); only on the test medium
    zwischenstand("dritest");
    if let Some(path) = programm("dritest") {
        kprintln!("[test] Programm dritest:");
        match crate::proc::spawn(
            &path,
            vec![String::from("dritest")],
            vec![String::from("PATH=/bin")],
        ) {
            Ok(_) => crate::proc::run_all(),
            Err(e) => kprintln!("  Fehler: {e}"),
        }
    }
    zwischenstand("extra-program");
    extra_program();
    // Intel NPU: clock fuses, power-up to a running IP block, power-down (NPUTEST: …)
    zwischenstand("intel-npu");
    crate::drivers::intel_npu::selftest();
    // a program on the NPU's node (ACCELTEST: …); only on the test medium
    zwischenstand("acceltest");
    if let Some(path) = programm("acceltest") {
        kprintln!("[test] Programm acceltest:");
        match crate::proc::spawn(
            &path,
            vec![String::from("acceltest")],
            vec![String::from("PATH=/bin")],
        ) {
            Ok(_) => crate::proc::run_all(),
            Err(e) => kprintln!("  Fehler: {e}"),
        }
    }
    // USB4: host router over the driver's own rings, ports, adapters (USB4TEST: …)
    zwischenstand("usb4");
    crate::drivers::usb4_cmd::selftest();
    crate::werkstatt::report();
    kprintln!(
        "[test] Dauer des Selbsttests: {} ms, Kern läuft seit {} ms",
        crate::arch::uptime_ms() - t0,
        crate::arch::uptime_ms()
    );
    RUNNING.store(false, Ordering::Relaxed);
    // Protokoll schreiben
    let mut log = alloc::vec::Vec::new();
    crate::klog::dump(|b| log.extend_from_slice(b));
    match crate::fs::fat_overwrite(DATEI, &log) {
        Some(p) => kprintln!(
            "[test] Protokoll geschrieben: {p} – Stick unter Windows öffnen und Datei schicken"
        ),
        None => {
            kprintln!("[test] Protokoll konnte nicht geschrieben werden (Bildschirmfoto machen)")
        }
    }
    #[cfg(feature = "remote-test")]
    {
        kprintln!("[test] remote-test: restarting in 3 s");
        crate::arch::sleep_us(3_000_000);
        crate::power::neustart();
    }
    #[allow(unreachable_code)]
    if crate::fs::fat_has("ultar-kern/auto-aus") {
        kprintln!("[test] auto-aus: schalte in 5 s aus");
        crate::arch::sleep_us(5_000_000);
        crate::power::aus()
    }
    kprintln!("[test] fertig – `aus` schaltet aus, `neustart` startet neu");
}
