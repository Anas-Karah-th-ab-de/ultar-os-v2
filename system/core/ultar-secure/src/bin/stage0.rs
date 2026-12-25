//! ultar-stage0 — winziger PID 1 für verifizierten Start (dm-verity), dann switch_root in den
//! echten ultar-init. Als /init ins Image legen; echter Init liegt unter /sbin/ultar-init.
//!
//! Ablauf:
//!   1. /proc /sys /dev sicherstellen
//!   2. /ultar/verity.conf und /ultar/verity.sig lesen
//!   3. keine conf  -> Laborbau (`--features lab`): direkt echten Init starten (ungesichert);
//!      ausgelieferter Bau: START VERWEIGERN — fehlende Dateien sind kein Weg am Schutz vorbei
//!   4. Signatur von verity.conf gegen die EINGEBAUTEN Schlüssel prüfen (ultar_secure::signed);
//!      fehlt sie oder passt sie nicht => START VERWEIGERN
//!   5. Fassungsnummer gegen die zuletzt gestartete prüfen (Zähler auf state_dev); kleiner
//!      => START VERWEIGERN
//!   6. veritysetup open; Hash falsch => START VERWEIGERN (Manipulation)
//!   7. Verity-Gerät read-only nach /newroot mounten, Fassung im Zähler festhalten, Mounts
//!      verschieben, switch_root, exec init
//!
//! Der Root-Hash wird erst nach Schritt 4 benutzt und nur aus den geprüften Bytes gelesen.
//! Grenzen (docs/archiv/integration/verity-start.md): stage0 selbst liegt außerhalb des geprüften
//! Bereichs; ohne Secure Boot kann, wer den Flash beschreibt, stage0 mit austauschen. Der Zähler
//! liegt auf der Platte, nicht im TPM.

use nix::mount::{mount, umount, MsFlags};
use nix::unistd::{chdir, chroot, execv};
use std::ffi::CString;
use std::path::Path;
use ultar_secure::counter::{read_bounded, Counter};
use ultar_secure::signed::{self, SignedCfg, LAB_BUILD};
use ultar_secure::verity;

const REAL_INIT: &str = "/sbin/ultar-init";
const NEWROOT: &str = "/newroot";
const CONF_PATH: &str = "/ultar/verity.conf";
const SIG_PATH: &str = "/ultar/verity.sig";
/// Einhängepunkt für state_dev; das Image bringt den leeren Ordner mit (wie /newroot).
const STATE_MNT: &str = "/ultar/state";
const STATE_SUBDIR: &str = "ultar";
const COUNTER_NAME: &str = "verity-rollback";
const DEFAULT_STATE_FS: &str = "ext4";

fn klog(msg: &str) {
    if let Ok(mut f) = std::fs::OpenOptions::new().write(true).open("/dev/kmsg") {
        use std::io::Write;
        let _ = writeln!(f, "ultar-stage0: {msg}");
    }
    eprintln!("ultar-stage0: {msg}");
}

fn ensure_mount(src: &str, tgt: &str, fstype: &str, flags: MsFlags) {
    let _ = std::fs::create_dir_all(tgt);
    let _ = mount(Some(src), tgt, Some(fstype), flags, None::<&str>);
}

fn exec_real_init() -> ! {
    let path = if Path::new(REAL_INIT).exists() {
        REAL_INIT
    } else {
        "/init.real"
    };
    let c = CString::new(path).unwrap();
    let _ = execv(&c, std::slice::from_ref(&c));
    klog("exec echter Init fehlgeschlagen — Notfall-Shell");
    // Letzter Ausweg
    let sh = CString::new("/bin/sh").unwrap();
    let _ = execv(&sh, std::slice::from_ref(&sh));
    loop {
        std::thread::sleep(std::time::Duration::from_secs(3600));
    }
}

/// Meldung, dann anhalten (nicht weiterbooten).
fn halt(msg: &str) -> ! {
    klog(msg);
    loop {
        std::thread::sleep(std::time::Duration::from_secs(3600));
    }
}

/// Bei Manipulation (Signatur, Fassung, Root-Hash): Meldung mit Grund, dann anhalten.
fn halt_tamper(reason: &str) -> ! {
    halt(&format!("SYSTEM VERÄNDERT — Start abgebrochen ({reason})"))
}

/// verity.conf samt Signatur lesen und prüfen. None nur im Laborbau ohne verity.conf.
fn load_signed_cfg() -> Option<SignedCfg> {
    let conf = match read_bounded(Path::new(CONF_PATH), signed::MAX_CONF as u64) {
        Ok(Some(conf)) => conf,
        Ok(None) if LAB_BUILD => return None,
        Ok(None) => {
            halt("START VERWEIGERT — keine verity.conf (nur ein Laborbau startet ungesichert)")
        }
        Err(e) => halt_tamper(&format!("verity.conf nicht lesbar: {e}")),
    };
    let sig = match read_bounded(Path::new(SIG_PATH), signed::MAX_SIG as u64) {
        Ok(sig) => sig,
        Err(e) => halt_tamper(&format!("verity.sig nicht lesbar: {e}")),
    };
    match signed::verify(&conf, sig.as_deref(), &signed::trusted_keys(LAB_BUILD)) {
        Ok(signed) => Some(signed),
        Err(e) => halt_tamper(&e.to_string()),
    }
}

/// Den Zähler der zuletzt gestarteten Fassung auf state_dev bereitstellen. Welcher Bereich das
/// ist, steht in den signierten Daten. None nur im Laborbau ohne state_dev.
fn open_counter(signed: &SignedCfg) -> Option<Counter> {
    let Some(dev) = signed.cfg.state_dev.as_deref() else {
        if LAB_BUILD {
            klog("kein state_dev — Rollback-Schutz aus (Laborbau)");
            return None;
        }
        halt_tamper("signierte verity.conf ohne state_dev");
    };
    let fstype = signed.cfg.state_fs.as_deref().unwrap_or(DEFAULT_STATE_FS);
    let flags = MsFlags::MS_NOSUID | MsFlags::MS_NODEV | MsFlags::MS_NOEXEC;
    let _ = std::fs::create_dir_all(STATE_MNT);
    if let Err(e) = mount(Some(dev), STATE_MNT, Some(fstype), flags, None::<&str>) {
        halt_tamper(&format!("Rollback-Speicher {dev} nicht einzubinden: {e}"));
    }
    Some(Counter::new(
        &Path::new(STATE_MNT).join(STATE_SUBDIR),
        COUNTER_NAME,
    ))
}

/// Eine kleinere Fassung als die zuletzt gestartete startet nicht.
fn refuse_older(counter: &Counter, rollback_index: u64) {
    let floor = match counter.get() {
        Ok(floor) => floor,
        Err(e) => halt_tamper(&format!("Rollback-Stand nicht lesbar: {e:?}")),
    };
    if let Err(e) = signed::check_rollback(rollback_index, floor) {
        halt_tamper(&e.to_string());
    }
}

/// Die geprüfte, eingehängte Fassung als zuletzt gestartete festhalten. Ein Schreibfehler ist
/// kein Zeichen von Manipulation: melden und weiter starten.
fn record_started(counter: Option<Counter>, rollback_index: u64) {
    let Some(counter) = counter else { return };
    if let Err(e) = counter.raise(rollback_index) {
        klog(&format!("Rollback-Stand nicht geschrieben: {e:?}"));
    }
    let _ = umount(STATE_MNT);
}

fn main() {
    ensure_mount("proc", "/proc", "proc", MsFlags::empty());
    ensure_mount("sysfs", "/sys", "sysfs", MsFlags::empty());
    ensure_mount("devtmpfs", "/dev", "devtmpfs", MsFlags::empty());

    let Some(signed) = load_signed_cfg() else {
        klog("keine verity.conf — ungesicherter Start (Laborbau)");
        exec_real_init();
    };
    let counter = open_counter(&signed);
    if let Some(counter) = &counter {
        refuse_older(counter, signed.rollback_index);
    }

    let dev = match verity::open(&signed.cfg, "ultar-root") {
        Ok(d) => d,
        Err(e) => {
            klog(&format!("verity open fehlgeschlagen: {e}"));
            halt_tamper("Verity-Root-Hash passt nicht");
        }
    };

    let _ = std::fs::create_dir_all(NEWROOT);
    if mount(
        Some(dev.as_str()),
        NEWROOT,
        Some("ext4"),
        MsFlags::MS_RDONLY,
        None::<&str>,
    )
    .is_err()
    {
        halt_tamper("Verity-Root mounten fehlgeschlagen");
    }
    record_started(counter, signed.rollback_index);

    // virtuelle Dateisysteme in den neuen Root verschieben
    for (from, to) in [
        ("/proc", "/newroot/proc"),
        ("/sys", "/newroot/sys"),
        ("/dev", "/newroot/dev"),
    ] {
        let _ = std::fs::create_dir_all(to);
        let _ = mount(Some(from), to, None::<&str>, MsFlags::MS_MOVE, None::<&str>);
    }

    // switch_root: nach /newroot wechseln, als / verschieben, chroot, echten Init starten
    if chdir(NEWROOT).is_ok()
        && mount(Some("."), "/", None::<&str>, MsFlags::MS_MOVE, None::<&str>).is_ok()
        && chroot(".").is_ok()
    {
        let _ = chdir("/");
        klog("verifizierter Root aktiv (read-only) — starte echten Init");
        exec_real_init();
    }
    halt_tamper("switch_root fehlgeschlagen");
}
