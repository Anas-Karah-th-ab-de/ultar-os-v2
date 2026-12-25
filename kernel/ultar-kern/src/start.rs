//! Start helpers of the kernel (docs/archiv/architecture/kern-altlast-3.7.md, S7): what `main.rs` and `selftest.rs` need to
//! bring the machine up - the overview lines of the log, the first address, the partitions of a disk, the session
//! (PID 1) with its restart, the developer access - and the work of core 0 while no program runs in the foreground.
//! No commands: the kernel console (`shell.rs`) is only in a test kernel (cargo feature `konsole`).

use crate::driver::{BLOCK, NET};
use crate::{arch, kprintln, mem};
use alloc::string::String;
use alloc::vec;

/// Set at start on an installed system (main.rs).
pub(crate) static INSTALLED: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
/// Tells the console that this start is an installed system (not a test image or an installation medium).
pub fn set_installed(yes: bool) {
    INSTALLED.store(yes, core::sync::atomic::Ordering::Relaxed);
}

static LETZTES_NETZ: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// Leerlauf ohne Vordergrund (Bild ohne Sitzung, Prüfkonsole): Netz bedienen (Verbund-Meldungen, ARP) und Hintergrund-Dienste weiterlaufen lassen
pub fn leerlauf() {
    let t = arch::uptime_ms();
    if t.wrapping_sub(LETZTES_NETZ.load(core::sync::atomic::Ordering::Relaxed)) >= 20 {
        LETZTES_NETZ.store(t, core::sync::atomic::Ordering::Relaxed);
        // also without an address: the lease, a drive just put in and the journals wait for this look
        crate::socket::poll();
        crate::proc::hintergrund_schritt();
        crate::ferntest::tick();
        entwickler_nachsehen();
    }
}

/// Entwickler-Zugang (SSH) starten, wenn eingeschaltet und vorhanden: `/etc/ultar/entwickler` oder
/// `/data/ultar/entwickler/an` (`…/aus` schaltet ab); Port aus `/data/ultar/entwickler/port` (Standard 2222). Öffnet nur diesen Port.
/// The program runs as root with `Rights::DEVELOPER` only; it starts every session as a user of its own
/// without any right (SECURITY-AUDIT S-03, `system/services/ultar-sshd/src/sitzung.rs`).
/// The SSH listener the kernel started (its process, 0: none) and when (ms since start).
static SSH_PID: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
static SSH_SEIT: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
/// Shortest time between two starts of the listener (one that ends at once does not start in a loop).
const SSH_PAUSE_MS: u64 = 10_000;
/// When the switch was last looked at (ms since start).
static SSH_BLICK: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// How long the look waits at most for a quiet moment of the disks (a test kernel less, panik-test.sh).
fn patience_ms() -> u64 {
    option_env!("ULTAR_BLICK_S").and_then(|s| s.parse().ok()).unwrap_or(60) * 1000
}

/// From the kernel's loops: switched on while running (the first start writes `an` from the
/// installer's answers only after the kernel looked at boot; `ultar-sshd an`; the switch in Settings),
/// the listener starts now instead of after the next start (OFFEN-PLAN 7.6a; G1 15.12.2026: after every
/// installation SSH stayed closed until a second start). The same switch, the same sealed folder and
/// the same rights as at boot; a look every 2 s, three file lookups. The listener ends when the switch goes
/// off (`ultar-sshd`, `EXIT_ZU`); switched on again it starts again, as after a crash.
pub fn entwickler_nachsehen() {
    use core::sync::atomic::Ordering;
    let t = arch::uptime_ms();
    // (while somebody stores a large file the look waits, for a minute at most: each lookup stands behind a piece of
    // that file. Beside a slow stick that was up to 0.7 s of every two seconds until 25.12.2026)
    let since = t.wrapping_sub(SSH_BLICK.load(Ordering::Relaxed));
    if since < 2000 || since < patience_ms() && !crate::fs::at_rest() {
        return;
    }
    SSH_BLICK.store(t, Ordering::Relaxed);
    let pid = SSH_PID.load(Ordering::Relaxed);
    if pid != 0 {
        if crate::proc::laeuft(pid) || t.saturating_sub(SSH_SEIT.load(Ordering::Relaxed)) < SSH_PAUSE_MS {
            return;
        }
        SSH_PID.store(0, Ordering::Relaxed);
    }
    if crate::fs::developer() {
        // a process's table may be loaded here (process loop); the start builds a new one from the kernel's
        arch::kernel_cr3();
        entwickler_starten();
    }
}

pub fn entwickler_starten() {
    if SSH_PID.load(core::sync::atomic::Ordering::Relaxed) != 0 {
        return;
    }
    let an = crate::fs::developer();
    let Some(prog) = ["/usr/bin/ultar-sshd", "/boot/efi/bin/ultar-sshd"].iter().find(|p| matches!(crate::fs::stat(p), Some((0, _)))) else { return };
    if !an {
        return;
    }
    // the port file counts only in the sealed folder, like the switch
    let port: u16 = crate::fs::read_all("/data/ultar/entwickler/port")
        .filter(|_| crate::fs::developer_dir_sealed())
        .and_then(|d| core::str::from_utf8(&d).ok().and_then(|s| s.trim().parse().ok()))
        .unwrap_or(2222);
    // the listener is not root (SECURITY-AUDIT V-15, SA-5): it runs as the owner of the developer folder
    // (850), with Rights::DEVELOPER inside the id window below; open only for sockets of that user: a program
    // of another user cannot take the port, and with the listener gone the port stays closed
    const LAUSCHER: u32 = crate::fs::DEVELOPER_OWNER;
    let _ = crate::firewall::befehl(&alloc::format!("offen {port} nutzer {LAUSCHER}"));
    let envp: alloc::vec::Vec<String> = ["PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin", "HOME=/data/ultar/entwickler", "USER=sshd", "TERM=linux", "LANG=C.UTF-8", "ULTAR_KERN=1"]
        .iter()
        .map(|s| String::from(*s))
        .collect();
    // the id window (cred.rs IdWindow, SECURITY-AUDIT V-15): set_id, kill_any and the owner changes of file_admin
    // reach only the owner of the developer folder (850, the listener itself) and the session user (851) – never
    // root, another service, a person or an app
    const FENSTER: (u32, u32) = (850, 851);
    // the session home: made here, for the listener's FILE_ADMIN is bounded by the window (IdWindow::files,
    // SECURITY-AUDIT V-15) and no longer writes into root's /data/ultar
    const HEIM: &str = "/data/ultar/entwickler-heim";
    if crate::fs::stat(HEIM).is_none() && crate::fs::mkdir(HEIM) {
        crate::perm::store(HEIM, crate::perm::Attr { mode: crate::perm::S_IFDIR | 0o700, uid: FENSTER.1, gid: FENSTER.1 });
    }
    match crate::proc::spawn_hintergrund_als(prog, alloc::vec![String::from("ultar-sshd")], envp, crate::isolation::rights::Rights::DEVELOPER, Some(FENSTER), LAUSCHER) {
        Ok(pid) => {
            SSH_PID.store(pid, core::sync::atomic::Ordering::Relaxed);
            SSH_SEIT.store(arch::uptime_ms(), core::sync::atomic::Ordering::Relaxed);
            kprintln!("{}", crate::msg::ssh_open(port, pid, LAUSCHER, FENSTER));
        }
        Err(e) => kprintln!("[entwickler] SSH-Zugang startet nicht: {e}"),
    }
}

/// So oft hintereinander startet der Kern eine beendete Sitzung neu.
const NEUSTARTS: u32 = 3;
/// Lief die Sitzung so lange (ms), zählt ihr Ende wieder als das erste.
const LANGE_GENUG_MS: u64 = 600_000;

/// Die Sitzung des installierten Systems: startet sie und, wenn sie endet (PID 1 abgestürzt), nach einer kurzen Pause
/// neu, höchstens [`NEUSTARTS`] Mal in kurzer Folge. Kehrt zurück, wenn sie fehlt, nicht startet oder zu oft endete;
/// dann folgt `startseite::ende` (docs/archiv/architecture/kern-altlast-3.7.md, S5).
pub fn sitzung() {
    let mut versuche = 0;
    loop {
        let start = arch::uptime_ms();
        // with `/etc/ultar/session` = init the service manager owns the session (services, compositor)
        if !init_starten() && !desktop_starten() {
            return;
        }
        if arch::uptime_ms() - start >= LANGE_GENUG_MS {
            versuche = 0;
        }
        if versuche == NEUSTARTS {
            kprintln!("{}", crate::msg::session_given_up(NEUSTARTS));
            return;
        }
        versuche += 1;
        kprintln!("{}", crate::msg::session_again(versuche, NEUSTARTS));
        crate::console::grafik(true);
        crate::startseite::startbild(100, "p_fertig");
        let weiter = arch::uptime_ms() + 1000 * versuche as u64;
        while arch::uptime_ms() < weiter {
            leerlauf();
            arch::pause();
        }
    }
}

/// Installed system whose system partition asks for the service manager (`/etc/ultar/session` holds the
/// word `init`): start `ultar-init` as PID 1; it starts the services of `/etc/ultar/services` (log, bus,
/// settings, devices, seat, compositor). Returns `false` when the file does not ask for it or the program is
/// missing or does not start (the caller then tries `ultar-shell`), and
/// `true` after the service manager and everything it started have ended.
pub fn init_starten() -> bool {
    let Some(wish) = crate::fs::read_all("/etc/ultar/session") else { return false };
    if String::from_utf8_lossy(&wish).trim() != "init" {
        return false;
    }
    let Some(path) = ["/sbin/ultar-init", "/usr/bin/ultar-init"].iter().find(|p| matches!(crate::fs::stat(p), Some((0, _)))) else {
        kprintln!("[oberflaeche] session=init, but ultar-init is missing");
        return false;
    };
    let code = crate::sprache::code();
    let envp: alloc::vec::Vec<String> = [
        String::from("PATH=/usr/sbin:/usr/bin:/sbin:/bin"),
        String::from("HOME=/root"),
        String::from("TERM=linux"),
        if crate::fs::stat("/etc/ultar/edition").is_some() { String::from("ULTAR_EDITION_VON=datei") } else { alloc::format!("ULTAR_EDITION={}", crate::geraet::art().ausgabe()) },
        String::from("ULTAR_KERN=1"),
        alloc::format!("ULTAR_LANG={code}"),
        alloc::format!("ULTAR_SYSTEMSPRACHE={code}"),
        String::from("LANG=C.UTF-8"),
    ]
    .into_iter()
    .collect();
    kprintln!("[oberflaeche] service manager: {path} ({code})");
    match crate::proc::spawn_init(path, alloc::vec![String::from("ultar-init")], envp) {
        Ok(_) => {
            crate::proc::run_all();
            kprintln!("[oberflaeche] service manager ended");
            true
        }
        Err(e) => {
            kprintln!("[oberflaeche] service manager does not start: {e}");
            false
        }
    }
}

/// Desktop-Oberfläche (ultar-shell im Ultar-Bereich) als Programm starten und warten, bis sie endet.
/// false: nicht vorhanden, nicht startbar oder kein Bildschirm.
pub fn desktop_starten() -> bool {
    let Some(path) = ["/usr/bin/ultar-shell", "/usr/lib/ultar/ultar-shell", "/boot/efi/bin/ultar-shell"].iter().find(|p| matches!(crate::fs::stat(p), Some((0, _)))) else { return false };
    if crate::console::framebuffer().is_none() {
        return false;
    }
    let code = crate::sprache::code();
    let envp: alloc::vec::Vec<String> = [
        String::from("PATH=/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin"),
        String::from("HOME=/root"),
        String::from("USER=root"),
        String::from("TERM=linux"),
        // Ausgabe aus der Geräteart – eine feste Einstellung in /etc/ultar/edition hat Vorrang (liest ultar-edition selbst)
        if crate::fs::stat("/etc/ultar/edition").is_some() { String::from("ULTAR_EDITION_VON=datei") } else { alloc::format!("ULTAR_EDITION={}", crate::geraet::art().ausgabe()) },
        alloc::format!("ULTAR_GERAET={}", crate::geraet::art().name()),
        String::from("ULTAR_KERN=1"),
        alloc::format!("ULTAR_LANG={code}"),
        alloc::format!("ULTAR_SYSTEMSPRACHE={code}"),
        String::from("LANG=C.UTF-8"),
    ]
    .into_iter()
    .collect();
    kprintln!("[oberflaeche] Desktop: {path} ({code})");
    match crate::proc::spawn(path, alloc::vec![String::from("ultar-shell")], envp) {
        Ok(_) => {
            crate::proc::run_all();
            kprintln!("[oberflaeche] Desktop beendet");
            true
        }
        Err(e) => {
            kprintln!("[oberflaeche] Desktop startet nicht: {e}");
            false
        }
    }
}

/// The device `bb:dd.f`, or the first one with the id `vvvv:dddd`.
pub(crate) fn geraet_adresse(text: &str) -> Option<(u8, u8, u8)> {
    let (a, rest) = text.split_once(':')?;
    if let Some((dev, func)) = rest.split_once('.') {
        return Some((u8::from_str_radix(a, 16).ok()?, u8::from_str_radix(dev, 16).ok()?, func.parse::<u8>().ok()?));
    }
    let (v, d) = (u16::from_str_radix(a, 16).ok()?, u16::from_str_radix(rest, 16).ok()?);
    crate::driver::DEVICES.lock().iter().find(|b| !b.gone && b.dev.vendor == v && b.dev.device == d).map(|b| (b.dev.bus, b.dev.dev, b.dev.func))
}

/// `iommu stopp <bb:dd.f|vvvv:dddd> [sturm|fest]`: stops the DMA of a device as the kernel does after a fault
/// storm or an unconfirmed invalidation (a check of the paths that follow, not a repair).
pub(crate) fn iommu_stopp(bdf: &str, why: &str) {
    let (Some((bus, dev, func)), Some(why)) = (geraet_adresse(bdf), match why {
        "sturm" => Some(crate::iommu::Why::Storm),
        "fest" => Some(crate::iommu::Why::Unconfirmed),
        _ => None,
    }) else {
        return kprintln!("iommu stopp <bb:dd.f|vvvv:dddd> [sturm|fest]");
    };
    crate::iommu::stop_device(crate::iommu::DmaDev::at(bus, dev, func), why);
}

pub fn info() {
    let mut nb = [0u8; 48];
    let (total, heap, used, regions) = mem::stats();
    kprintln!(concat!("Ultar-Kern {} · ", ultar_brand::vendor!(), " · ", ultar_brand::developer!()), env!("CARGO_PKG_VERSION"));
    kprintln!("Prozessor: {} ({} MHz)", arch::cpu_name(&mut nb), arch::tsc_khz() / 1000);
    kprintln!("Speicher frei: {} MB in {regions} Bereichen, Kern-Heap {} MB ({} KB belegt)", total >> 20, heap >> 20, used >> 10);
    let (on, all) = crate::apic::cpu_count();
    kprintln!("Prozessorkerne: {on} von {all} aktiv");
    kprintln!("Laufzeit: {} ms", arch::uptime_ms());
    if crate::paging::win_window() {
        kprintln!("{}", crate::msg::WINDOW_OPEN);
    } else {
        kprintln!("{}", crate::msg::WINDOW_CLOSED);
    }
    kprintln!("{}", crate::msg::big_window(crate::paging::big_window(), crate::paging::low_piece_mb()));
}

pub fn dhcp() {
    if NET.lock().is_empty() {
        return kprintln!("{}", crate::msg::NO_NIC);
    }
    match crate::net::dhcp_all() {
        Some((n, c)) => {
            let name = NET.lock().get(n).map(|d| d.name()).unwrap_or_else(|| alloc::format!("eth{n}"));
            kprintln!("[netz] DHCP: {name} IP {} Router {} DNS {}", ip(c.ip), ip(c.gw), ip(c.dns));
            // Namensauflösung für Programme (glibc liest /etc/resolv.conf)
            crate::fs::write_file("/etc/resolv.conf", alloc::format!("nameserver {}\n", ip(c.dns)).into_bytes());
            // Zustand für die Oberfläche (wie ultar-net unter Linux: /run/ultar/net/<schnittstelle>)
            crate::fs::write_file("/run/ultar/net/eth0", alloc::format!("state=verbunden\nkind=eth\nip={}\ngw={}\ndns={}\n", ip(c.ip), ip(c.gw), ip(c.dns)).into_bytes());
        }
        None => kprintln!("[netz] DHCP: keine Antwort"),
    }
}

pub(crate) fn ip(a: [u8; 4]) -> String {
    alloc::format!("{}.{}.{}.{}", a[0], a[1], a[2], a[3])
}

/// GPT lesen und Partitionen mit Namen anzeigen (findet z. B. ULTAR-EFI, ultar-compat, ultar-data)
pub fn partitions(n: usize) {
    let mut bl = BLOCK.lock();
    let Some(d) = bl.get_mut(n) else { return kprintln!("keine Platte {n}") };
    let ss = d.sector_size();
    let mut h = vec![0u8; ss];
    if d.read(1, &mut h).is_err() || &h[0..8] != b"EFI PART" {
        return kprintln!("{}: keine GPT-Partitionstabelle", d.name());
    }
    let lba = crate::le::u64_at(&h, 72).unwrap_or(0);
    let count = crate::le::u32_at(&h, 80).unwrap_or(0).min(128) as usize;
    let esz = crate::le::u32_at(&h, 84).unwrap_or(0) as usize;
    if !crate::fs::gpt_entry_size_ok(esz) {
        // an entry size no GPT can have: treated as no table
        return kprintln!("{}: keine GPT-Partitionstabelle", d.name());
    }
    let mut t = vec![0u8; (count * esz).div_ceil(ss) * ss];
    if let Err(e) = d.read(lba, &mut t) {
        return kprintln!("Fehler: {e}");
    }
    kprintln!("{}: GPT", d.name());
    for (i, e) in t.chunks_exact(esz).take(count).enumerate() {
        if e[..16].iter().all(|&x| x == 0) {
            continue;
        }
        let first = crate::le::u64_at(e, 32).unwrap_or(0);
        let last = crate::le::u64_at(e, 40).unwrap_or(0);
        let name: String = char::decode_utf16(e[56..128].chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&u| u != 0)).map(|r| r.unwrap_or('?')).collect();
        kprintln!("  {}  {:<16} {} MB", i + 1, name, ((last - first + 1) * ss as u64) >> 20);
    }
}
