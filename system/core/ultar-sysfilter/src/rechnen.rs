//! Der engste Filter: rechnen und auf schon offene Ausgaben schreiben, sonst nichts.

use crate::Filter;

/// Was ein Programm braucht, das nur rechnet und auf schon offene Ausgaben schreibt: Speicher, Fäden,
/// Uhr, Ende – und `execve`, womit es in diesen Zustand startet. Keine Datei öffnen, anlegen, umbenennen
/// oder löschen, kein Socket. (`tkill` und `tgkill` braucht `abort`; sie reichen nur zu Prozessen derselben
/// Kennung, also höchstens in die eigene Zelle.) Kein Profil des Starters: So laufen die Tests, die ein
/// Modell in der Code-Werkstatt schreibt (`ultar-codewerk-zelle`), und ein Prozess nimmt es sich selbst
/// ([`crate::PR_ULTAR_SYSCALLS_LIMIT`]).
pub const NUR_RECHNEN: Filter = Filter::KEINER.mit_liste(&[
    0,   // read
    1,   // write
    3,   // close
    7,   // poll
    9,   // mmap
    10,  // mprotect
    11,  // munmap
    12,  // brk
    13,  // rt_sigaction
    14,  // rt_sigprocmask
    15,  // rt_sigreturn
    19,  // readv
    20,  // writev
    24,  // sched_yield
    25,  // mremap
    28,  // madvise
    35,  // nanosleep
    39,  // getpid
    56,  // clone
    59,  // execve
    60,  // exit
    131, // sigaltstack
    157, // prctl
    158, // arch_prctl
    186, // gettid
    200, // tkill
    202, // futex
    204, // sched_getaffinity
    218, // set_tid_address
    219, // restart_syscall
    228, // clock_gettime
    230, // clock_nanosleep
    231, // exit_group
    234, // tgkill
    273, // set_robust_list
    318, // getrandom
    334, // rseq
    435, // clone3
]);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Profil;

    /// Alles, was eine Datei oder einen Socket erreicht, fehlt; und es bleibt eine Teilmenge von
    /// `app`, sonst nähme der Kern es einer Zelle nicht ab.
    #[test]
    fn wer_nur_rechnet_erreicht_nichts() {
        assert!(NUR_RECHNEN.teil_von(&Profil::App.filter()));
        assert_eq!(NUR_RECHNEN.anzahl(), 38);
        for nr in [
            2u64, 4, 6, 16, 21, 32, 41, 42, 46, 53, 62, 72, 76, 80, 82, 83, 85, 86, 87, 88, 89, 90,
            92, 101, 129, 133, 257, 258, 259, 262, 263, 264, 265, 266, 267, 268, 269, 293, 316,
            319, 322, 332, 424, 434, 437, 439, 452,
        ] {
            assert!(!NUR_RECHNEN.erlaubt(nr), "{nr}");
        }
        for nr in [1u64, 9, 56, 59, 202, 231] {
            assert!(NUR_RECHNEN.erlaubt(nr), "{nr}");
        }
    }
}
