//! Prüfung der Argumente unter dem Profil `app` (OFFEN-PLAN 7.13 (3)): das Bitfeld erlaubt oder verbietet
//! nur Nummern; einige erlaubte Aufrufe haben Argumente, die eine App nie braucht und die mehr Fläche
//! öffnen. Unter `app` verweigert der Kern (`EPERM`):
//!
//! * `clone` mit einem Namensraum-Flag (`CLONE_NEWNS`, `NEWUTS`, `NEWIPC`, `NEWUSER`, `NEWPID`, `NEWNET`,
//!   `NEWCGROUP`, `NEWTIME`) – `unshare` und `setns` sind ohnehin verboten; `clone3` beantwortet der
//!   Kern mit `ENOSYS` (die C-Bibliothek nimmt dann `clone`);
//! * `ioctl` `TIOCSTI` (Zeichen in die Eingabe eines Terminals schieben) und `TIOCLINUX`;
//! * `socket`/`socketpair` außer `AF_UNIX`, `AF_INET`, `AF_INET6` und Netlink nur `NETLINK_ROUTE`
//!   (kein `NETLINK_GENERIC` = WLAN-Steuerung, kein `NETLINK_KOBJECT_UEVENT`, kein `AF_PACKET`);
//! * `prctl` mit den Ultar-Optionen, die Fenster für Kennungen oder Geräte setzen oder die
//!   Schutz-Proben des Kerns auslösen, und `PR_SET_MM`.
//!
//! Die Regeln hängen nicht am Bitfeld: jede Zelle schaltet sie nach dem Profil `app` ein
//! ([`crate::PR_ULTAR_SYSCALLS_ARGS`]; App-Zellen und Zellen der Verbund-Aufträge im Starter, Zellen fremder
//! Pakete in `ultar-foreign`), vererbt sie an jedes Kind und verliert sie nie. Dienste mit
//! `syscalls = "app"` bekommen sie nicht (`devd`, `seat`, `compositor` lesen Geräte-Ereignisse über
//! Netlink). Rein und auf dem Wirt getestet; der Kern fragt [`erlaubt`] vor der Verteilung
//! (`syscall::dispatch`).

/// Die Aufrufe mit Argumentprüfung.
pub const GEPRUEFT: [u64; 5] = [16, 41, 53, 56, 157];

/// Namensraum-Flags von `clone`.
pub const CLONE_NAMENSRAEUME: u64 = 0x0002_0000 // CLONE_NEWNS
    | 0x0400_0000 // CLONE_NEWUTS
    | 0x0800_0000 // CLONE_NEWIPC
    | 0x1000_0000 // CLONE_NEWUSER
    | 0x2000_0000 // CLONE_NEWPID
    | 0x4000_0000 // CLONE_NEWNET
    | 0x0200_0000 // CLONE_NEWCGROUP
    | 0x80; // CLONE_NEWTIME

/// Verbotene `ioctl`-Befehle.
pub const IOCTL_VERBOTEN: [u64; 2] = [
    0x5412, // TIOCSTI
    0x541C, // TIOCLINUX
];

/// Verbotene `prctl`-Optionen.
pub const PRCTL_VERBOTEN: [u64; 8] = [
    35,          // PR_SET_MM
    0x554c_5208, // PR_ULTAR_ID_WINDOW
    0x554c_520a, // PR_ULTAR_DEVICE_WINDOW
    0x554c_520c, // PR_ULTAR_ID_WINDOW_CELL_ROOT
    0x554c_520e, // PR_ULTAR_ID_WINDOW_FILES
    0x554c_5213, // PR_ULTAR_CELL_SIGNALS
    0x554c_5220, // PR_ULTAR_PROBE_SMAP
    0x554c_5221, // PR_ULTAR_PROBE_SMEP
];

const AF_UNIX: u64 = 1;
const AF_INET: u64 = 2;
const AF_INET6: u64 = 10;
const AF_NETLINK: u64 = 16;
const NETLINK_ROUTE: u64 = 0;

/// Darf ein Faden unter den Argumentregeln von `app` den Aufruf `nr` mit den Argumenten `a` machen?
/// Jede andere Nummer als [`GEPRUEFT`]: ja (über sie entscheidet das Bitfeld).
pub fn erlaubt(nr: u64, a: &[u64; 6]) -> bool {
    match nr {
        16 => !IOCTL_VERBOTEN.contains(&(a[1] & 0xffff_ffff)),
        41 | 53 => match a[0] {
            AF_UNIX | AF_INET | AF_INET6 => true,
            AF_NETLINK => nr == 41 && a[2] == NETLINK_ROUTE,
            _ => false,
        },
        56 => a[0] & CLONE_NAMENSRAEUME == 0,
        157 => !PRCTL_VERBOTEN.contains(&a[0]),
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(x: &[u64]) -> [u64; 6] {
        let mut r = [0; 6];
        r[..x.len()].copy_from_slice(x);
        r
    }

    #[test]
    fn clone_ohne_namensraeume() {
        // fork (SIGCHLD) und pthread_create (CLONE_VM|FS|FILES|SIGHAND|THREAD|SYSVSEM|SETTLS|…)
        assert!(erlaubt(56, &a(&[17])));
        assert!(erlaubt(56, &a(&[0x3d0f00])));
        for f in [
            0x0002_0000u64,
            0x0400_0000,
            0x0800_0000,
            0x1000_0000,
            0x2000_0000,
            0x4000_0000,
            0x0200_0000,
            0x80,
        ] {
            assert!(!erlaubt(56, &a(&[f | 17])), "{f:#x}");
        }
    }

    #[test]
    fn ioctl_ohne_terminal_einschub() {
        assert!(!erlaubt(16, &a(&[0, 0x5412])));
        assert!(!erlaubt(16, &a(&[0, 0x541C])));
        // obere Bits (Vorzeichen bei 32-Bit-Befehlen) ändern nichts
        assert!(!erlaubt(16, &a(&[0, 0xffff_ffff_0000_5412])));
        for ok in [0x5401u64, 0x5413, 0x541B, 0x8912, 0x4004_6400] {
            assert!(erlaubt(16, &a(&[0, ok])), "{ok:#x}");
        }
    }

    #[test]
    fn sockets_nur_ip_unix_und_route() {
        for (d, p) in [(1u64, 0u64), (2, 0), (2, 6), (10, 0), (16, 0)] {
            assert!(erlaubt(41, &a(&[d, 1, p])), "{d} {p}");
        }
        // Netlink außer Route, AF_PACKET, Bluetooth, AF_ALG, AF_KEY, VSOCK, unbekannt
        for (d, p) in [
            (16u64, 16u64),
            (16, 15),
            (16, 9),
            (17, 0),
            (31, 0),
            (38, 0),
            (15, 0),
            (40, 0),
            (999, 0),
        ] {
            assert!(!erlaubt(41, &a(&[d, 1, p])), "{d} {p}");
        }
        assert!(erlaubt(53, &a(&[1, 1, 0])));
        assert!(!erlaubt(53, &a(&[16, 3, 0])));
        assert!(!erlaubt(53, &a(&[17, 3, 0])));
    }

    #[test]
    fn prctl_ohne_fenster_und_proben() {
        for o in PRCTL_VERBOTEN {
            assert!(!erlaubt(157, &a(&[o])), "{o:#x}");
        }
        // PR_SET_NAME, PR_SET_PDEATHSIG, PR_SET_NO_NEW_PRIVS, PR_SET_SECCOMP, PR_CAPBSET_DROP,
        // Rechte lesen/abgeben, Filter nur enger, Netzsperre, Spekulation
        for o in [
            15u64,
            1,
            38,
            22,
            24,
            0x554c_5200,
            0x554c_5201,
            0x554c_5205,
            0x554c_5206,
            0x554c_5202,
            53,
        ] {
            assert!(erlaubt(157, &a(&[o])), "{o:#x}");
        }
    }

    #[test]
    fn andere_nummern_entscheidet_das_bitfeld() {
        for nr in [0u64, 1, 2, 59, 435, 272] {
            assert!(erlaubt(nr, &a(&[u64::MAX; 6])));
            assert!(!GEPRUEFT.contains(&nr));
        }
    }
}
