//! Die `prctl`-Optionen von Linux, die der Ultar-Kern kennt, als reine Zuordnung: Nummer und Argumente →
//! was zu tun ist ([`Linux`]), oder die Fehlernummer (OFFEN-PLAN 7.33 e).
//!
//! **Alles andere ist `EINVAL`** – die Antwort, die ein Linux ohne diese Funktion gibt und auf die Programme
//! eingerichtet sind. Bis zum 23.12.2026 antwortete der Kern auf jede unbekannte Option mit 0: ein Programm
//! hielt eine Schutzmaßnahme für eingeschaltet, die es nicht gibt (`PR_SET_SECCOMP`, `PR_SET_MDWE`,
//! `PR_SET_SECUREBITS`), und beim Lesen (`PR_GET_NAME`) stand im Puffer, was vorher dort lag.
//!
//! Bewusst `EINVAL`, weil der Kern die Sache nicht hat:
//!
//! * `PR_GET_SECCOMP`/`PR_SET_SECCOMP`: keine seccomp-Programme; der Filter des Kerns ist die
//!   Erlaubnisliste dieser Crate (eigene Optionen).
//! * `PR_CAP_AMBIENT`, `PR_GET/SET_SECUREBITS`: Rechte gehen hier immer an das Kind und über `execve`; es
//!   gibt keine zweite Menge, die man leeren könnte. „0“ auf „leere sie“ wäre falsch.
//! * `PR_GET_AUXV`: glibc und Rust nehmen dann die Hilfstabelle vom Stapel.
//! * `PR_SET_VMA` (Namen für Speicherbereiche), `PR_SET_SYSCALL_USER_DISPATCH`, `PR_SET_MM`, `PR_SET_MDWE`,
//!   `PR_SET_PTRACER`, `PR_SET_CHILD_SUBREAPER`, `PR_SET_THP_DISABLE`, `PR_SET_TIMERSLACK` …

/// Fehlernummer „ungültiges Argument“.
const EINVAL: i64 = 22;
/// Höchste Fähigkeit, die Linux kennt (`CAP_CHECKPOINT_RESTORE`): Programme finden das Ende der Liste,
/// indem sie `PR_CAPBSET_READ` bis `EINVAL` fragen.
const CAP_LAST: u64 = 40;
/// Länge eines Namens mit der Null am Ende (`TASK_COMM_LEN`).
pub const NAME: usize = 16;

/// Eine bekannte Option mit geprüften Argumenten. `u64` ist eine Adresse im Programm, wenn nichts anderes
/// dabeisteht.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Linux {
    /// `PR_SET_PDEATHSIG`: Signal (0 bis 64) für diesen Faden, wenn sein Elternprozess endet.
    SetPdeathsig(u8),
    /// `PR_GET_PDEATHSIG`: das Signal als `int` an die Adresse schreiben.
    GetPdeathsig(u64),
    /// `PR_GET_DUMPABLE`: Antwort 0 oder 1.
    GetDumpable,
    /// `PR_SET_DUMPABLE`. Der Kern schreibt keine Speicherabzüge und zeigt niemandem Speicher oder
    /// Dateigriffe eines anderen Programms; er merkt sich nur die Wahl.
    SetDumpable(bool),
    /// `PR_GET_KEEPCAPS`: Antwort 0 oder 1.
    GetKeepcaps,
    /// `PR_SET_KEEPCAPS`: Rechte beim Wechsel der Kennung behalten (tut der Kern immer; gemerkt bis `execve`).
    SetKeepcaps(bool),
    /// `PR_SET_NAME`: Name des Fadens (höchstens 15 Bytes) von der Adresse lesen.
    SetName(u64),
    /// `PR_GET_NAME`: Name des Fadens ([`NAME`] Bytes) an die Adresse schreiben.
    GetName(u64),
    /// `PR_CAPBSET_READ`: ist die Fähigkeit in der Menge? (die Nummer, keine Adresse)
    CapRead(u64),
    /// `PR_CAPBSET_DROP`: Fähigkeit abgeben.
    CapDrop(u64),
    /// `PR_SET_NO_NEW_PRIVS`: gemerkt und vererbt; der Kern gibt bei `execve` nie Rechte dazu.
    SetNoNewPrivs,
    /// `PR_GET_NO_NEW_PRIVS`: Antwort 0 oder 1.
    GetNoNewPrivs,
}

/// Kennt der Kern die Option? (Falsche Argumente einer bekannten sind auch `EINVAL`.)
pub fn bekannt(option: u64) -> bool {
    matches!(
        option & 0xffff_ffff,
        1..=4 | 7 | 8 | 15 | 16 | 23 | 24 | 38 | 39
    )
}

/// Liest die Option `option` mit den Argumenten zwei bis fünf. `Err`: die negative Fehlernummer.
pub fn lesen(option: u64, a: [u64; 4]) -> Result<Linux, i64> {
    let schalter = |v: u64| match v {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(-EINVAL),
    };
    let faehigkeit = |c: u64| if c <= CAP_LAST { Ok(c) } else { Err(-EINVAL) };
    // die Option ist ein `int`
    Ok(match option & 0xffff_ffff {
        1 => Linux::SetPdeathsig(
            u8::try_from(a[0])
                .ok()
                .filter(|s| *s <= 64)
                .ok_or(-EINVAL)?,
        ),
        2 => Linux::GetPdeathsig(a[0]),
        3 => Linux::GetDumpable,
        4 => Linux::SetDumpable(schalter(a[0])?),
        7 => Linux::GetKeepcaps,
        8 => Linux::SetKeepcaps(schalter(a[0])?),
        15 => Linux::SetName(a[0]),
        16 => Linux::GetName(a[0]),
        23 => Linux::CapRead(faehigkeit(a[0])?),
        24 => Linux::CapDrop(faehigkeit(a[0])?),
        // wie Linux: jedes übrige Argument muss 0 sein, ein Zurück gibt es nicht
        38 if a == [1, 0, 0, 0] => Linux::SetNoNewPrivs,
        39 if a == [0; 4] => Linux::GetNoNewPrivs,
        _ => return Err(-EINVAL),
    })
}

/// Was sich ein Faden aus diesen Optionen merkt. Ein Kind erbt alles.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Gemerkt {
    /// Name nach `PR_SET_NAME`, mit Nullen aufgefüllt; `None`: der Name des Programms gilt.
    pub name: Option<[u8; NAME]>,
    /// `PR_SET_NO_NEW_PRIVS`
    pub keine_neuen_rechte: bool,
    /// `PR_SET_KEEPCAPS`
    pub rechte_behalten: bool,
    /// `PR_SET_DUMPABLE`
    pub abzug: bool,
}

impl Default for Gemerkt {
    fn default() -> Self {
        Gemerkt {
            name: None,
            keine_neuen_rechte: false,
            rechte_behalten: false,
            abzug: true,
        }
    }
}

impl Gemerkt {
    /// Nach `execve`: nur „keine neuen Rechte“ bleibt.
    pub fn nach_exec(self) -> Gemerkt {
        Gemerkt {
            keine_neuen_rechte: self.keine_neuen_rechte,
            ..Gemerkt::default()
        }
    }

    /// Merkt sich den Namen: bis zur ersten Null, höchstens 15 Bytes.
    pub fn benennen(&mut self, roh: &[u8]) {
        self.name = Some(auf_laenge(roh));
    }

    /// Der Name, den `PR_GET_NAME` schreibt; `programm`: der Dateiname des Programms.
    pub fn genannt(&self, programm: &str) -> [u8; NAME] {
        self.name.unwrap_or_else(|| auf_laenge(programm.as_bytes()))
    }
}

/// `roh` bis zur ersten Null auf 15 Bytes gekürzt, der Rest Nullen.
fn auf_laenge(roh: &[u8]) -> [u8; NAME] {
    let mut n = [0; NAME];
    for (ziel, b) in n
        .iter_mut()
        .take(NAME - 1)
        .zip(roh.iter().take_while(|b| **b != 0))
    {
        *ziel = *b;
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    const OHNE: [u64; 4] = [0; 4];

    /// Was die volle Engine des Browsers ruft (am 24.12.2026 nachgesehen: WebKit 2.54 `OSAllocatorPOSIX.cpp`,
    /// `VMAllocate.h`; die Aufrufe in JavaScriptCore, GLib, GStreamer und glibc im Maschinencode): was wirken
    /// muss, wird angenommen; die Namen für Speicherbereiche sind ein Wunsch, dessen Antwort WebKit nicht liest.
    #[test]
    fn webkit_bekommt_was_es_braucht() {
        const PR_SET_VMA: u64 = 0x5356_4d41;
        assert_eq!(lesen(15, [1, 0, 0, 0]), Ok(Linux::SetName(1)));
        assert_eq!(lesen(16, [1, 0, 0, 0]), Ok(Linux::GetName(1)));
        assert_eq!(lesen(4, [1, 0, 0, 0]), Ok(Linux::SetDumpable(true)));
        assert_eq!(lesen(PR_SET_VMA, [0, 4096, 4096, 1]), Err(-EINVAL));
    }

    #[test]
    fn unbekanntes_ist_einval() {
        let bekannt = [1, 2, 3, 4, 7, 8, 15, 16, 23, 24, 39];
        for o in 0..4096 {
            assert_eq!(lesen(o, OHNE).is_ok(), bekannt.contains(&o), "Option {o}");
            assert_eq!(
                super::bekannt(o),
                bekannt.contains(&o) || o == 38,
                "Option {o}"
            );
        }
        // PR_SET_SECCOMP (Filter), PR_CAP_AMBIENT, PR_SET_SYSCALL_USER_DISPATCH, PR_SET_MDWE, PR_SET_VMA,
        // PR_SET_PTRACER, PR_GET_AUXV
        for (o, a) in [
            (22, 2),
            (47, 4),
            (59, 1),
            (65, 1),
            (0x5356_4d41, 0),
            (0x5961_6d61, 1),
            (0x4155_5856, 1),
        ] {
            assert_eq!(lesen(o, [a, 0, 0, 0]), Err(-EINVAL), "Option {o:#x}");
        }
    }

    #[test]
    fn argumente_wie_linux() {
        assert_eq!(lesen(1, [9, 0, 0, 0]), Ok(Linux::SetPdeathsig(9)));
        assert_eq!(lesen(1, [65, 0, 0, 0]), Err(-EINVAL));
        assert_eq!(lesen(1, [256 + 9, 0, 0, 0]), Err(-EINVAL));
        assert_eq!(lesen(4, [2, 0, 0, 0]), Err(-EINVAL));
        assert_eq!(lesen(8, [1, 0, 0, 0]), Ok(Linux::SetKeepcaps(true)));
        assert_eq!(lesen(23, [40, 0, 0, 0]), Ok(Linux::CapRead(40)));
        assert_eq!(lesen(23, [41, 0, 0, 0]), Err(-EINVAL));
        assert_eq!(lesen(38, [1, 0, 0, 0]), Ok(Linux::SetNoNewPrivs));
        for a in [[0, 0, 0, 0], [1, 1, 0, 0], [1, 0, 0, 1], [2, 0, 0, 0]] {
            assert_eq!(lesen(38, a), Err(-EINVAL), "{a:?}");
        }
        assert_eq!(lesen(39, [0, 0, 1, 0]), Err(-EINVAL));
        // nur die unteren 32 Bit der Option zählen
        assert_eq!(lesen(1 << 32 | 3, OHNE), Ok(Linux::GetDumpable));
    }

    #[test]
    fn name_und_execve() {
        let mut g = Gemerkt::default();
        assert_eq!(&g.genannt("ein-langer-programmname"), b"ein-langer-prog\0");
        g.benennen(b"Compositor\0Rest");
        assert_eq!(&g.genannt("x"), b"Compositor\0\0\0\0\0\0");
        g.benennen(&[b'a'; 40]);
        assert_eq!(&g.genannt("x"), b"aaaaaaaaaaaaaaa\0");
        g.keine_neuen_rechte = true;
        g.rechte_behalten = true;
        g.abzug = false;
        let n = g.nach_exec();
        assert!(n.keine_neuen_rechte && !n.rechte_behalten && n.abzug && n.name.is_none());
    }
}
