//! Who a developer session is (SECURITY-AUDIT S-03, PRE-PRODUCTION-REMEDIATION-PLAN 5.1).
//!
//! Every program a session starts – shell, command, SFTP server – runs as its own user [`UID`]
//! (`entwickler`, 851 in `rootfs/etc/ultar/ids.toml`) without supplementary groups, without any
//! kernel right ([`RECHTE`]), with `no_new_privs`, and dies with the server. It starts in its own
//! home [`heim`]. The developer folder (`/data/ultar/entwickler`, 850, `0700`) with the key list
//! stays closed to it: a session cannot add a key that outlives it, nor take over a service file
//! of root. `ultar-sshd aus` from a session leaves a request in the home ([`AUS_ANFRAGE`]); the
//! server takes it and switches off. The listening server itself keeps only [`DIENST_RECHTE`].
//! Without root (tests, a development machine) the server cannot switch users: sessions then run as
//! its own user, still confined.

use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use ultar_hal_linux::process::{self, effective_uid};

/// The user of every session (`entwickler`).
pub const UID: u32 = 851;
/// Its group: its own, no other.
pub const GID: u32 = 851;
/// Its name (`USER`, `LOGNAME`).
pub const NAME: &str = "entwickler";
/// The kernel rights of a session: none.
pub const RECHTE: u64 = 0;
/// The kernel rights the listening server keeps, the kernel's `Rights::DEVELOPER`
/// (`kernel/ultar-kern/src/isolation/rights.rs`): `KILL_ANY` (3) ends leftover session processes
/// and wakes the shell for a screenshot, `SET_ID` (8) makes every session [`UID`], `FILE_ADMIN` (9)
/// reaches the folder of [`crate::orte::BESITZER`], the session home and the screen and input
/// devices of the remote control. Every other right is dropped at the start.
pub const DIENST_RECHTE: u64 = 1 << 3 | 1 << 8 | 1 << 9;
/// The session home.
pub const HEIM: &str = "/data/ultar/entwickler-heim";
/// A file in the home: a session asks the server to switch the access off.
pub const AUS_ANFRAGE: &str = "zugang-aus";

/// The user sessions get: [`UID`] when the server is root or the folder's owner
/// ([`crate::orte::BESITZER`], how the kernel starts it since SA-5, SECURITY-AUDIT V-15), otherwise
/// its own (tests, development).
fn als() -> Option<u32> {
    matches!(effective_uid(), 0 | crate::orte::BESITZER).then_some(UID)
}

/// The owner the home must have.
fn heim_besitzer() -> u32 {
    als().unwrap_or_else(effective_uid)
}

/// The session home (`ULTAR_ENTWICKLER_HEIM` replaces it: tests and development).
pub fn heim() -> PathBuf {
    std::env::var_os("ULTAR_ENTWICKLER_HEIM").map_or_else(|| PathBuf::from(HEIM), PathBuf::from)
}

/// Makes the home ready: created when missing (`0700`, handed to the session user). An existing
/// home must be a real folder of that user (a link or another owner is not taken over); then the
/// answer says why, and sessions start in `/`.
pub fn heim_vorbereiten() -> Result<PathBuf, String> {
    let h = heim();
    match std::fs::DirBuilder::new().mode(0o700).create(&h) {
        Ok(()) if als().is_some() => std::os::unix::fs::lchown(&h, Some(UID), Some(GID))
            .map_err(|e| format!("{}: {e}", h.display()))?,
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(format!("{}: {e}", h.display())),
    }
    let m = std::fs::symlink_metadata(&h).map_err(|e| format!("{}: {e}", h.display()))?;
    if !m.file_type().is_dir() || m.uid() != heim_besitzer() {
        return Err(format!(
            "{}: kein Ordner von {} (Besitzer {})",
            h.display(),
            heim_besitzer(),
            m.uid()
        ));
    }
    Ok(h)
}

/// A program of a session: as [`UID`] (when the server is root), without groups and rights, with
/// `no_new_privs`, ending with the server, in `heim`. A failed confinement fails the start.
pub fn befehl(prog: &str, heim: &Path) -> Command {
    let mut c = Command::new(prog);
    c.current_dir(heim)
        .env("HOME", heim)
        .env("USER", NAME)
        .env("LOGNAME", NAME)
        .env("ULTAR_ENTWICKLER", "1");
    if let Some(uid) = als() {
        // `uid` drops every supplementary group of root as well (std: `setgroups(0)` first)
        c.uid(uid).gid(GID);
    }
    process::child_confine(&mut c, als(), RECHTE);
    c
}

/// Ends the program `pid` of a channel with all it started and has not let go
/// ([`process::family_of`]: the process group it leads and its descendants): SIGHUP, then SIGKILL.
/// As root only processes of the session user are signalled. Returns how many there were.
///
/// The server does this because nobody else can: the kernel lets a process signal only itself
/// and its descendants, so a later session cannot end what an earlier one left behind (device
/// report HW-5f70e717 I3: the connection was cut, `dd` went on filling the disk, and `kill` from
/// a new session was refused).
pub fn baum_beenden(pid: i32) -> usize {
    let mut familie = process::family_of(pid);
    if let Some(uid) = als() {
        let eigene = process::processes_of(uid);
        familie.retain(|p| eigene.contains(p));
    }
    for signal in [libc::SIGHUP, libc::SIGKILL] {
        for &p in &familie {
            let _ = process::send_signal(p, signal);
        }
    }
    familie.len()
}

/// Ends every process of the session user (closed access, a new server, the last connection
/// gone): nothing a session started outlives it. Without root there is no own session user and
/// nothing is ended.
pub fn alle_beenden() -> usize {
    let Some(uid) = als() else { return 0 };
    let pids = process::processes_of(uid);
    for &p in &pids {
        let _ = process::send_signal(p, libc::SIGKILL);
    }
    pids.len()
}

/// From a session: asks the server to switch the access off.
pub fn aus_anfragen() -> std::io::Result<()> {
    std::fs::write(heim().join(AUS_ANFRAGE), b"")
}

/// For the server: a session asked to switch off (the request is taken away).
pub fn aus_angefragt(heim: &Path) -> bool {
    std::fs::remove_file(heim.join(AUS_ANFRAGE)).is_ok()
}

/// Keeps only [`DIENST_RECHTE`] for the server; an answer for the log, an error when more is left.
pub fn dienst_rechte() -> Result<String, String> {
    match process::keep_rights(DIENST_RECHTE) {
        Ok(Some(r)) => Ok(format!("Kernrechte {r:05x}")),
        Ok(None) => Ok(String::from("Kern ohne Rechte-Bitsatz")),
        Err(e) => Err(format!("Kernrechte lassen sich nicht abgeben: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dienst_rechte_sind_die_des_kerns() {
        // the kernel starts the server with exactly this set: a change here must change both
        let rechte = include_str!("../../../../kernel/ultar-kern/src/isolation/rights.rs");
        let zeile = rechte
            .lines()
            .find(|z| z.contains("pub const DEVELOPER: Rights"))
            .expect("Rights::DEVELOPER");
        for (name, bit) in [("KILL_ANY", 3), ("SET_ID", 8), ("FILE_ADMIN", 9)] {
            assert!(zeile.contains(&format!("Rights::{name}.0")), "{zeile}");
            assert!(DIENST_RECHTE & 1 << bit != 0, "{name}");
        }
        assert_eq!(
            zeile.matches("Rights::").count(),
            3,
            "three rights, no more: {zeile}"
        );
        assert_eq!(DIENST_RECHTE.count_ones(), 3);
        assert_eq!(RECHTE, 0, "a session holds no kernel right");
    }

    #[test]
    fn sitzungsnutzer_steht_in_der_id_tabelle() {
        let ids = include_str!("../../../../rootfs/etc/ultar/ids.toml");
        assert!(
            ids.lines().any(|z| z.trim() == format!("{NAME} = {UID}")),
            "ids.toml: {NAME} = {UID}"
        );
        assert_ne!(
            UID,
            crate::orte::BESITZER,
            "sessions are not the folder's owner"
        );
    }

    #[test]
    fn heim_und_aus_anfrage() {
        let t = std::env::temp_dir().join(format!("ussh-heim-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&t);
        std::env::set_var("ULTAR_ENTWICKLER_HEIM", &t);
        let h = heim_vorbereiten().unwrap();
        assert_eq!(h, t);
        let m = std::fs::metadata(&h).unwrap();
        assert_eq!(m.mode() & 0o777, 0o700);
        assert!(!aus_angefragt(&h));
        aus_anfragen().unwrap();
        assert!(aus_angefragt(&h), "the request is seen");
        assert!(!aus_angefragt(&h), "and taken away");
        // a link at the home's place is not taken over
        std::fs::remove_dir_all(&t).unwrap();
        std::os::unix::fs::symlink(std::env::temp_dir(), &t).unwrap();
        assert!(heim_vorbereiten().is_err());
        std::fs::remove_file(&t).unwrap();
        std::env::remove_var("ULTAR_ENTWICKLER_HEIM");
    }

    #[test]
    fn baum_beenden_trifft_auch_was_das_programm_gestartet_hat() {
        // ein Befehl mit einer Kette und einem Auftrag in eigener Sitzung, wie `dd … | tail` am
        // Gerät (als root laufen die Programme als Sitzungsbenutzer, sonst als der Prüfer selbst)
        let t = std::env::temp_dir();
        let mut c = befehl("sh", &t);
        c.args(["-c", "sleep 60 | sleep 60 & setsid sleep 60 & wait"])
            .process_group(0);
        let mut kind = c.spawn().unwrap();
        let pid = kind.id() as i32;
        let mut n = 0;
        for _ in 0..200 {
            n = process::family_of(pid).len();
            if n >= 4 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(n >= 4, "Schale und drei Programme erwartet, {n} gefunden");
        let familie = process::family_of(pid);
        assert_eq!(baum_beenden(pid), familie.len());
        let _ = kind.wait();
        let lebt = |p: &i32| {
            std::fs::read_to_string(format!("/proc/{p}/stat")).is_ok_and(|s| {
                !s.rsplit(')')
                    .next()
                    .unwrap_or("")
                    .trim_start()
                    .starts_with('Z')
            })
        };
        for _ in 0..200 {
            if !familie.iter().any(lebt) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(!familie.iter().any(lebt), "{familie:?}");
    }

    #[test]
    fn befehl_laeuft_eingeschraenkt_im_heim() {
        let t = std::env::temp_dir().join(format!("ussh-befehl-{}", std::process::id()));
        std::fs::create_dir_all(&t).unwrap();
        let mut c = befehl("sh", &t);
        c.args(["-c", "pwd; echo $USER; grep NoNewPrivs /proc/self/status"]);
        let out = c.output().unwrap();
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        assert!(out.status.success(), "{text}");
        let z: Vec<&str> = text.lines().collect();
        assert_eq!(z[0], t.canonicalize().unwrap().to_string_lossy());
        assert_eq!(z[1], NAME);
        assert_eq!(z[2], "NoNewPrivs:\t1");
        // as root the programs of other tests run as the session user beside this one: the
        // sweep is not for a test there (tools/kern-test/ssh-e2e.sh l shows it on the kernel)
        if als().is_none() {
            assert_eq!(alle_beenden(), 0, "not root: nothing is ended");
        }
        let _ = std::fs::remove_dir_all(&t);
    }
}
