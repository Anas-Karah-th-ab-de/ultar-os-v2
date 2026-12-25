//! # ultar-sysfilter – Systemaufruf-Filter des Ultar-Kerns
//!
//! Eine **Erlaubnisliste je Prozess**: ein Bitfeld über die Nummern der Systemaufrufe (x86_64,
//! 0 bis [`NUMMERN`] − 1). Der Kern prüft am Eingang jedes Systemaufrufs, vor der Verteilung, ein
//! einziges Bit ([`Filter::erlaubt`], O(1), ohne Sperre über den Filter selbst); ein verbotener
//! Aufruf endet mit `EPERM`. Regeln:
//!
//! * **Ungefiltert** ist ein Prozess ohne Filter (`None`) – so startet alles, was der Kern startet.
//! * **Vererbt**: ein Kind (Faden oder Prozess) bekommt den Filter seines Erzeugers ([`erben`]);
//!   `execve` behält ihn.
//! * **Nur verkleinerbar**: [`einengen`] nimmt nur eine Teilmenge des bisherigen Filters an, alles
//!   andere ist [`Fehler::Erweitert`] (der Kern antwortet `EPERM`, nichts ändert sich);
//!   [`profil_anwenden`] schneidet den bisherigen Filter mit dem Profil und kann daher nur
//!   verkleinern.
//! * **Unbekannte Nummern sind verboten**: jede Nummer ab [`NUMMERN`] und jede Nummer, die Linux
//!   nicht vergeben hat, ist in keinem Profil erlaubt.
//!
//! Gesetzt wird der Filter über `prctl` mit den Ultar-Optionen [`PR_ULTAR_SYSCALLS_LIMIT`]
//! (Bitfeld von [`BYTES`] Bytes), [`PR_ULTAR_SYSCALLS_PROFILE`] (Profilnummer) und gelesen mit
//! [`PR_ULTAR_SYSCALLS_GET`]. Die Profile stehen in [`Profil`] (`app` für Apps und Dienste, `time`
//! und `mount` für die zwei Dienste, die dazu genau eine Kernaufgabe haben, `cell` für die zwei, die
//! Zellen bauen); Starter
//! (`ultar-launcher`) und Dienstverwalter (`ultar-init`, Feld `syscalls` der Dienstdatei) nennen sie
//! beim Wort.
//!
//! Alles ist rein (keine Ein-/Ausgabe, keine Speicheranforderung, `no_std`) und auf dem Wirt getestet.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod argumente;
pub mod prctl;
mod rechnen;
mod rohr;

pub use rechnen::NUR_RECHNEN;
pub use rohr::ROHR;

/// Anzahl der Nummern, die das Bitfeld abdeckt. Jede höhere Nummer ist unter einem Filter verboten.
pub const NUMMERN: usize = 512;
/// 64-Bit-Wörter des Bitfelds.
pub const WORTE: usize = NUMMERN / 64;
/// Bytes des Bitfelds, wie `prctl` es liest und schreibt (Bit `n % 8` von Byte `n / 8` = Nummer `n`).
pub const BYTES: usize = NUMMERN / 8;

/// `prctl`-Option: den Filter auf das Bitfeld an der Adresse im zweiten Argument verkleinern
/// ([`BYTES`] Bytes). Ein Bitfeld, das eine bisher verbotene Nummer erlaubt, ist `EPERM`.
pub const PR_ULTAR_SYSCALLS_LIMIT: u64 = 0x554c_5205;
/// `prctl`-Option: den Filter mit dem Profil der Nummer im zweiten Argument schneiden
/// ([`Profil::nummer`]); eine unbekannte Nummer ist `EINVAL`.
pub const PR_ULTAR_SYSCALLS_PROFILE: u64 = 0x554c_5206;
/// `prctl`-Option: den Filter lesen. Antwort 0 = ungefiltert, 1 = gefiltert; ist das zweite
/// Argument keine Null, schreibt der Kern dorthin das Bitfeld ([`BYTES`] Bytes; ungefiltert: alle Bits).
pub const PR_ULTAR_SYSCALLS_GET: u64 = 0x554c_5207;

/// `prctl`-Option: die Argumentregeln von `app` ([`argumente`]) für diesen Faden und alle späteren Kinder
/// einschalten (zweites Argument 1; nie wieder aus) oder lesen (zweites Argument 0: Antwort 0 oder 1).
/// Nur Zellen schalten sie ein (Starter, Fremd-Apps): Dienste mit `app` brauchen teils Netlink-Arten,
/// die eine App nicht braucht (`devd`, `seat`, `compositor` lesen Geräte-Ereignisse).
pub const PR_ULTAR_SYSCALLS_ARGS: u64 = 0x554c_520f;

/// Eine Erlaubnisliste: Bit `n` gesetzt = Aufruf `n` erlaubt.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Filter {
    bits: [u64; WORTE],
}

impl Filter {
    /// Nichts erlaubt.
    pub const KEINER: Filter = Filter { bits: [0; WORTE] };
    /// Jede Nummer unter [`NUMMERN`] erlaubt (nur als Ausgangspunkt; ein Prozess ohne Filter hat `None`).
    pub const ALLE: Filter = Filter {
        bits: [u64::MAX; WORTE],
    };

    /// Ob der Aufruf `nr` erlaubt ist. Nummern ab [`NUMMERN`] nie.
    #[inline(always)]
    pub const fn erlaubt(&self, nr: u64) -> bool {
        nr < NUMMERN as u64 && (self.bits[(nr >> 6) as usize] >> (nr & 63)) & 1 == 1
    }

    /// Erlaubt `nr` (Nummern ab [`NUMMERN`] bleiben verboten).
    pub const fn mit(mut self, nr: u64) -> Filter {
        if nr < NUMMERN as u64 {
            self.bits[(nr >> 6) as usize] |= 1 << (nr & 63);
        }
        self
    }

    /// Verbietet `nr`.
    pub const fn ohne(mut self, nr: u64) -> Filter {
        if nr < NUMMERN as u64 {
            self.bits[(nr >> 6) as usize] &= !(1 << (nr & 63));
        }
        self
    }

    /// Erlaubt die Nummern von `von` bis `bis` (beide eingeschlossen).
    pub const fn mit_bereich(mut self, von: u64, bis: u64) -> Filter {
        let mut n = von;
        while n <= bis {
            self = self.mit(n);
            n += 1;
        }
        self
    }

    /// Erlaubt jede Nummer der Liste.
    pub const fn mit_liste(mut self, liste: &[u16]) -> Filter {
        let mut i = 0;
        while i < liste.len() {
            self = self.mit(liste[i] as u64);
            i += 1;
        }
        self
    }

    /// Verbietet jede Nummer der Liste.
    pub const fn ohne_liste(mut self, liste: &[u16]) -> Filter {
        let mut i = 0;
        while i < liste.len() {
            self = self.ohne(liste[i] as u64);
            i += 1;
        }
        self
    }

    /// Was beide erlauben.
    pub const fn schnitt(&self, o: &Filter) -> Filter {
        let mut bits = [0u64; WORTE];
        let mut i = 0;
        while i < WORTE {
            bits[i] = self.bits[i] & o.bits[i];
            i += 1;
        }
        Filter { bits }
    }

    /// Ob dieser Filter nichts erlaubt, was `o` verbietet.
    pub fn teil_von(&self, o: &Filter) -> bool {
        self.bits
            .iter()
            .zip(o.bits.iter())
            .all(|(a, b)| a & !b == 0)
    }

    /// Anzahl der erlaubten Nummern.
    pub fn anzahl(&self) -> u32 {
        self.bits.iter().map(|w| w.count_ones()).sum()
    }

    /// Das Bitfeld als Bytes (Bit `n % 8` von Byte `n / 8` = Nummer `n`).
    pub fn als_bytes(&self) -> [u8; BYTES] {
        let mut b = [0u8; BYTES];
        for (i, w) in self.bits.iter().enumerate() {
            b[i * 8..i * 8 + 8].copy_from_slice(&w.to_le_bytes());
        }
        b
    }

    /// Das Bitfeld aus [`Filter::als_bytes`].
    pub fn aus_bytes(b: &[u8; BYTES]) -> Filter {
        let mut bits = [0u64; WORTE];
        for (i, w) in bits.iter_mut().enumerate() {
            let mut le = [0u8; 8];
            le.copy_from_slice(&b[i * 8..i * 8 + 8]);
            *w = u64::from_le_bytes(le);
        }
        Filter { bits }
    }
}

/// Warum ein Filter nicht gesetzt wurde.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fehler {
    /// Das neue Bitfeld erlaubt eine Nummer, die bisher verboten war (Kern: `EPERM`).
    Erweitert,
}

/// Der Filter eines neuen Kindes (Faden oder Prozess): derselbe wie der des Erzeugers.
pub fn erben(eltern: Option<&Filter>) -> Option<Filter> {
    eltern.copied()
}

/// Der Filter nach `PR_ULTAR_SYSCALLS_LIMIT`: `neu`, wenn es eine Teilmenge des bisherigen ist
/// (ungefiltert: jede Menge ist eine), sonst [`Fehler::Erweitert`].
pub fn einengen(alt: Option<&Filter>, neu: &Filter) -> Result<Filter, Fehler> {
    match alt {
        Some(a) if !neu.teil_von(a) => Err(Fehler::Erweitert),
        _ => Ok(*neu),
    }
}

/// Der Filter nach `PR_ULTAR_SYSCALLS_PROFILE`: das Profil geschnitten mit dem bisherigen Filter.
pub fn profil_anwenden(alt: Option<&Filter>, p: Profil) -> Filter {
    let f = p.filter();
    match alt {
        Some(a) => a.schnitt(&f),
        None => f,
    }
}

/// Die von Linux (x86_64) vergebenen Nummern, bis 6.17: 0–334 und 424–469. Die Lücke 335–423 und
/// alles darüber sind keine Aufrufe.
pub const LINUX: Filter = Filter::KEINER.mit_bereich(0, 334).mit_bereich(424, 469);

/// Was eine App nicht braucht und ihr nie zusteht: Kern, Geräte, Einhängen, Module, fremde
/// Prozesse beobachten, Zeit, Neustart, Schlüsselbund, Namensräume, und tote Altlasten.
pub const APP_VERBOTEN: &[u16] = &[
    101, // ptrace
    103, // syslog
    134, // uselib
    153, // vhangup
    155, // pivot_root
    156, // _sysctl
    159, // adjtimex
    161, // chroot
    163, // acct
    164, // settimeofday
    165, // mount
    166, // umount2
    167, // swapon
    168, // swapoff
    169, // reboot
    170, // sethostname
    171, // setdomainname
    172, // iopl
    173, // ioperm
    174, // create_module
    175, // init_module
    176, // delete_module
    177, // get_kernel_syms
    178, // query_module
    179, // quotactl
    180, // nfsservctl
    181, // getpmsg
    182, // putpmsg
    183, // afs_syscall
    184, // tuxcall
    185, // security
    212, // lookup_dcookie
    227, // clock_settime
    236, // vserver
    246, // kexec_load
    248, // add_key
    249, // request_key
    250, // keyctl
    256, // migrate_pages
    272, // unshare
    279, // move_pages
    298, // perf_event_open
    303, // name_to_handle_at
    304, // open_by_handle_at
    305, // clock_adjtime
    308, // setns
    310, // process_vm_readv
    311, // process_vm_writev
    312, // kcmp
    313, // finit_module
    320, // kexec_file_load
    321, // bpf
    323, // userfaultfd
    425, // io_uring_setup
    426, // io_uring_enter
    427, // io_uring_register
    428, // open_tree
    429, // move_mount
    430, // fsopen
    431, // fsconfig
    432, // fsmount
    433, // fspick
    438, // pidfd_getfd
    440, // process_madvise
    442, // mount_setattr
    443, // quotactl_fd
    467, // open_tree_attr
];

/// Was das Profil [`Profil::Zeit`] über `app` hinaus erlaubt: die Uhr stellen.
pub const ZEIT_DAZU: &[u16] = &[
    227, // clock_settime
];

/// Was das Profil [`Profil::Einhaengen`] über `app` hinaus erlaubt: Datenträger ein- und aushängen.
pub const EINHAENGEN_DAZU: &[u16] = &[
    165, // mount
    166, // umount2
];

/// Was das Profil [`Profil::Zelle`] über `app` hinaus erlaubt: Zellen bauen – eigene Namensräume,
/// eigener Baum der Einhängungen, Wurzel tauschen. Nicht `setns`, `chroot`, die neuen
/// Einhänge-Aufrufe (`open_tree`, `move_mount`, `fsopen` …) oder die Uhr: Starter und Fremd-Apps
/// brauchen sie nicht (`ultar_sys::cell`).
pub const ZELLE_DAZU: &[u16] = &[
    155, // pivot_root
    165, // mount
    166, // umount2
    272, // unshare
];

/// Die benannten Profile. Ein Dienstprofil ist `app` und genau die Aufrufe aus [`APP_VERBOTEN`],
/// die die eine Kernaufgabe des Dienstes braucht – sonst nichts (der Kern prüft dazu das Recht).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Profil {
    /// Standard für App-Zellen und Dienste ohne Kernaufgaben: jeder vergebene Linux-Aufruf außer
    /// [`APP_VERBOTEN`]. `clone3`, `statx`, `rseq` & Co. bleiben erlaubt – die C-Bibliothek nimmt
    /// ihren Rückfallweg nur bei `ENOSYS`, nicht bei `EPERM`.
    App,
    /// `app` und [`ZEIT_DAZU`]: der Netzdienst, der die Uhr aus dem Netz stellt (Kern-Recht `set_time`).
    Zeit,
    /// `app` und [`EINHAENGEN_DAZU`]: der Dienst für Wechseldatenträger (Kern-Recht `mount`).
    Einhaengen,
    /// `app` und [`ZELLE_DAZU`]: die zwei Dienste, die Zellen bauen (`launcher`, `foreign`; Kern-Recht
    /// `mount`). Jede Zelle schneidet ihr eigenes Profil (`app`) dazu und hat danach nur noch das.
    Zelle,
}

impl Profil {
    /// Alle Profile.
    pub const ALLE: [Profil; 4] = [Profil::App, Profil::Zeit, Profil::Einhaengen, Profil::Zelle];

    /// Die Erlaubnisliste des Profils.
    pub const fn filter(self) -> Filter {
        match self {
            Profil::App => APP,
            Profil::Zeit => APP.mit_liste(ZEIT_DAZU),
            Profil::Einhaengen => APP.mit_liste(EINHAENGEN_DAZU),
            Profil::Zelle => APP.mit_liste(ZELLE_DAZU),
        }
    }

    /// Was das Profil über `app` hinaus erlaubt (bei `app` nichts).
    pub const fn dazu(self) -> &'static [u16] {
        match self {
            Profil::App => &[],
            Profil::Zeit => ZEIT_DAZU,
            Profil::Einhaengen => EINHAENGEN_DAZU,
            Profil::Zelle => ZELLE_DAZU,
        }
    }

    /// Nummer für `PR_ULTAR_SYSCALLS_PROFILE`.
    pub const fn nummer(self) -> u64 {
        match self {
            Profil::App => 1,
            Profil::Zeit => 2,
            Profil::Einhaengen => 3,
            Profil::Zelle => 4,
        }
    }

    /// Profil zu einer Nummer.
    pub fn aus_nummer(n: u64) -> Option<Profil> {
        Self::ALLE.into_iter().find(|p| p.nummer() == n)
    }

    /// Wort in Dienstdateien und auf der Befehlszeile des Starters.
    pub const fn wort(self) -> &'static str {
        match self {
            Profil::App => "app",
            Profil::Zeit => "time",
            Profil::Einhaengen => "mount",
            Profil::Zelle => "cell",
        }
    }

    /// Profil zu einem Wort.
    pub fn aus_wort(w: &str) -> Option<Profil> {
        Self::ALLE.into_iter().find(|p| p.wort() == w)
    }
}

const APP: Filter = LINUX.ohne_liste(APP_VERBOTEN);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unbekannte_nummern_verboten() {
        let app = Profil::App.filter();
        for nr in [
            335u64,
            400,
            423,
            470,
            511,
            512,
            513,
            1000,
            u64::MAX,
            0x4000_0000,
        ] {
            assert!(!app.erlaubt(nr), "{nr}");
        }
        assert!(!Filter::ALLE.erlaubt(512));
        assert!(!Filter::ALLE.erlaubt(u64::MAX));
        assert!(!Filter::ALLE.mit(600).erlaubt(600));
    }

    #[test]
    fn app_profil_inhalt() {
        let app = Profil::App.filter();
        for nr in [
            0u64, 1, 2, 3, 9, 15, 39, 56, 57, 59, 60, 157, 202, 231, 257, 318, 332, 334, 435, 439,
            452,
        ] {
            assert!(app.erlaubt(nr), "{nr} muss erlaubt sein");
        }
        for nr in APP_VERBOTEN {
            assert!(!app.erlaubt(*nr as u64), "{nr} muss verboten sein");
        }
        assert_eq!(app.anzahl(), 335 + 46 - APP_VERBOTEN.len() as u32);
        assert!(app.teil_von(&LINUX));
    }

    #[test]
    fn verbotsliste_ohne_doppel_und_im_bereich() {
        for (i, a) in APP_VERBOTEN.iter().enumerate() {
            assert!(LINUX.erlaubt(*a as u64), "{a} ist keine Linux-Nummer");
            assert!(!APP_VERBOTEN[i + 1..].contains(a), "{a} doppelt");
        }
    }

    #[test]
    fn vererbung() {
        assert_eq!(erben(None), None);
        let f = Profil::App.filter();
        let kind = erben(Some(&f));
        assert_eq!(kind, Some(f));
        // Enkel: dasselbe
        assert_eq!(erben(kind.as_ref()), Some(f));
    }

    #[test]
    fn nur_verkleinern() {
        let app = Profil::App.filter();
        // ungefiltert: jede Menge
        assert_eq!(einengen(None, &app), Ok(app));
        // kleiner: ja
        let klein = app.ohne(41).ohne(42);
        assert_eq!(einengen(Some(&app), &klein), Ok(klein));
        // dieselbe Menge: ja (nichts erweitert)
        assert_eq!(einengen(Some(&klein), &klein), Ok(klein));
        // erweitern: nein, auch um ein einziges Bit
        assert_eq!(
            einengen(Some(&klein), &klein.mit(41)),
            Err(Fehler::Erweitert)
        );
        assert_eq!(einengen(Some(&app), &Filter::ALLE), Err(Fehler::Erweitert));
        assert_eq!(
            einengen(Some(&Filter::KEINER), &Filter::KEINER.mit(0)),
            Err(Fehler::Erweitert)
        );
        // ein Profil auf einen engeren Filter: bleibt eng
        assert_eq!(profil_anwenden(Some(&klein), Profil::App), klein);
        assert!(!profil_anwenden(Some(&klein), Profil::App).erlaubt(41));
        // ein Profil auf einen Filter, der Verbotenes nicht enthält: Schnitt
        let nur_lesen = Filter::KEINER.mit(0).mit(165);
        assert_eq!(
            profil_anwenden(Some(&nur_lesen), Profil::App),
            Filter::KEINER.mit(0)
        );
        assert_eq!(profil_anwenden(None, Profil::App), app);
    }

    #[test]
    fn bytes_hin_und_zurueck() {
        let f = Profil::App.filter().ohne(7);
        let b = f.als_bytes();
        assert_eq!(Filter::aus_bytes(&b), f);
        // Bit n % 8 von Byte n / 8
        assert_eq!(b[0] & 1, 1);
        assert_eq!(b[0] >> 7 & 1, 0);
        assert_eq!(b[165 / 8] >> (165 % 8) & 1, 0);
    }

    #[test]
    fn profilnamen() {
        assert_eq!(Profil::aus_wort("app"), Some(Profil::App));
        assert_eq!(Profil::aus_wort("time"), Some(Profil::Zeit));
        assert_eq!(Profil::aus_wort("mount"), Some(Profil::Einhaengen));
        for falsch in ["App", "", "zeit", "Mount", "all", "app "] {
            assert_eq!(Profil::aus_wort(falsch), None, "{falsch}");
        }
        assert_eq!(Profil::aus_nummer(1), Some(Profil::App));
        assert_eq!(Profil::aus_nummer(2), Some(Profil::Zeit));
        assert_eq!(Profil::aus_nummer(3), Some(Profil::Einhaengen));
        assert_eq!(Profil::aus_nummer(0), None);
        assert_eq!(Profil::aus_wort("cell"), Some(Profil::Zelle));
        assert_eq!(Profil::aus_nummer(4), Some(Profil::Zelle));
        assert_eq!(Profil::aus_nummer(5), None);
        // Wort und Nummer je Profil einmal, hin und zurück
        for (i, p) in Profil::ALLE.iter().enumerate() {
            assert_eq!(Profil::aus_wort(p.wort()), Some(*p));
            assert_eq!(Profil::aus_nummer(p.nummer()), Some(*p));
            for q in &Profil::ALLE[i + 1..] {
                assert!(p.wort() != q.wort() && p.nummer() != q.nummer());
            }
        }
    }

    #[test]
    fn dienstprofile_sind_app_und_genau_ihre_kernaufgabe() {
        let app = Profil::App.filter();
        assert!(Profil::App.dazu().is_empty());
        for p in [Profil::Zeit, Profil::Einhaengen, Profil::Zelle] {
            let f = p.filter();
            assert!(f.teil_von(&LINUX), "{p:?}");
            assert!(app.teil_von(&f), "{p:?} enthält app");
            assert!(!p.dazu().is_empty());
            for nr in p.dazu() {
                // nur, was app verbietet – sonst wäre die Ausnahme keine
                assert!(APP_VERBOTEN.contains(nr), "{p:?}: {nr}");
                assert!(f.erlaubt(*nr as u64), "{p:?}: {nr}");
            }
            assert_eq!(f.anzahl(), app.anzahl() + p.dazu().len() as u32, "{p:?}");
            // alles andere aus der Verbotsliste bleibt verboten
            for nr in APP_VERBOTEN.iter().filter(|n| !p.dazu().contains(n)) {
                assert!(!f.erlaubt(*nr as u64), "{p:?}: {nr}");
            }
        }
        // die Uhr: nur clock_settime, nicht settimeofday/adjtimex/clock_adjtime
        let zeit = Profil::Zeit.filter();
        assert!(zeit.erlaubt(227));
        for nr in [164u64, 159, 305, 165, 166] {
            assert!(!zeit.erlaubt(nr), "{nr}");
        }
        // Einhängen: mount und umount2, nichts von Zellen (pivot_root, chroot, unshare, setns) oder der Uhr
        let ein = Profil::Einhaengen.filter();
        assert!(ein.erlaubt(165) && ein.erlaubt(166));
        for nr in [155u64, 161, 272, 308, 227, 428, 429, 430, 432, 442] {
            assert!(!ein.erlaubt(nr), "{nr}");
        }
    }

    #[test]
    fn zellprofil_baut_zellen_und_sonst_nichts() {
        let z = Profil::Zelle.filter();
        for nr in [155u64, 165, 166, 272] {
            assert!(z.erlaubt(nr), "{nr}");
        }
        // kein setns, chroot, keine neuen Einhänge-Aufrufe, keine Uhr, kein ptrace, keine Module
        for nr in [
            308u64, 161, 428, 429, 430, 431, 432, 433, 442, 467, 227, 164, 101, 175, 313, 169,
        ] {
            assert!(!z.erlaubt(nr), "{nr}");
        }
        // eine Zelle unter dem Starter: profil app geschnitten mit cell ist genau app
        assert_eq!(profil_anwenden(Some(&z), Profil::App), Profil::App.filter());
        // und kein Dienstprofil macht sie wieder weiter
        let zelle_app = profil_anwenden(Some(&z), Profil::App);
        assert_eq!(
            profil_anwenden(Some(&zelle_app), Profil::Zelle),
            Profil::App.filter()
        );
    }

    #[test]
    fn ein_dienstprofil_erweitert_keinen_engeren_filter() {
        let app = Profil::App.filter();
        // ein Prozess unter app bekommt durch ein Dienstprofil nichts dazu
        assert_eq!(profil_anwenden(Some(&app), Profil::Zeit), app);
        assert_eq!(profil_anwenden(Some(&app), Profil::Einhaengen), app);
        // zwei Dienstprofile nacheinander: nur, was beide erlauben
        let zeit = profil_anwenden(None, Profil::Zeit);
        assert_eq!(profil_anwenden(Some(&zeit), Profil::Einhaengen), app);
        // eine App-Zelle unter einem Dienst mit Dienstprofil: app
        assert_eq!(profil_anwenden(Some(&zeit), Profil::App), app);
    }
}
