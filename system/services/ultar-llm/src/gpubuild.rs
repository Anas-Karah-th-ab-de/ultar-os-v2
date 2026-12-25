//! Übergabe an den Bau mit Grafikeinheit.
//!
//! Der Dienst im System ist statisch gebaut und rechnet auf dem Prozessor – er läuft auf jedem
//! Gerät, auch ohne ein einziges Paket. Der Bau mit Vulkan (`--features gpu-vulkan`) braucht die
//! Laufzeit der Grafikeinheit aus dem Paket `grafik-laufzeit` (eigener Lader, eigene C-Bibliothek,
//! Vulkan-Lader, Mesa) und liegt deshalb als zweites Programm im System. Beides bringt das Abbild mit
//! (`tools/vm/make-vmware.sh`, `GPU_RUNTIME`). Übergeben wird nur auf einem Rechner, der etwas davon hat:
//! eine Grafikeinheit mit Rechenschnittstelle und ein Prozessor, für den der Bau übersetzt ist.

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

/// Soll dieser Start übergeben? `switch`: Wert von [`SWITCH`]; `capable`: kann der Prozessor
/// x86-64-v3 (`cpubuild::capable`, dafür ist der Bau übersetzt)? `graphics`: gibt es die
/// Rechenschnittstelle einer Grafikeinheit (der Kern legt sie nur mit laufendem Treiber an)?
/// `there`: gibt es die Datei?
pub fn wanted(
    switch: Option<&str>,
    capable: bool,
    graphics: bool,
    there: impl Fn(&str) -> bool,
) -> bool {
    let files = [BUILD, RUNTIME[0], RUNTIME[1]];
    switch != Some("0") && capable && graphics && files.iter().all(|f| there(f))
}

/// Übergibt an den Bau mit Grafikeinheit (gleiche Argumente). Kehrt nur zurück, wenn nicht
/// übergeben wurde: `None` – nichts zu übergeben; sonst der Grund, warum es nicht ging.
#[cfg(unix)]
pub fn hand_over(args: &[String]) -> Option<String> {
    use std::os::unix::process::CommandExt;
    let switch = std::env::var(SWITCH).ok();
    let capable = crate::cpubuild::capable();
    let graphics = ultar_hal_system::render_node_present();
    let there = |f: &str| Path::new(f).exists();
    if !wanted(switch.as_deref(), capable, graphics, there) {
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
    fn uebergeben_wird_nur_wo_bau_laufzeit_und_geraet_da_sind_und_der_prozessor_es_kann() {
        assert!(wanted(None, true, true, |_| true));
        assert!(!wanted(Some("0"), true, true, |_| true));
        assert!(!wanted(None, false, true, |_| true));
        assert!(!wanted(None, true, false, |_| true));
        for missing in [BUILD, RUNTIME[0], RUNTIME[1]] {
            assert!(!wanted(None, true, true, |f| f != missing), "{missing}");
        }
    }
}
