//! Uebergabe an den NPU-Bau eines Dienstes (wie `ultar-llm/src/gpubuild.rs` fuer die Grafikeinheit).
//!
//! Die Dienste im System sind statisch gebaut (`crt-static`) und laufen auf jedem Geraet, auch ohne
//! ein einziges Paket – ein statisches Programm kann aber den Level-Zero-Lader nicht nachladen. Der
//! NPU-Bau desselben Dienstes (`scripts/build-npu-dienste.sh`) startet mit dem Lader und der
//! C-Bibliothek des Pakets `grafik-laufzeit` und liegt als zweites Programm unter [`DIR`]. Sind dieser
//! Bau und die Pakete `grafik-laufzeit` und `npu-laufzeit` da, uebergibt der statische Dienst beim
//! Start an ihn (gleiche Argumente); sonst rechnet er selbst, ohne NPU.

use std::path::Path;

/// Wo die NPU-Baue der Dienste im System liegen (`tools/vm/make-vmware.sh`, `NPU_DIR`).
pub const DIR: &str = "/usr/lib/ultar/npu";
/// Woran die Laufzeit erkannt wird: Lader der C-Bibliothek und Level-Zero-Lader der Pakete.
pub const RUNTIME: [&str; 2] = [
    "/pkg/grafik-laufzeit/lib/ld-linux-x86-64.so.2",
    crate::PKG_LOADER,
];
/// Schaltet die Uebergabe ab (`0`), z. B. zum Vergleich ohne NPU; der NPU-Bau bekommt ihn auf `0`.
pub const SWITCH: &str = "ULTAR_NPU_BAU";

/// Dieses Programm ist statisch gebaut (und kann den Lader nicht nachladen).
pub const STATIC: bool = cfg!(target_feature = "crt-static");

/// Pfad des NPU-Baus von `prog`.
pub fn build(prog: &str) -> String {
    [DIR, "/", prog].concat()
}

/// Soll dieser Start uebergeben? `statisch`: ist dieses Programm statisch; `switch`: Wert von
/// [`SWITCH`]; `there`: gibt es die Datei?
pub fn wanted(
    prog: &str,
    statisch: bool,
    switch: Option<&str>,
    there: impl Fn(&str) -> bool,
) -> bool {
    statisch && switch != Some("0") && there(&build(prog)) && RUNTIME.iter().all(|f| there(f))
}

/// Uebergibt an den NPU-Bau von `prog` (gleiche Argumente). Kehrt nur zurueck, wenn nicht
/// uebergeben wurde: `None` – nichts zu uebergeben; sonst der Grund, warum es nicht ging.
#[cfg(unix)]
pub fn hand_over(prog: &str, args: &[String]) -> Option<String> {
    use std::os::unix::process::CommandExt;
    if !wanted(prog, STATIC, std::env::var(SWITCH).ok().as_deref(), |f| {
        Path::new(f).exists()
    }) {
        return None;
    }
    let path = build(prog);
    // der NPU-Bau uebergibt nicht noch einmal
    let failed = std::process::Command::new(&path)
        .args(args)
        .env(SWITCH, "0")
        .exec();
    Some([path.as_str(), ": ", &failed.to_string()].concat())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uebergeben_wird_nur_aus_dem_statischen_bau_mit_bau_und_beiden_paketen() {
        let b = build("ultar-voiced");
        assert_eq!(b, "/usr/lib/ultar/npu/ultar-voiced");
        assert!(wanted("ultar-voiced", true, None, |_| true));
        assert!(!wanted("ultar-voiced", false, None, |_| true));
        assert!(!wanted("ultar-voiced", true, Some("0"), |_| true));
        assert!(!wanted("ultar-voiced", true, None, |f| f != b));
        assert!(!wanted("ultar-voiced", true, None, |f| f != RUNTIME[0]));
        assert!(!wanted("ultar-voiced", true, None, |f| f != RUNTIME[1]));
    }
}
