//! Mixture-of-Experts: gate/up und down der gewaehlten Experten (f32-x und 8-Bit-x), Router, Top-k.

use super::*;

impl Kernels {
    /// Zeilen je Subgruppe der f32-MoE-Kerne in Einheiten-Bauart (`moef_*`, Q4_K/Q5_K) oder `None` fuer die
    /// alten Kerne. `ULTAR_MOEF=0` schaltet zurueck; `ULTAR_MOEF_RG` (gate+up, Standard 1) und `ULTAR_MOEF_RD`
    /// (down, Standard 2) setzen R (1..8). Gemessen 13.12. auf .17 (Profil N=1 / Pruefblock N=4, ms):
    /// gate+up R=1 6,7 / 22,4, R=2 7,3 / 23,5, R=4 7,8 / 24,7; down R=2 4,6 / 13,7, R=4 5,1 / 14,4, R=8 7,2 / 12,4;
    /// alte Kerne 7,3 / 26,2 und 5,4 / 17,2.
    fn moef_rows_for(ty: GgmlType, down: bool) -> Option<u32> {
        if !matches!(ty, GgmlType::Q4K | GgmlType::Q5K)
            || std::env::var("ULTAR_MOEF").is_ok_and(|v| v == "0")
        {
            return None;
        }
        let (var, def) = if down {
            ("ULTAR_MOEF_RD", 2)
        } else {
            ("ULTAR_MOEF_RG", 1)
        };
        Some(env_u32(var).unwrap_or(def).clamp(1, 8))
    }

    /// Zeilen je Subgruppe von `moef_down` fuer ncols Spalten: ab 2 Spalten (MTP-Pruefrunde) 4 – gemessen 15.12. auf
    /// .17 MoE down 9,4 → 8,9 ms je Runde (Qwen4; eine Spalte bleibt mit 2 besser); `ULTAR_MOEF_RD` gilt fuer alle Faelle
    fn moef_down_rows(ty: GgmlType, ncols: u32) -> Option<u32> {
        Self::moef_rows_for(ty, true).map(|r| {
            if ncols >= 2 && std::env::var("ULTAR_MOEF_RD").is_err() {
                4
            } else {
                r
            }
        })
    }

    fn moef_rows(ty: GgmlType) -> Option<u32> {
        Self::moef_rows_for(ty, true)
    }
    /// Zeilen je Subgruppe (gemessen: Q8_0 profitiert bis N=4 von R=2, K-Quants nur bei N=1;
    /// bei vielen Spalten R=1 wegen Registern). `ULTAR_R` setzt den Wert fuer die guenstigen Faelle.
    pub fn rows_for(&self, ty: GgmlType, ncols: u32) -> u32 {
        let kq = matches!(ty, GgmlType::Q4K | GgmlType::Q5K | GgmlType::Q6K);
        if ncols >= 8 || (kq && ncols > 1) {
            1
        } else {
            self.rows
        }
    }

    /// MoE gate+up mit SiLU·Mul: h[c][s][0..M] fuer die Experten `ids[c][s]` (u32, n_used je Spalte).
    #[allow(clippy::too_many_arguments)]
    pub fn moe_gate_up(
        &self,
        rec: &mut Recorder,
        gate: &WRef,
        up: &WRef,
        x: u64,
        x_stride: u32,
        ids: u64,
        n_used: u32,
        h: u64,
        ncols: u32,
    ) -> VkResult<()> {
        if gate.ty != up.ty || gate.ne != up.ne {
            return verr("gate/up unterschiedlich");
        }
        check_k(gate.ty, gate.ne[0])?;
        let rf = Self::moef_rows_for(gate.ty, false);
        let k = match rf {
            Some(r) => self.get(
                Self::name("moef_gate_up", gate.ty)?,
                self.sg * self.nsg,
                self.sg,
                &[1, r],
                72,
            )?,
            None => self.get(
                Self::name_k("moe_gate_up", gate.ty, gate.ne[0])?,
                self.sg * self.nsg,
                self.sg,
                &[1, 2],
                72,
            )?,
        };
        let m = gate.ne[1];
        let rows_per_group = self.nsg as u64 * rf.unwrap_or(1) as u64;
        let p = Push::new()
            .u64(gate.addr)
            .u64(up.addr)
            .u64(x)
            .u64(ids)
            .u64(h)
            .u64(gate.expert_stride())
            .u32(gate.ne[0] as u32)
            .u32(m as u32)
            .u32(gate.row_bytes as u32)
            .u32(n_used)
            .u32(x_stride);
        rec.dispatch(&k, [m.div_ceil(rows_per_group) as u32, n_used, ncols], &p);
        Ok(())
    }

    /// Gibt es fuer dieses Format die f32-MoE-Kerne in Einheiten-Bauart (und sind sie eingeschaltet)?
    pub fn moef_on(ty: GgmlType) -> bool {
        Self::moef_rows(ty).is_some()
    }

    /// MoE down mit gewichteter Summe: y[c] (+)= Σ_s wts[c][s] · down_{ids[c][s]} · h[c][s]
    #[allow(clippy::too_many_arguments)]
    pub fn moe_down(
        &self,
        rec: &mut Recorder,
        down: &WRef,
        h: u64,
        ids: u64,
        wts: u64,
        n_used: u32,
        y: u64,
        y_stride: u32,
        ncols: u32,
        accumulate: bool,
    ) -> VkResult<()> {
        self.moe_down_ex(
            rec, down, h, ids, wts, n_used, y, y_stride, ncols, accumulate, None,
        )
    }

    /// Wie `moe_down`, zusaetzlich + sw[c] · sy[c][row] (down des geteilten Experten, Abstand M je Spalte)
    /// im selben Kern – nur mit den Kernen `moef_*` (`moef_on`), sonst Fehler.
    #[allow(clippy::too_many_arguments)]
    pub fn moe_down_ex(
        &self,
        rec: &mut Recorder,
        down: &WRef,
        h: u64,
        ids: u64,
        wts: u64,
        n_used: u32,
        y: u64,
        y_stride: u32,
        ncols: u32,
        accumulate: bool,
        shared: Option<(u64, u64)>,
    ) -> VkResult<()> {
        check_k(down.ty, down.ne[0])?;
        let rf = Self::moef_down_rows(down.ty, ncols);
        let k = match rf {
            Some(r) => self.get(
                Self::name("moef_down", down.ty)?,
                self.sg * self.nsg,
                self.sg,
                &[1, r],
                88,
            )?,
            None => self.get(
                Self::name_k("moe_down", down.ty, down.ne[0])?,
                self.sg * self.nsg,
                self.sg,
                &[1, 1],
                72,
            )?,
        };
        let m = down.ne[1];
        let rows_per_group = self.nsg as u64 * rf.unwrap_or(1) as u64;
        let p = Push::new()
            .u64(down.addr)
            .u64(h)
            .u64(ids)
            .u64(wts)
            .u64(y)
            .u64(down.expert_stride())
            .u32(down.ne[0] as u32)
            .u32(m as u32)
            .u32(down.row_bytes as u32)
            .u32(n_used)
            .u32(y_stride)
            .u32(accumulate as u32 | (shared.is_some() as u32) << 1);
        let p = match (rf, shared) {
            (Some(_), sh) => {
                let (sy, sw) = sh.unwrap_or((0, 0));
                p.u64(sy).u64(sw)
            }
            (None, None) => p,
            (None, Some(_)) => {
                return verr("moe_down_ex: geteilter Experte nur mit den Kernen moef_*")
            }
        };
        rec.dispatch(&k, [m.div_ceil(rows_per_group) as u32, 1, ncols], &p);
        Ok(())
    }

    /// Hoechste Spaltenzahl je MoE-Aufruf mit 8-Bit-x (Paare c·n_used ≤ 64 fuer die Ballot-Masken)
    fn moe_cols(n_used: u32) -> u32 {
        (64 / n_used.max(1)).clamp(1, 8)
    }

    /// MoE gate+up mit 8-Bit-x (`qa` von `quantize_x` auf x, K = gate.ne[0]), SiLU·Mul verschmolzen:
    /// h[c][s][0..M] fuer die Experten `ids[c][s]`. Waehlen mehrere Spalten denselben Experten, wird er
    /// nur einmal gelesen. Ergebnis h (f32) wie `moe_gate_up`; fuer `moe_down_q` danach `quantize_x(h, M, M, ncols·n_used)`.
    #[allow(clippy::too_many_arguments)]
    pub fn moe_gate_up_q(
        &self,
        rec: &mut Recorder,
        gate: &WRef,
        up: &WRef,
        qa: &QAct,
        ids: u64,
        n_used: u32,
        h: u64,
    ) -> VkResult<()> {
        if gate.ty != up.ty || gate.ne != up.ne {
            return verr("gate/up unterschiedlich");
        }
        if !self.has_q(gate.ty) || !self.x_fits(gate.ty, gate.ne[0]) || qa.k as u64 != gate.ne[0] {
            return verr(format!(
                "moe_gate_up_q: {:?} K={} nicht unterstuetzt",
                gate.ty, gate.ne[0]
            ));
        }
        if n_used == 0 || n_used > 32 {
            return verr("moe_gate_up_q: n_used 1..32");
        }
        let m = gate.ne[1];
        let lpr = self.lanes_per_row(gate.ne[0]);
        let rows_per_wg = self.nsg as u64 * (self.sg as u64 / lpr);
        let step = Self::moe_cols(n_used);
        let mut c0 = 0;
        while c0 < qa.ncols {
            let n = step.min(qa.ncols - c0);
            let part = qa.cols(c0, n);
            let k = self.get(
                Self::name("moex_gate_up", gate.ty)?,
                self.sg * self.nsg,
                self.sg,
                &[n, 2, 1, 1, gate.ne[0] as u32],
                84,
            )?;
            let p = Push::new()
                .u64(gate.addr)
                .u64(up.addr)
                .u64(part.q)
                .u64(part.d)
                .u64(part.s)
                .u64(ids + c0 as u64 * n_used as u64 * 4)
                .u64(h + c0 as u64 * n_used as u64 * m * 4)
                .u64(gate.expert_stride())
                .u32(gate.ne[0] as u32)
                .u32(m as u32)
                .u32(gate.row_bytes as u32)
                .u32(n_used)
                .u32(n);
            rec.dispatch(&k, [m.div_ceil(rows_per_wg) as u32, n * n_used, 1], &p);
            c0 += n;
        }
        Ok(())
    }

    /// MoE down mit 8-Bit-h und gewichteter Summe: y[c] (+)= Σ_s wts[c][s] · down_{ids[c][s]} · h[c][s].
    /// `qh` = quantize_x von h (K = down.ne[0], Spalten = ncols·n_used); `ncols` = Token-Spalten.
    /// Jeder gewaehlte Experte wird je Aufruf einmal gelesen (auch bei mehreren Spalten).
    #[allow(clippy::too_many_arguments)]
    pub fn moe_down_q(
        &self,
        rec: &mut Recorder,
        down: &WRef,
        qh: &QAct,
        ids: u64,
        wts: u64,
        n_used: u32,
        y: u64,
        y_stride: u32,
        ncols: u32,
        accumulate: bool,
    ) -> VkResult<()> {
        if !self.has_q(down.ty) || !self.x_fits(down.ty, down.ne[0]) || qh.k as u64 != down.ne[0] {
            return verr(format!(
                "moe_down_q: {:?} K={} nicht unterstuetzt",
                down.ty, down.ne[0]
            ));
        }
        if n_used == 0 || n_used > 32 || qh.ncols != ncols * n_used {
            return verr("moe_down_q: n_used 1..32, qh.ncols = ncols·n_used");
        }
        let m = down.ne[1];
        let r = self.moe_down_rows();
        let lpr = self.lanes_per_row(down.ne[0]);
        let rows_per_wg = self.nsg as u64 * (self.sg as u64 / lpr) * r as u64;
        let step = Self::moe_cols(n_used);
        let mut c0 = 0;
        while c0 < ncols {
            let n = step.min(ncols - c0);
            let part = qh.cols(c0 * n_used, n * n_used);
            let k = self.get(
                Self::name("moex_down", down.ty)?,
                self.sg * self.nsg,
                self.sg,
                &[n, r, 1, 1, down.ne[0] as u32],
                92,
            )?;
            let p = Push::new()
                .u64(down.addr)
                .u64(part.q)
                .u64(part.d)
                .u64(part.s)
                .u64(ids + c0 as u64 * n_used as u64 * 4)
                .u64(wts + c0 as u64 * n_used as u64 * 4)
                .u64(y + c0 as u64 * y_stride as u64 * 4)
                .u64(down.expert_stride())
                .u32(down.ne[0] as u32)
                .u32(m as u32)
                .u32(down.row_bytes as u32)
                .u32(n_used)
                .u32(n)
                .u32(y_stride)
                .u32(accumulate as u32);
            rec.dispatch(&k, [m.div_ceil(rows_per_wg) as u32, 1, 1], &p);
            c0 += n;
        }
        Ok(())
    }

    /// Zeilen je Lane-Gruppe in `moe_down_q` (`ULTAR_RXD`, Standard 1)
    fn moe_down_rows(&self) -> u32 {
        env_u32("ULTAR_RXD").unwrap_or(1).clamp(1, 4)
    }

    /// Router: Logits = W·x (F32/BF16, n_exp Zeilen), dann Softmax, Top-k, optional normiert.
    /// Schreibt `ids` (u32 [c][k]) und `wts` (f32 [c][k]); `logits` braucht n_exp·ncols Floats.
    #[allow(clippy::too_many_arguments)]
    pub fn router(
        &self,
        rec: &mut Recorder,
        w: &WRef,
        x: u64,
        x_stride: u32,
        logits: u64,
        ids: u64,
        wts: u64,
        k: u32,
        ncols: u32,
        norm: bool,
    ) -> VkResult<()> {
        let n_exp = w.ne[1] as u32;
        if n_exp > 256 || k > 16 || k > n_exp {
            return verr(format!("Router: n_exp {n_exp} / k {k} nicht unterstuetzt"));
        }
        self.matvec_ex(
            rec,
            w,
            n_exp as u64,
            x,
            x_stride,
            logits,
            n_exp,
            ncols,
            false,
        )?;
        rec.barrier();
        self.topk(rec, logits, n_exp, n_exp, ids, wts, k, ncols, norm)
    }

    /// Softmax + Top-k ueber vorhandene Logits (f32 [c][stride])
    #[allow(clippy::too_many_arguments)]
    pub fn topk(
        &self,
        rec: &mut Recorder,
        logits: u64,
        n_exp: u32,
        stride: u32,
        ids: u64,
        wts: u64,
        k: u32,
        ncols: u32,
        norm: bool,
    ) -> VkResult<()> {
        let kern = self.get("topk", 256, 0, &[], 40)?;
        let p = Push::new()
            .u64(logits)
            .u64(ids)
            .u64(wts)
            .u32(n_exp)
            .u32(k)
            .u32(stride)
            .u32(norm as u32);
        rec.dispatch(&kern, [ncols, 1, 1], &p);
        Ok(())
    }
}
