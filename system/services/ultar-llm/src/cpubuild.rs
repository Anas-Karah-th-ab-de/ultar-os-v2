//! Übergabe an den Bau für Prozessoren mit AVX2 (OFFEN-PLAN 3.17).
//!
//! Der Dienst im System läuft auf jedem PC und ist deshalb für das einfache x86-64 gebaut; llama.cpp
//! rechnet darin mit SSE2. Ein zweiter, ebenso statischer Bau (`scripts/build-ultar-llm-avx2.sh`,
//! x86-64-v3) liegt daneben. Kann dieser Rechner es, übergibt der Dienst beim Start an ihn; sonst
//! rechnet er selbst. Gefragt wird nach dem, was Programme wirklich benutzen dürfen: Prozessor **und**
//! Kern (CPUID und XCR0, `is_x86_feature_detected!`) – ein Prozessor mit AVX2 unter einem Kern, der die
//! breiten Register nicht sichert, zählt nicht.

use std::path::Path;

/// Der Bau mit AVX2 im System.
pub const BUILD: &str = "/usr/lib/ultar/llm-avx2/ultar-llm";
/// Schaltet die Übergabe ab (`0`), z. B. zum Vergleich.
pub const SWITCH: &str = "ULTAR_LLM_AVX2";

/// Alles, was ein Programm für x86-64-v3 voraussetzt.
#[cfg(target_arch = "x86_64")]
pub fn capable() -> bool {
    use std::is_x86_feature_detected as has;
    has!("avx2")
        && has!("fma")
        && has!("f16c")
        && has!("bmi1")
        && has!("bmi2")
        && has!("lzcnt")
        && has!("movbe")
        && has!("popcnt")
        && has!("sse4.2")
}

/// Andere Prozessoren haben ihren eigenen Bau.
#[cfg(not(target_arch = "x86_64"))]
pub fn capable() -> bool {
    false
}

/// Soll dieser Start übergeben? `switch`: Wert von [`SWITCH`]; `there`: gibt es die Datei?
pub fn wanted(switch: Option<&str>, capable: bool, there: impl Fn(&str) -> bool) -> bool {
    // ein Bau, der AVX2 schon voraussetzt, ist selbst der schnelle
    let own = cfg!(target_feature = "avx2");
    switch != Some("0") && !own && capable && there(BUILD)
}

/// Übergibt an den Bau mit AVX2 (gleiche Argumente). Kehrt nur zurück, wenn nicht übergeben wurde:
/// `None` – nichts zu übergeben; sonst der Grund, warum es nicht ging.
#[cfg(unix)]
pub fn hand_over(args: &[String]) -> Option<String> {
    use std::os::unix::process::CommandExt;
    let switch = std::env::var(SWITCH).ok();
    if !wanted(switch.as_deref(), capable(), |f| Path::new(f).exists()) {
        return None;
    }
    let failed = std::process::Command::new(BUILD)
        .args(args)
        .env(SWITCH, "0")
        .exec();
    Some([BUILD, ": ", &failed.to_string()].concat())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uebergeben_wird_nur_wo_prozessor_und_kern_es_koennen_und_der_bau_da_ist() {
        let own = cfg!(target_feature = "avx2");
        assert_eq!(wanted(None, true, |f| f == BUILD), !own);
        assert!(!wanted(None, false, |_| true));
        assert!(!wanted(Some("0"), true, |_| true));
        assert!(!wanted(None, true, |_| false));
    }
}
