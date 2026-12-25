//! Grenzen je Prozess (`getrlimit`, `setrlimit`, `prlimit64`), Linux-kompatibel: je Grenze ein weicher
//! und ein harter Wert, vererbt über `fork`, behalten über `execve`. Senken darf jeder, den harten Wert
//! anheben nur, wer das Recht `MANAGE_GROUPS` hat (wie `CAP_SYS_RESOURCE`).
//!
//! Durchgesetzt werden: `RLIMIT_NOFILE` (neue Deskriptoren, `EMFILE`), `RLIMIT_AS` (`mmap`, `brk`,
//! `mremap`, `ENOMEM`), `RLIMIT_NPROC` (`fork`/`clone`, `EAGAIN`; uid 0 und `MANAGE_GROUPS`
//! ausgenommen wie bei Linux), `RLIMIT_CPU` (`SIGXCPU` je Sekunde über dem weichen, `SIGKILL` am
//! harten Wert), `RLIMIT_FSIZE` (Schreiben in Dateien, auch in `memfd`: gekürzt, darüber `EFBIG` + `SIGXFSZ`),
//! `RLIMIT_STACK` (Wachstum des Hauptstapels, höchstens [`crate::proc::STACK_MAX`]), seit SEC-7 auch
//! `RLIMIT_FSIZE` bei `ftruncate`/`fallocate` (`EFBIG` + `SIGXFSZ`), `RLIMIT_NICE` (`setpriority`
//! senken, `EACCES`) und `RLIMIT_RTPRIO` (Echtzeit-Klassen, `EPERM`) – die reinen Regeln in
//! [`regel`]. Die übrigen werden gespeichert und gemeldet, aber nicht erzwungen
//! (`docs/OFFEN-PLAN.md` 7.15).

pub mod regel;

use crate::isolation::rights::Rights;
use crate::proc::{State, PROCS};

pub const CPU: usize = 0;
pub const FSIZE: usize = 1;
pub const DATA: usize = 2;
pub const STACK: usize = 3;
pub const NICE: usize = 13;
pub const RTPRIO: usize = 14;
pub const NPROC: usize = 6;
pub const NOFILE: usize = 7;
pub const AS: usize = 9;
/// Zahl der Grenzen (Linux `RLIM_NLIMITS`).
pub const ANZAHL: usize = 16;
/// weicher Wert von `RLIMIT_NOFILE` am Start (Linux `INR_OPEN_CUR`)
pub const WEICH_NOFILE: u64 = 1024;
/// unbegrenzt (`RLIM_INFINITY`)
pub const INF: u64 = u64::MAX;

const EPERM: i64 = 1;
const ESRCH: i64 = 3;
const EAGAIN: i64 = 11;
const EFAULT: i64 = 14;
const EINVAL: i64 = 22;

/// Die Grenzen einer Fadengruppe: (weich, hart) je Grenze; dazu, bis zu welcher Sekunde
/// Rechenzeit `SIGXCPU` schon geschickt wurde.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grenzen {
    pub werte: [(u64, u64); ANZAHL],
    pub xcpu_bis: u64,
}

impl Default for Grenzen {
    /// Voreinstellung wie Linux für `init`; `RLIMIT_NOFILE` weich 1024 wie Linux, hart
    /// [`crate::proc::MAX_FDS`] (so viele erlaubte der Kern schon bisher): wer mehr braucht, hebt den
    /// weichen Wert selbst bis zum harten (der Bus, Wine). Ein weicher Wert von 65536 kostete jeden
    /// Dienst beim Start 65 533 `fcntl` – `ultar-service` schließt geerbte Deskriptoren bis zum
    /// weichen Wert (unter QEMU ohne KVM mehrere Sekunden je Dienst, `ready_timeout` beim Start).
    fn default() -> Self {
        let mut w = [(INF, INF); ANZAHL];
        w[STACK] = (crate::proc::STACK_MAX, INF);
        w[4] = (0, INF); // CORE
        w[NOFILE] = (WEICH_NOFILE, crate::proc::MAX_FDS as u64);
        w[8] = (8 << 20, 8 << 20); // MEMLOCK
        w[12] = (819_200, 819_200); // MSGQUEUE
        w[NICE] = (0, 0);
        w[RTPRIO] = (0, 0);
        Grenzen { werte: w, xcpu_bis: 0 }
    }
}

impl Grenzen {
    /// weicher Wert der Grenze `r`
    pub fn weich(&self, r: usize) -> u64 {
        self.werte[r].0
    }
    /// Kopie für ein Kind (`fork`): dieselben Werte, eigene Rechenzeit
    pub fn fuer_kind(&self) -> Grenzen {
        Grenzen { werte: self.werte, xcpu_bis: 0 }
    }
}

/// Darf `neu` an die Stelle von `alt` (Grenze `r`)? `darf_heben`: der Aufrufer hat `MANAGE_GROUPS`.
pub fn pruefen(r: usize, alt: (u64, u64), neu: (u64, u64), darf_heben: bool) -> Result<(), i64> {
    if neu.0 > neu.1 {
        return Err(-EINVAL);
    }
    if neu.1 > alt.1 && !darf_heben {
        return Err(-EPERM);
    }
    // wie Linux `nr_open`: mehr Deskriptoren, als die Tabelle fasst, gibt es nicht
    if r == NOFILE && neu.1 > crate::proc::MAX_FDS as u64 {
        return Err(-EPERM);
    }
    Ok(())
}

/// `prlimit64(pid, r, neu, alt)`; `getrlimit`/`setrlimit` sind die Fälle mit `pid` 0.
pub fn sys_prlimit(pid: u64, r: u64, neu: u64, alt: u64) -> i64 {
    if r >= ANZAHL as u64 {
        return -EINVAL;
    }
    let r = r as usize;
    let neu = if neu != 0 {
        let Some(b) = crate::syscall::get(neu, 16) else { return -EFAULT };
        // two little-endian words (rlim_cur, rlim_max); `get` gave exactly 16 bytes
        let wort = |i: usize| {
            let mut w = [0u8; 8];
            w.copy_from_slice(&b[i..i + 8]);
            u64::from_le_bytes(w)
        };
        Some((wort(0), wort(8)))
    } else {
        None
    };
    let vorher = {
        let mut ps = PROCS.lock();
        let me = crate::proc::current();
        let Some(si) = ps.iter().position(|p| p.pid == me) else { return -ESRCH };
        let ich = ps[si].g.iso.outward_cred();
        let darf = ps[si].g.iso.rights.has(Rights::MANAGE_GROUPS);
        let ti = if pid == 0 {
            si
        } else {
            // die Nummer gilt im Namensraum des Aufrufers
            let Some(g) = ps[si].link.ns().global(pid) else { return -ESRCH };
            let Some(ti) = ps.iter().position(|p| p.pid == g && !matches!(p.state, State::Zombie(_) | State::Dead)) else { return -ESRCH };
            ti
        };
        // ein fremder Prozess: nur mit denselben Kennungen (wie Linux) oder mit MANAGE_GROUPS
        // (das Recht reicht mit einem Fenster, das alle Rechte begrenzt, nur an dessen Kennungen; V-06)
        let t = ps[ti].g.iso.cred;
        if ps[ti].tgid != ps[si].tgid && !(darf && crate::cred::reaches(ps[si].g.iso.ids.as_ref(), &t.uid)) {
            let ruid = ich.uid[0];
            let rgid = ich.gid[0];
            if t.uid.iter().any(|&u| u != ruid) || t.gid.iter().any(|&g| g != rgid) {
                return -EPERM;
            }
        }
        let vorher = ps[ti].g.rlim.werte[r];
        if let Some(n) = neu {
            if let Err(e) = pruefen(r, vorher, n, darf) {
                return e;
            }
            ps[ti].g.rlim.werte[r] = n;
        }
        vorher
    };
    if alt != 0 {
        let mut b = [0u8; 16];
        b[0..8].copy_from_slice(&vorher.0.to_le_bytes());
        b[8..16].copy_from_slice(&vorher.1.to_le_bytes());
        if !crate::syscall::put(alt, &b) {
            return -EFAULT;
        }
    }
    0
}

/// `RLIMIT_NPROC` vor `fork`/`clone`: `Some(-EAGAIN)`, wenn der reale Benutzer des Aufrufers schon so
/// viele Fäden hat. uid 0 und `MANAGE_GROUPS` sind ausgenommen (Linux: `INIT_USER`, `CAP_SYS_RESOURCE`).
pub fn nproc_voll() -> Option<i64> {
    let ps = PROCS.lock();
    let me = crate::proc::current();
    let p = ps.iter().find(|p| p.pid == me)?;
    let grenze = p.g.rlim.weich(NPROC);
    let uid = p.g.iso.cred.uid[0];
    // root of a cell is not exempt (SA-3b N-10)
    if grenze == INF || uid == 0 && p.g.iso.outward_cred().uid[0] == 0 || p.g.iso.rights.has(Rights::MANAGE_GROUPS) {
        return None;
    }
    let n = ps.iter().filter(|q| q.g.iso.cred.uid[0] == uid && q.state != State::Dead).count() as u64;
    (n >= grenze).then_some(-EAGAIN)
}

/// `RLIMIT_AS`: darf der Adressraum von `p` um `mehr` Bytes wachsen? (Die Summe wird nur gebildet,
/// wenn eine Grenze gesetzt ist.)
pub fn as_erlaubt(p: &crate::proc::Proc, mehr: u64) -> bool {
    let grenze = p.g.rlim.weich(AS);
    if grenze == INF || mehr == 0 {
        return true;
    }
    let Some(sp) = p.g.space.as_ref() else { return true };
    // (no memory for the list of ranges: there is none for a larger address space either)
    let Some(bereiche) = sp.ranges() else { return false };
    let jetzt: u64 = bereiche.iter().map(|r| r.1 - r.0).sum();
    jetzt.saturating_add(mehr) <= grenze
}

/// `RLIMIT_CPU` nach dem Verbuchen eines Takts: Signal für die Gruppe von `p`, falls fällig.
pub fn cpu_pruefen(p: &mut crate::proc::Proc) {
    let (weich, hart) = p.g.rlim.werte[CPU];
    if weich == INF && hart == INF {
        return;
    }
    let sek = crate::acct::ns(p.g.acct.0.run) / 1_000_000_000;
    if sek >= hart {
        p.pending |= 1 << (9 - 1); // SIGKILL
    } else if sek >= weich && sek >= p.g.rlim.xcpu_bis {
        p.g.rlim.xcpu_bis = sek + 1;
        p.pending |= 1 << (24 - 1); // SIGXCPU
    }
}

/// `RLIMIT_FSIZE` beim Ändern der Länge einer Datei des Aufrufers von `jetzt` auf `neu`
/// ([`regel::laenge_erlaubt`]): `Err(-EFBIG)` und `SIGXFSZ` an den Aufrufer, wenn sie darüber wüchse.
pub fn fsize_laenge(jetzt: u64, neu: u64) -> Result<(), i64> {
    let ok = crate::syscall::with(|p| {
        let ok = regel::laenge_erlaubt(p.g.rlim.weich(FSIZE), jetzt, neu);
        if !ok {
            p.pending |= 1 << (25 - 1); // SIGXFSZ
        }
        ok
    })
    .unwrap_or(true);
    if ok {
        Ok(())
    } else {
        Err(-27) // EFBIG
    }
}

/// `RLIMIT_FSIZE` beim Schreiben von `n` Bytes ab `start` durch den Aufrufer
/// ([`regel::schreiben_kuerzen`]): wie viele davon gehen; an der Grenze `Err(-EFBIG)` und `SIGXFSZ`.
pub fn fsize_schreiben(start: u64, n: usize) -> Result<usize, i64> {
    let geht = crate::syscall::with(|p| {
        let geht = regel::schreiben_kuerzen(p.g.rlim.weich(FSIZE), start, n);
        if geht.is_none() {
            p.pending |= 1 << (25 - 1); // SIGXFSZ
        }
        geht
    });
    geht.unwrap_or(Some(n)).ok_or(-27) // EFBIG
}

/// Größter Hauptstapel nach `RLIMIT_STACK` (nie über den beim `execve` freigehaltenen Raum hinaus,
/// `Places::stack_room`).
pub fn stapel(p: &crate::proc::Proc) -> u64 {
    p.g.rlim.weich(STACK).clamp(128 << 10, p.g.vm.stack_room.max(128 << 10))
}
