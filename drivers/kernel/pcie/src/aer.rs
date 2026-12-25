//! PCI Express errors (Advanced Error Reporting, PCIe 6.x §6.2 and §7.8.4). A function that notices an
//! error writes it down and sends a message to the root port above it; the port notes who sent it. The kernel
//! reads both, says what happened, clears it and decides what to do about the device.
//!
//! Three weights: **corrected** (the hardware repeated the packet: noted, a sign of a bad contact when there
//! are many), **uncorrected** (one transaction was lost: its driver starts the device again) and **fatal**
//! (the link cannot be trusted: it is reset, everything behind it starts again, and what does not come back
//! is let go).

use crate::cap::{Cap, Kind};
use crate::Bdf;

/// Offsets in the AER capability.
pub mod reg {
    /// Uncorrected errors: status (cleared by writing ones), mask, severity (1: fatal).
    pub const UNCOR: u16 = 0x04;
    /// Mask of the uncorrected errors.
    pub const UNCOR_MASK: u16 = 0x08;
    /// Which uncorrected errors are fatal.
    pub const UNCOR_FATAL: u16 = 0x0c;
    /// Corrected errors: status.
    pub const COR: u16 = 0x10;
    /// First words of the packet the first uncorrected error is about.
    pub const HEADER: u16 = 0x1c;
    /// Root port: which messages interrupt.
    pub const ROOT_CMD: u16 = 0x2c;
    /// Root port: what was reported.
    pub const ROOT_STATUS: u16 = 0x30;
    /// Root port: who reported it.
    pub const ROOT_SOURCE: u16 = 0x34;
}

/// Uncorrected error: the device at the far end went away. A port with a slot that allows this masks it.
pub const SURPRISE_DOWN: u32 = 1 << 5;
/// Every message interrupts ([`reg::ROOT_CMD`]).
pub const ROOT_ALL: u32 = 7;

const UNCORRECTED: &[(u8, &str)] = &[
    (4, "verbindungsprotokoll verletzt (DLP)"),
    (5, "geraet unerwartet weg (SDES)"),
    (12, "vergiftete daten (TLP)"),
    (13, "flusssteuerung verletzt (FCP)"),
    (14, "antwort blieb aus (CmpltTO)"),
    (15, "antwort abgebrochen (CmpltAbrt)"),
    (16, "antwort ohne anfrage (UnxCmplt)"),
    (17, "empfaenger uebergelaufen (RxOF)"),
    (18, "paket missgebildet (MalfTLP)"),
    (19, "pruefsumme falsch (ECRC)"),
    (20, "anfrage nicht unterstuetzt (UnsupReq)"),
    (21, "zugriffsregel verletzt (ACSViol)"),
    (22, "fehler im geraet (UncorrIntErr)"),
    (24, "atomarer zugriff gesperrt (AtomicOpBlocked)"),
    (26, "vergiftete daten gesperrt (PoisonTLPBlocked)"),
];

const CORRECTED: &[(u8, &str)] = &[
    (0, "empfangsfehler (RxErr)"),
    (6, "paket beschaedigt (BadTLP)"),
    (7, "quittung beschaedigt (BadDLLP)"),
    (8, "wiederholt bis zum anschlag (Rollover)"),
    (12, "quittung blieb aus (Timeout)"),
    (13, "leichter fehler (NonFatalErr)"),
    (14, "berichtigt im geraet (CorrIntErr)"),
    (15, "kopfspeicher voll (HeaderOF)"),
];

/// How bad an error is.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Class {
    /// The hardware put it right.
    Corrected,
    /// One transaction was lost, the link works.
    Uncorrected,
    /// The link cannot be trusted.
    Fatal,
}

impl Class {
    /// The word in the log and in sysfs.
    pub fn text(self) -> &'static str {
        match self {
            Class::Corrected => "berichtigt",
            Class::Uncorrected => "nicht berichtigt",
            Class::Fatal => "schwer",
        }
    }
}

/// The names of the set bits `status` of a class.
pub fn names(class: Class, status: u32) -> impl Iterator<Item = &'static str> {
    let list = if class == Class::Corrected { CORRECTED } else { UNCORRECTED };
    list.iter().filter(move |(b, _)| status & 1 << b != 0).map(|(_, n)| *n)
}

/// What a root port noted since it was last cleared.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Reported {
    /// The first function that reported a corrected error.
    pub corrected: Option<Bdf>,
    /// The first function that reported an uncorrected one, and whether a fatal one was among them.
    pub uncorrected: Option<(Bdf, bool)>,
    /// More came than the port could note: every function behind it is asked.
    pub more: bool,
}

/// Reads the port's status and source words. A device that is gone reads all ones: nothing.
pub fn reported(status: u32, source: u32) -> Reported {
    if status == u32::MAX {
        return Reported::default();
    }
    Reported {
        corrected: (status & 1 != 0).then(|| Bdf::of_id(source as u16)),
        uncorrected: (status & 1 << 2 != 0).then(|| (Bdf::of_id((source >> 16) as u16), status & 1 << 6 != 0)),
        more: status & (1 << 1 | 1 << 3) != 0,
    }
}

impl Reported {
    /// What of it can be true at the port `p` with the bus numbers `numbers` (its register 0x18). A device names
    /// itself in its messages as it likes, and they pass a port nobody has opened yet: believed, one at an outer port
    /// had the link of the system's disk reset and the disk let go of. A name that is not behind the port counts as
    /// "somebody there": all of them are asked.
    pub fn at(self, p: &Cap, numbers: u32) -> Reported {
        let (sec, sub) = ((numbers >> 8) as u8, (numbers >> 16) as u8);
        let behind = |x: Bdf| match p.kind {
            Kind::Collector => x.bus == p.at.bus,
            _ => x == p.at || sec > p.at.bus && (sec..=sub).contains(&x.bus),
        };
        let corrected = self.corrected.filter(|x| behind(*x));
        let uncorrected = self.uncorrected.filter(|x| behind(x.0));
        let more = self.more || (corrected, uncorrected) != (self.corrected, self.uncorrected);
        Reported { corrected, uncorrected, more }
    }
}

/// The class of the uncorrected errors `status` of a function whose severity register is `fatal`.
pub fn class_of(status: u32, fatal: u32) -> Class {
    if status & fatal != 0 { Class::Fatal } else { Class::Uncorrected }
}

/// What the kernel does about a function with an error.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Act {
    /// Write it down.
    Note,
    /// Its driver starts the device again.
    Restart,
    /// The link above it is reset, then everything behind it starts again.
    ResetLink,
    /// It failed too often: let go of it.
    LetGo,
}

/// Errors of one function so far.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Counts {
    /// Corrected, uncorrected, fatal.
    pub seen: [u64; 3],
    /// Start of the running minute (ms) and corrected errors in it.
    minute: (u64, u32),
    /// Times of the last attempts to help (ms, 0: none).
    helped: [u64; TRIES],
}

/// Attempts to help a function within [`WITHIN_MS`].
pub const TRIES: usize = 3;
/// Ten minutes.
pub const WITHIN_MS: u64 = 600_000;
/// Corrected errors a minute that are written to the log; the others only count.
pub const LOGGED: u32 = 5;

impl Counts {
    /// One error of `class` at `now` (ms): what to do, and whether it goes to the log.
    pub fn error(&mut self, class: Class, now: u64) -> (Act, bool) {
        let now = now.max(1);
        self.seen[class as usize] += 1;
        if class == Class::Corrected {
            if self.minute.0 == 0 || now - self.minute.0 >= 60_000 {
                self.minute = (now, 0);
            }
            self.minute.1 += 1;
            return (Act::Note, self.minute.1 <= LOGGED);
        }
        let Some(free) = self.helped.iter_mut().find(|t| **t == 0 || now - **t >= WITHIN_MS) else {
            return (Act::LetGo, true);
        };
        *free = now;
        (if class == Class::Fatal { Act::ResetLink } else { Act::Restart }, true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_reported_what() {
        // a corrected one from 04:00.0
        assert_eq!(reported(1, 0x0400), Reported { corrected: Some(Bdf::new(4, 0, 0)), ..Default::default() });
        // uncorrected and fatal from 05:03.1, more than one
        let r = reported(1 << 2 | 1 << 3 | 1 << 6, 0x0519 << 16);
        assert_eq!(r, Reported { corrected: None, uncorrected: Some((Bdf::new(5, 3, 1), true)), more: true });
        assert_eq!(reported(0, 0xffff_ffff), Reported::default());
        assert_eq!(reported(u32::MAX, u32::MAX), Reported::default(), "a port that is gone reports nothing");
    }

    #[test]
    fn a_name_that_is_not_behind_the_port_is_not_believed() {
        let port = |kind| Cap { at: Bdf::new(0, 7, 0), off: 0x40, kind, slot: true, message: 0 };
        // a fatal error at a port with the buses 2 to 5
        let fatal = |x: Bdf| reported(1 << 2 | 1 << 6, (x.id() as u32) << 16);
        for (x, real) in [((2, 0, 0), true), ((5, 3, 1), true), ((0, 7, 0), true), ((1, 0, 0), false), ((0, 6, 0), false)] {
            let r = fatal(Bdf::new(x.0, x.1, x.2)).at(&port(Kind::RootPort), 0x0005_0200);
            assert_eq!((r.uncorrected.is_some(), r.more), (real, !real), "{x:?}");
        }
        let r = reported(1, 0x0100).at(&port(Kind::RootPort), 0x0005_0200);
        assert_eq!((r.corrected, r.more), (None, true));
        // a port without buses, and the collector for what sits on the root bus itself
        assert!(fatal(Bdf::new(0, 6, 0)).at(&port(Kind::RootPort), 0).uncorrected.is_none());
        assert!(fatal(Bdf::new(0, 6, 0)).at(&port(Kind::Collector), 0).uncorrected.is_some());
        assert!(fatal(Bdf::new(1, 0, 0)).at(&port(Kind::Collector), 0x0005_0200).uncorrected.is_none());
        assert_eq!(Reported::default().at(&port(Kind::RootPort), 0), Reported::default());
    }

    #[test]
    fn errors_have_names_and_weight() {
        assert_eq!(names(Class::Uncorrected, 1 << 14).collect::<Vec<_>>(), ["antwort blieb aus (CmpltTO)"]);
        assert_eq!(names(Class::Corrected, 1 | 1 << 6).count(), 2);
        assert_eq!(names(Class::Fatal, 1 << 31).count(), 0);
        // the default severity of the specification
        let fatal = 0x0046_2030;
        assert_eq!(class_of(1 << 18, fatal), Class::Fatal);
        assert_eq!(class_of(1 << 14, fatal), Class::Uncorrected);
        assert_eq!(class_of(1 << 14 | 1 << 4, fatal), Class::Fatal);
    }

    #[test]
    fn corrected_errors_are_counted_and_logged_sparsely() {
        let mut c = Counts::default();
        let logged = (0..100).filter(|i| c.error(Class::Corrected, 1000 + i).1).count();
        assert_eq!((logged, c.seen), (LOGGED as usize, [100, 0, 0]));
        assert_eq!(c.error(Class::Corrected, 62_000), (Act::Note, true), "a new minute");
    }

    #[test]
    fn a_device_is_helped_three_times_in_ten_minutes() {
        let mut c = Counts::default();
        assert_eq!(c.error(Class::Uncorrected, 0).0, Act::Restart);
        assert_eq!(c.error(Class::Fatal, 1000).0, Act::ResetLink);
        assert_eq!(c.error(Class::Fatal, 2000).0, Act::ResetLink);
        assert_eq!(c.error(Class::Uncorrected, 3000).0, Act::LetGo);
        assert_eq!(c.error(Class::Uncorrected, WITHIN_MS + 1).0, Act::Restart, "the first is long ago");
        // once a day: always
        let mut c = Counts::default();
        assert!((0..50).all(|d| c.error(Class::Fatal, d * 86_400_000).0 == Act::ResetLink));
    }
}
