//! 8-Bit-Aktivierungen: Quantisieren von x, Matvec mit Integer-Skalarprodukt (einzeln, verschmolzen, mehrere
//! Matrizen in einem Dispatch).

use super::*;

impl Kernels {
    /// Aktivierungen x (f32 [ncols][k], Abstand x_stride) → 8 Bit je 32er-Block nach `base` (`QAct::bytes` Bytes).
    #[allow(clippy::too_many_arguments)]
    pub fn quantize_x(
        &self,
        rec: &mut Recorder,
        x: u64,
        x_stride: u32,
        k: u32,
        ncols: u32,
        base: u64,
    ) -> VkResult<QAct> {
        if !k.is_multiple_of(64) {
            return verr(format!("quantize_x: K={k} kein Vielfaches von 64"));
        }
        self.quant_x_impl(rec, x, x_stride, 0, 0, 0, k, ncols, base)
    }

    /// Wie `quantize_x`, aber vorher elementweise mit b (b[c][i] bei b + (c·b_stride + i)·4):
    /// `EltOp::Mul` x·b, `EltOp::SiluMul` silu(x)·b, `EltOp::SigmoidGate` x·sigmoid(b). Spart den
    /// eltwise-Dispatch und eine Barriere (z. B. DeltaNet-Ausgang · SiLU(z) vor ssm_out).
    #[allow(clippy::too_many_arguments)]
    pub fn quantize_x_op(
        &self,
        rec: &mut Recorder,
        op: EltOp,
        x: u64,
        x_stride: u32,
        b: u64,
        b_stride: u32,
        k: u32,
        ncols: u32,
        base: u64,
    ) -> VkResult<QAct> {
        let o = match op {
            EltOp::Mul => 1,
            EltOp::SiluMul => 2,
            EltOp::SigmoidGate => 3,
            _ => return verr(format!("quantize_x_op: {op:?} nicht unterstuetzt")),
        };
        self.quant_x_impl(rec, x, x_stride, b, b_stride, o, k, ncols, base)
    }

    #[allow(clippy::too_many_arguments)]
    fn quant_x_impl(
        &self,
        rec: &mut Recorder,
        x: u64,
        x_stride: u32,
        b: u64,
        b_stride: u32,
        op: u32,
        k: u32,
        ncols: u32,
        base: u64,
    ) -> VkResult<QAct> {
        if !k.is_multiple_of(64) {
            return verr(format!("quantize_x: K={k} kein Vielfaches von 64"));
        }
        let qa = QAct::at(base, k, ncols);
        let kern = self.get("quant_x", self.local, 0, &[], 60)?;
        let p = Push::new()
            .u64(x)
            .u64(qa.q)
            .u64(qa.d)
            .u64(qa.s)
            .u64(b)
            .u32(k)
            .u32(ncols)
            .u32(x_stride)
            .u32(b_stride)
            .u32(op);
        let n = (k / 32) as u64 * ncols as u64;
        rec.dispatch(&kern, self.grid(n.div_ceil(self.local as u64)), &p);
        Ok(qa)
    }

    /// RMSNorm je Zeile (rows = Spalten à n Werten, n % 64 == 0) und gleich 8-Bit-Quantisierung nach `base`
    /// (QAct mit K = n) in einem Dispatch. `y` = f32-Ausgabe (None: nur QAct). Gewicht wie `rmsnorm`.
    #[allow(clippy::too_many_arguments)]
    pub fn rmsnorm_q(
        &self,
        rec: &mut Recorder,
        x: u64,
        x_stride: u32,
        w: Option<(u64, u32)>,
        y: Option<(u64, u32)>,
        n: u32,
        rows: u32,
        eps: f32,
        base: u64,
    ) -> VkResult<QAct> {
        if !n.is_multiple_of(64) {
            return verr(format!("rmsnorm_q: n={n} kein Vielfaches von 64"));
        }
        let qa = QAct::at(base, n, rows);
        let kern = self.get("rmsnorm_q", 256, self.sg, &[], 76)?;
        let (wa, wn) = w.unwrap_or((0, 1));
        let (ya, ys) = y.unwrap_or((0, 0));
        let flags = (w.is_some() as u32) | ((y.is_some() as u32) << 2);
        let p = Push::new()
            .u64(x)
            .u64(wa)
            .u64(ya)
            .u64(qa.q)
            .u64(qa.d)
            .u64(qa.s)
            .u32(n)
            .u32(x_stride)
            .u32(ys)
            .u32(wn)
            .u32(flags)
            .f32(eps);
        rec.dispatch(&kern, self.grid(rows as u64), &p);
        Ok(qa)
    }

    /// y[c] += sigmoid(gate[c]) · (W · x[c]) mit 8-Bit-x (z. B. geteilter Experte down + Gate + Residuum
    /// in einem Dispatch). `gate` = f32 [ncols] im Geraetespeicher.
    #[allow(clippy::too_many_arguments)]
    pub fn matvec_q_gated(
        &self,
        rec: &mut Recorder,
        w: &WRef,
        m: u64,
        qa: &QAct,
        y: u64,
        y_stride: u32,
        gate: u64,
    ) -> VkResult<()> {
        if !self.has_q(w.ty) || !self.x_fits(w.ty, w.ne[0]) || qa.k as u64 != w.ne[0] {
            return verr(format!(
                "matvec_q_gated: {:?} K={} nicht unterstuetzt",
                w.ty, w.ne[0]
            ));
        }
        let mut c0 = 0;
        while c0 < qa.ncols {
            let n = self.maxcq.min(qa.ncols - c0);
            self.matvec_x(
                rec,
                w,
                m,
                &qa.cols(c0, n),
                y + c0 as u64 * y_stride as u64 * 4,
                y_stride,
                true,
                Some(gate + c0 as u64 * 4),
            )?;
            c0 += n;
        }
        Ok(())
    }

    /// Matvec mit 8-Bit-Aktivierungen (Integer-Skalarprodukt): y[c] (+)= W · x[c] fuer c < qa.ncols.
    /// Genauigkeit: Aktivierungen auf 8 Bit gerundet (siehe `docs/archiv/integration/ultar-infer.md` (Prüfung, Teil B)), schneller bei vielen Spalten.
    #[allow(clippy::too_many_arguments)]
    pub fn matvec_q(
        &self,
        rec: &mut Recorder,
        w: &WRef,
        m: u64,
        qa: &QAct,
        y: u64,
        y_stride: u32,
        accumulate: bool,
    ) -> VkResult<()> {
        if !self.has_q(w.ty) {
            return verr(format!("matvec_q: {:?} nicht unterstuetzt", w.ty));
        }
        if qa.k as u64 != w.ne[0] {
            return verr("matvec_q: K passt nicht");
        }
        check_k(w.ty, w.ne[0])?;
        let mc = self.maxcq;
        let use_x = !self.old_mvq && self.x_fits(w.ty, w.ne[0]);
        if !use_x && w.ty == GgmlType::Q6K {
            return verr(format!(
                "matvec_q: Q6_K mit K={} nicht unterstuetzt",
                w.ne[0]
            ));
        }
        let mut c0 = 0;
        while c0 < qa.ncols {
            let n = mc.min(qa.ncols - c0);
            let part = qa.cols(c0, n);
            if use_x {
                self.matvec_x(
                    rec,
                    w,
                    m,
                    &part,
                    y + c0 as u64 * y_stride as u64 * 4,
                    y_stride,
                    accumulate,
                    None,
                )?;
                c0 += n;
                continue;
            }
            let yc = y + c0 as u64 * y_stride as u64 * 4;
            self.matvec_q_old(rec, w, m, &part, yc, y_stride, accumulate)?;
            c0 += n;
        }
        Ok(())
    }

    /// Ein Teil von `matvec_q` auf dem aelteren Kern `mvq` (ohne x im gemeinsamen Speicher)
    #[allow(clippy::too_many_arguments)]
    fn matvec_q_old(
        &self,
        rec: &mut Recorder,
        w: &WRef,
        m: u64,
        part: &QAct,
        y: u64,
        y_stride: u32,
        accumulate: bool,
    ) -> VkResult<()> {
        let n = part.ncols;
        let r = if n >= 8 { 1 } else { self.rows };
        let k = self.get(
            Self::name("mvq", w.ty)?,
            self.sg * self.nsg,
            self.sg,
            &[n, r],
            64,
        )?;
        let p = Push::new()
            .u64(w.addr)
            .u64(part.q)
            .u64(part.d)
            .u64(part.s)
            .u64(y)
            .u32(w.ne[0] as u32)
            .u32(m as u32)
            .u32(w.row_bytes as u32)
            .u32(y_stride)
            .u32(accumulate as u32);
        rec.dispatch(&k, self.grid(m.div_ceil((self.nsg * r) as u64)), &p);
        Ok(())
    }

    /// Mehrere Matrizen mit demselben 8-Bit-x in EINEM Dispatch: y_i[c] (+)= W_i · x[c] fuer alle Eintraege.
    /// Formate Q8_0, Q4_K, Q5_K, Q6_K und F32 (F32-Gewichte × 8-Bit-x, fuer kleine Matrizen wie ssm_alpha/beta),
    /// gemischt erlaubt; alle mit K = qa.k; hoechstens 8 Eintraege und 8 Spalten je Aufruf (mehr → aufgeteilt).
    /// Die Eintragstabelle liegt in einem kleinen Geraetepuffer, den `Kernels` haelt (Aufzeichnung bleibt gueltig,
    /// solange `Kernels` lebt). Spart je weiterer Matrix einen Dispatch (Anlauf/Auslauf, siehe `docs/archiv/integration/ultar-infer.md` (Prüfung, Teil D)).
    pub fn matvec_multi(&self, rec: &mut Recorder, items: &[MvItem], qa: &QAct) -> VkResult<()> {
        if items.is_empty() {
            return Ok(());
        }
        if items.len() > 8 {
            for ch in items.chunks(8) {
                self.matvec_multi(rec, ch, qa)?;
            }
            return Ok(());
        }
        if qa.ncols > 8 {
            return self.matvec_multi_cols(rec, items, qa);
        }
        let (tab, wg0) = self.multi_table(items, qa)?;
        let tb = Buffer::new(&self.dev, (tab.len() * 4) as u64, MemKind::Device)?;
        tb.write(0, &tab)?;
        let kern = self.get(
            "mvm",
            self.sg * self.nsg,
            self.sg,
            &[qa.ncols, 1, 1, 1, qa.k],
            36,
        )?;
        let p = Push::new()
            .u64(tb.addr)
            .u64(qa.q)
            .u64(qa.d)
            .u64(qa.s)
            .u32(items.len() as u32);
        rec.dispatch(&kern, self.grid(wg0), &p);
        self.tables.borrow_mut().push(tb);
        Ok(())
    }

    /// Eintragstabelle fuer `mvm` (je Eintrag 12 u32) und Gesamtzahl der Arbeitsgruppen
    fn multi_table(&self, items: &[MvItem], qa: &QAct) -> VkResult<(Vec<u32>, u64)> {
        let k = qa.k as u64;
        let lpr = self.lanes_per_row(k);
        let rows_per_wg = self.nsg as u64 * (self.sg as u64 / lpr);
        let mut tab: Vec<u32> = Vec::with_capacity(items.len() * 12);
        let mut wg0 = 0u64;
        for it in items {
            let ty = match it.w.ty {
                GgmlType::Q8_0 => 0u32,
                GgmlType::Q4K => 1,
                GgmlType::Q5K => 2,
                GgmlType::Q6K => 3,
                GgmlType::F32 => 4,
                t => return verr(format!("matvec_multi: Format {t:?} nicht unterstuetzt")),
            };
            if it.w.ne[0] != k || !self.x_fits(it.w.ty, k) || (ty < 4 && !self.has_q(it.w.ty)) {
                return verr(format!(
                    "matvec_multi: K={} passt nicht (x: {k})",
                    it.w.ne[0]
                ));
            }
            tab.extend([
                it.w.addr as u32,
                (it.w.addr >> 32) as u32,
                it.y as u32,
                (it.y >> 32) as u32,
            ]);
            tab.extend([
                it.m as u32,
                it.w.row_bytes as u32,
                ty,
                it.y_stride,
                it.accumulate as u32,
                wg0 as u32,
                0,
                0,
            ]);
            wg0 += it.m.div_ceil(rows_per_wg);
        }
        Ok((tab, wg0))
    }

    /// `matvec_multi` mit mehr als 8 Spalten: in Gruppen zu 8 Spalten
    fn matvec_multi_cols(&self, rec: &mut Recorder, items: &[MvItem], qa: &QAct) -> VkResult<()> {
        let mut c0 = 0;
        while c0 < qa.ncols {
            let n = 8.min(qa.ncols - c0);
            let part: Vec<MvItem> = items
                .iter()
                .map(|it| MvItem {
                    y: it.y + c0 as u64 * it.y_stride as u64 * 4,
                    ..*it
                })
                .collect();
            self.matvec_multi(rec, &part, &qa.cols(c0, n))?;
            c0 += n;
        }
        Ok(())
    }
}
