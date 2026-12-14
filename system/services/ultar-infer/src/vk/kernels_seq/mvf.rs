//! Aufteilung des Kerns `mvf_q8_0` (Matvec Q8_0 × f32-x) nach Zeilenlaenge und Zeilenzahl.

use super::SeqKernels;

/// Aufteilung von `matvec_f`
pub(super) struct MvfParams {
    pub(super) lmax: u32,
    pub(super) slots: u32,
    pub(super) nsg: u32,
    pub(super) r: u32,
    pub(super) maxc: u32,
}

impl SeqKernels {
    /// Aufteilung von `matvec_f` fuer K = kx (Umgebung `ULTAR_MVF_L|NSG|R|MAXC` ueberschreibt)
    pub(super) fn mvf_params(&self, kx: u32, m: u64) -> MvfParams {
        let env = |k: &str| std::env::var(k).ok().and_then(|s| s.parse::<u32>().ok());
        let u = kx / 64;
        // wenige lange Zeilen (HC-Mischer von Qwen4: 260 × 8192): eine ganze Subgruppe je Zeile, sonst
        // reichen die Arbeitsgruppen nicht fuer die Grafik (gemessen: HC-Mischer je Token 9,0 statt 10,2 ms)
        if m < 1024 && u >= 64 && env("ULTAR_MVF_L").is_none() {
            return MvfParams {
                lmax: 16,
                slots: 1,
                nsg: env("ULTAR_MVF_NSG").unwrap_or(4u32).clamp(1, 16),
                r: 1,
                maxc: env("ULTAR_MVF_MAXC").unwrap_or(self.mvf_maxc).clamp(1, 8),
            };
        }
        // wie im Kern: kleinste Zweierpotenz >= Einheiten je Zeile, hoechstens Subgruppe
        let lmax: u32 = env("ULTAR_MVF_L")
            .unwrap_or(8u32)
            .clamp(1, 16)
            .next_power_of_two(); // gemessen: 8 knapp vor 16 und 4
        let lpr = if u >= lmax {
            lmax
        } else {
            u.next_power_of_two()
        };
        MvfParams {
            lmax,
            slots: 16 / lpr,
            nsg: env("ULTAR_MVF_NSG").unwrap_or(4u32).clamp(1, 16),
            // Zeilen je Lane-Gruppe (x-Ladezugriffe werden fuer R Zeilen genutzt), `ULTAR_MVF_R`
            r: env("ULTAR_MVF_R").unwrap_or(self.mvf_r).clamp(1, 4),
            maxc: env("ULTAR_MVF_MAXC").unwrap_or(self.mvf_maxc).clamp(1, 8),
        }
    }
}
