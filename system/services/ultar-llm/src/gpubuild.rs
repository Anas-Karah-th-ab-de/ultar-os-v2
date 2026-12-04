//! Übergabe an den Bau mit Grafikeinheit.
//!
//! Der Dienst im System ist statisch gebaut und rechnet auf dem Prozessor – er läuft auf jedem
//! Gerät, auch ohne ein einziges Paket. Der Bau mit Vulkan (`--features gpu-vulkan`) braucht die
//! Laufzeit der Grafikeinheit aus dem Paket `grafik-laufzeit` (eigener Lader, eigene C-Bibliothek,
//! Vulkan-Lader, Mesa) und liegt deshalb als zweites Programm im System. Ist das Paket da,
//! übergibt der Dienst beim Start an diesen Bau; sonst rechnet er selbst.

use std::path::Path;

/// Der Bau mit Grafikeinheit im System.
pub const BUILD: &str = "/usr/lib/ultar/llm-gpu/ultar-llm";
/// Woran die Laufzeit der Grafikeinheit erkannt wird: Lader und Vulkan-Lader des Pakets.
pub const RUNTIME: [&str; 2] = [
    "/pkg/grafik-laufzeit/lib/ld-linux-x86-64.so.2",
    "/pkg/grafik-laufzeit/lib/libvulkan.so.1",
];
/// Schaltet die Übergabe ab (`0`), z. B. zum Vergleich mit dem Prozessor.
pub const SWITCH: &str = "ULTAR_LLM_GPU";

/// Soll dieser Start übergeben? `switch`: Wert von [`SWITCH`]; `there`: gibt es die Datei?
pub fn wanted(switch: Option<&str>, there: impl Fn(&str) -> bool) -> bool {
    switch != Some("0") && there(BUILD) && RUNTIME.iter().all(|f| there(f))
}

/// Übergibt an den Bau mit Grafikeinheit (gleiche Argumente). Kehrt nur zurück, wenn nicht
/// übergeben wurde: `None` – nichts zu übergeben; sonst der Grund, warum es nicht ging.
#[cfg(unix)]
pub fn hand_over(args: &[String]) -> Option<String> {
    use std::os::unix::process::CommandExt;
    if !wanted(std::env::var(SWITCH).ok().as_deref(), |f| {
        Path::new(f).exists()
    }) {
        return None;
    }
    // der andere Bau übergibt nicht noch einmal (er hat die Grafikeinheit selbst)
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
    fn uebergeben_wird_nur_wenn_bau_und_laufzeit_da_sind_und_nichts_dagegen_steht() {
        assert!(wanted(None, |_| true));
        assert!(!wanted(Some("0"), |_| true));
        assert!(!wanted(None, |f| f != BUILD));
        assert!(!wanted(None, |f| f != RUNTIME[1]));
        assert!(!wanted(None, |_| false));
    }
}
