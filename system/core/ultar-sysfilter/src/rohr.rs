//! Die kleinste Erlaubnisliste: ein Programm, das nur rechnet.

/// Was einem Programm bleibt, das nur liest, was in seinem Rohr steht, rechnet und die Antwort in ein
/// anderes schreibt (`ultar_sys::pipe`): keine Datei, kein Socket, kein weiterer Prozess, kein Signal, kein
/// `prctl`. Kein Profil einer Dienstdatei, sondern die Menge für ein fremdes Programm, das Text liest,
/// den irgendwer geschrieben hat (die Sprachausgabe, OFFEN-PLAN 1.5). `execve` bleibt, weil der Filter
/// vor dem Start des Programms gesetzt wird; was es damit startet, lebt unter derselben Menge.
pub const ROHR: &[u16] = &[
    0,   // read
    1,   // write
    3,   // close
    5,   // fstat
    8,   // lseek
    9,   // mmap
    10,  // mprotect
    11,  // munmap
    12,  // brk
    13,  // rt_sigaction
    14,  // rt_sigprocmask
    15,  // rt_sigreturn
    19,  // readv
    20,  // writev
    25,  // mremap
    59,  // execve
    60,  // exit
    158, // arch_prctl
    202, // futex
    218, // set_tid_address
    231, // exit_group
    273, // set_robust_list
    318, // getrandom
    334, // rseq
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{einengen, Filter, Profil};

    #[test]
    fn das_rohr_ist_ein_kleiner_teil_von_app() {
        let rohr = Filter::KEINER.mit_liste(ROHR);
        assert_eq!(rohr.anzahl(), ROHR.len() as u32, "doppelte Nummer");
        // ein Dienst mit dem Profil `app` darf seinen Filter darauf verkleinern
        let app = Profil::App.filter();
        assert_eq!(einengen(Some(&app), &rohr), Ok(rohr));
        // Dateien, Sockets, Prozesse, Signale, prctl, Geräte: nichts davon
        for nr in [
            2u64, 4, 16, 41, 42, 49, 53, 56, 57, 58, 62, 82, 87, 157, 200, 257, 322, 332, 435, 437,
        ] {
            assert!(!rohr.erlaubt(nr), "{nr} muss verboten sein");
        }
    }
}
