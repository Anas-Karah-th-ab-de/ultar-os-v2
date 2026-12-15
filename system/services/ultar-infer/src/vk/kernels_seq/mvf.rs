//! Matvec × f32-x (`mvf_q8_0`, `mvf_q6_k`): Aufruf, HC-Bits und Aufteilung nach Zeilenlaenge und Zeilenzahl.

use super::super::cmd::{Push, Recorder};
use super::super::ctx::VkResult;
use super::super::verr;
use super::SeqKernels;
use crate::quant::GgmlType;
use crate::vk::WRef;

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
        // gemessen 15.12. (Qwen4, .17): viele Zeilen (qkv, Ausgabekopf 248k) und sehr wenige (alpha/beta) mit 16 Lanes
        // je Zeile schneller (Schritt 56,4 → 56,0 ms), mittlere (ssm_out 2048, geteilter Experte 512) mit 8 (4: +0,4 ms)
        let def = if !(256..4096).contains(&m) { 16 } else { 8 };
        let lmax: u32 = env("ULTAR_MVF_L")
            .unwrap_or(def)
            .clamp(1, 16)
            .next_power_of_two();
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

impl SeqKernels {
    /// Kann `matvec_f` diese Matrix? (Q8_0 mit K Vielfaches von 64; Q6_K mit K Vielfaches von 512 und
    /// 4-Byte-ausgerichteten Zeilen, `ULTAR_MVF6_OFF` schaltet nur diesen Weg ab)
    pub fn has_f(w: &WRef) -> bool {
        use crate::quant::GgmlType;
        let fmt = match w.ty {
            GgmlType::Q8_0 => w.ne[0].is_multiple_of(64),
            GgmlType::Q6K => {
                w.ne[0].is_multiple_of(512)
                    && w.row_bytes.is_multiple_of(4)
                    && w.addr.is_multiple_of(4)
                    && std::env::var("ULTAR_MVF6_OFF").is_err()
            }
            _ => false,
        };
        fmt && std::env::var("ULTAR_MVF_OFF").is_err()
    }

    /// Matvec Q8_0 oder Q6_K × f32-x (exakt): y[c] (+)= W·x[c] fuer m Zeilen, ncols Spalten (je Dispatch bis 8).
    #[allow(clippy::too_many_arguments)]
    pub fn matvec_f(
        &self,
        rec: &mut Recorder,
        w: &WRef,
        m: u64,
        x: u64,
        x_stride: u32,
        y: u64,
        y_stride: u32,
        ncols: u32,
        accumulate: bool,
    ) -> VkResult<()> {
        self.matvec_f_flags(
            rec,
            w,
            m,
            x,
            x_stride,
            y,
            y_stride,
            ncols,
            accumulate as u32,
        )
    }

    /// Wie [`Self::matvec_f`] mit den Bits des Kerns: Bit0 y +=, Bit1 HC-Aktivierung (nur Q8_0; Bits 8..15 = hc,
    /// Bits 16..31 = lr: y = f·W·x mit f = 1/hc, Zeilen unter lr dazu SiLU) – spart Auftrag und Barriere
    #[allow(clippy::too_many_arguments)]
    pub fn matvec_f_flags(
        &self,
        rec: &mut Recorder,
        w: &WRef,
        m: u64,
        x: u64,
        x_stride: u32,
        y: u64,
        y_stride: u32,
        ncols: u32,
        flags: u32,
    ) -> VkResult<()> {
        self.matvec_f_aux(rec, w, m, x, x_stride, y, y_stride, ncols, flags, 0)
    }

    /// Kann `matvec_f_aux` mit Bit2 (HC-Mischen) diese Matrix mit hc Stroemen? (Q8_0, eine Zeile je Platz und
    /// so viele Plaetze je Subgruppe wie Stroeme)
    pub fn hc_mix_fits(&self, w: &WRef, hc: u32) -> bool {
        if w.ty != GgmlType::Q8_0 || !Self::has_f(w) || !w.ne[1].is_multiple_of(hc as u64) {
            return false;
        }
        let p = self.mvf_params(w.ne[0] as u32, w.ne[1]);
        p.slots == hc && p.r == 1 && std::env::var("ULTAR_HCMIX_OFF").is_err()
    }

    /// Wie [`Self::matvec_f_flags`] mit Zusatzadresse `aux`. Bit2 (HC-Mischen, `hc_mix_fits`): statt W·x
    /// wird y[c][i] = (1/hc)·Σ_s aux[c][s][i]·sigmoid((W·x)[c][s·d + i]) geschrieben (d = m/hc, y-Abstand je Spalte
    /// `y_stride`) – spart den Puffer g, einen Auftrag und eine Barriere je HC-Mischer
    #[allow(clippy::too_many_arguments)]
    pub fn matvec_f_aux(
        &self,
        rec: &mut Recorder,
        w: &WRef,
        m: u64,
        x: u64,
        x_stride: u32,
        y: u64,
        y_stride: u32,
        ncols: u32,
        flags: u32,
        aux: u64,
    ) -> VkResult<()> {
        self.mvf_check(w, flags)?;
        let kx = w.ne[0] as u32;
        let MvfParams {
            lmax,
            slots,
            nsg,
            r,
            maxc,
        } = self.mvf_params(kx, m);
        let mut c0 = 0;
        while c0 < ncols {
            let n = maxc.min(ncols - c0);
            let name = if w.ty == GgmlType::Q6K {
                "mvf_q6_k"
            } else {
                "mvf_q8_0"
            };
            let k = self.get(name, 16 * nsg, 16, &[n, r, kx, lmax], 56)?;
            let p = Push::new()
                .u64(w.addr)
                .u64(x + c0 as u64 * x_stride as u64 * 4)
                .u64(y + c0 as u64 * y_stride as u64 * 4)
                .u32(m as u32)
                .u32(w.row_bytes as u32)
                .u32(x_stride)
                .u32(y_stride)
                .u32(flags)
                .u64(aux + c0 as u64 * if flags & 4 != 0 { m * 4 } else { 0 });
            let groups = m.div_ceil((slots * nsg * r) as u64);
            let mx = 65535u64;
            let grid = if groups <= mx {
                [groups as u32, 1, 1]
            } else {
                [mx as u32, groups.div_ceil(mx) as u32, 1]
            };
            rec.dispatch(&k, grid, &p);
            c0 += n;
        }
        Ok(())
    }

    /// Passt `matvec_f_aux` mit diesen Bits zu dieser Matrix?
    fn mvf_check(&self, w: &WRef, flags: u32) -> VkResult<()> {
        if flags & 6 != 0 && w.ty != GgmlType::Q8_0 {
            return verr("matvec_f: HC-Bits nur fuer Q8_0");
        }
        if flags & 4 != 0 && !self.hc_mix_fits(w, (flags >> 8) & 255) {
            return verr("matvec_f: HC-Mischen passt nicht");
        }
        if !Self::has_f(w) {
            return verr(format!(
                "matvec_f: {:?} K={} nicht unterstuetzt",
                w.ty, w.ne[0]
            ));
        }
        Ok(())
    }
}
