//! Normen, elementweise Operationen, Embedding, Argmax, Bandbreiten-Lesen.

use super::*;

impl Kernels {
    /// RMSNorm je Zeile (rows Zeilen à n Werte); `w` = f32-Gewicht der Laenge `wn` (Index i % wn).
    /// Fuer Normen je Kopf: rows = Spalten·Koepfe, n = wn = Kopfgroesse.
    #[allow(clippy::too_many_arguments)]
    pub fn rmsnorm(
        &self,
        rec: &mut Recorder,
        x: u64,
        x_stride: u32,
        w: Option<(u64, u32)>,
        y: u64,
        y_stride: u32,
        n: u32,
        rows: u32,
        eps: f32,
    ) -> VkResult<()> {
        self.norm(rec, x, x_stride, w, y, y_stride, n, rows, eps, false)
    }

    /// L2-Norm je Zeile: y = x / max(‖x‖, eps) [· w]
    #[allow(clippy::too_many_arguments)]
    pub fn l2norm(
        &self,
        rec: &mut Recorder,
        x: u64,
        x_stride: u32,
        y: u64,
        y_stride: u32,
        n: u32,
        rows: u32,
        eps: f32,
    ) -> VkResult<()> {
        self.norm(rec, x, x_stride, None, y, y_stride, n, rows, eps, true)
    }

    #[allow(clippy::too_many_arguments)]
    fn norm(
        &self,
        rec: &mut Recorder,
        x: u64,
        x_stride: u32,
        w: Option<(u64, u32)>,
        y: u64,
        y_stride: u32,
        n: u32,
        rows: u32,
        eps: f32,
        l2: bool,
    ) -> VkResult<()> {
        let local = if n >= 1024 { 256 } else { 64 };
        let kern = self.get("rmsnorm", local, 0, &[], 52)?;
        let (wa, wn) = w.unwrap_or((0, 1));
        let flags = (w.is_some() as u32) | ((l2 as u32) << 1);
        let p = Push::new()
            .u64(x)
            .u64(wa)
            .u64(y)
            .u32(n)
            .u32(rows)
            .u32(x_stride)
            .u32(y_stride)
            .u32(wn)
            .u32(flags)
            .f32(eps);
        rec.dispatch(&kern, self.grid(rows as u64), &p);
        Ok(())
    }

    /// Elementweise Operation auf rows × n; b[r][i] bei r*b_stride + i*b_inc
    #[allow(clippy::too_many_arguments)]
    pub fn eltwise(
        &self,
        rec: &mut Recorder,
        op: EltOp,
        a: u64,
        a_stride: u32,
        b: u64,
        b_stride: u32,
        b_inc: u32,
        y: u64,
        y_stride: u32,
        n: u32,
        rows: u32,
        f: f32,
    ) -> VkResult<()> {
        let kern = self.get("eltwise", self.local, 0, &[], 56)?;
        let p = Push::new()
            .u64(a)
            .u64(b)
            .u64(y)
            .u32(n)
            .u32(rows)
            .u32(a_stride)
            .u32(b_stride)
            .u32(y_stride)
            .u32(b_inc)
            .u32(op as u32)
            .f32(f);
        let total = n as u64 * rows as u64;
        rec.dispatch(&kern, self.grid(total.div_ceil(self.local as u64)), &p);
        Ok(())
    }

    /// Dichte Kurzform: y = op(a, b) auf `n` Werten
    pub fn elt(
        &self,
        rec: &mut Recorder,
        op: EltOp,
        a: u64,
        b: u64,
        y: u64,
        n: u32,
    ) -> VkResult<()> {
        self.eltwise(rec, op, a, 0, b, 0, 1, y, 0, n, 1, 0.0)
    }

    /// Embedding-Zeilen (Q8_0): y[c] = emb[ids[c]] fuer c < ncols, ids im Geraetespeicher
    pub fn embed(
        &self,
        rec: &mut Recorder,
        emb: &WRef,
        ids: u64,
        y: u64,
        y_stride: u32,
        ncols: u32,
    ) -> VkResult<()> {
        if emb.ty != GgmlType::Q8_0 {
            return verr(format!("Embedding {:?} nicht unterstuetzt", emb.ty));
        }
        let kern = self.get("embed_q8_0", self.local, 0, &[], 40)?;
        let n = emb.ne[0] as u32;
        let p = Push::new()
            .u64(emb.addr)
            .u64(ids)
            .u64(y)
            .u32(n)
            .u32(emb.row_bytes as u32)
            .u32(y_stride);
        rec.dispatch(&kern, [n.div_ceil(self.local), ncols, 1], &p);
        Ok(())
    }

    /// Werte je Abschnitt der Argmax-Stufe 1
    pub const ARGMAX_CHUNK: u32 = 4096;

    /// Bytes fuer den Zwischenpuffer von `argmax`
    pub fn argmax_scratch_bytes(n: u32, ncols: u32) -> u64 {
        n.div_ceil(Self::ARGMAX_CHUNK) as u64 * ncols as u64 * 8
    }

    /// Argmax je Spalte (n Werte, Abstand `stride`) → `out` (u32 [c]); zwei Stufen, Barriere dazwischen
    #[allow(clippy::too_many_arguments)]
    pub fn argmax(
        &self,
        rec: &mut Recorder,
        x: u64,
        stride: u32,
        n: u32,
        ncols: u32,
        scratch: u64,
        out: u64,
    ) -> VkResult<()> {
        let nch = n.div_ceil(Self::ARGMAX_CHUNK);
        let k1 = self.get("argmax1", self.local, 0, &[], 32)?;
        let p1 = Push::new()
            .u64(x)
            .u64(scratch)
            .u32(n)
            .u32(stride)
            .u32(Self::ARGMAX_CHUNK)
            .u32(nch);
        rec.dispatch(&k1, [nch, ncols, 1], &p1);
        rec.barrier();
        let k2 = self.get("argmax2", 64, 0, &[], 24)?;
        let p2 = Push::new().u64(scratch).u64(out).u32(nch);
        rec.dispatch(&k2, [ncols, 1, 1], &p2);
        Ok(())
    }

    /// Zweite Stufe von `argmax` über fertige Schlüssel (u64 [c][n]) → `out` (u32 [c])
    pub fn argmax_keys(
        &self,
        rec: &mut Recorder,
        keys: u64,
        n: u32,
        ncols: u32,
        out: u64,
    ) -> VkResult<()> {
        let k = self.get("argmax2", 64, 0, &[], 24)?;
        let p = Push::new().u64(keys).u64(out).u32(n);
        rec.dispatch(&k, [ncols, 1, 1], &p);
        Ok(())
    }

    /// Wahrscheinlichkeit des größten von n Logits (Softmax über diese n) → `out` (f32 [1]); zwei Stufen
    pub fn confidence(
        &self,
        rec: &mut Recorder,
        x: u64,
        n: u32,
        scratch: u64,
        out: u64,
    ) -> VkResult<()> {
        let nch = n.div_ceil(Self::ARGMAX_CHUNK);
        let k1 = self.get("conf1", self.local, 0, &[], 24)?;
        let p1 = Push::new()
            .u64(x)
            .u64(scratch)
            .u32(n)
            .u32(Self::ARGMAX_CHUNK);
        rec.dispatch(&k1, [nch, 1, 1], &p1);
        rec.barrier();
        let k2 = self.get("conf2", 64, 0, &[], 24)?;
        rec.dispatch(&k2, [1, 1, 1], &Push::new().u64(scratch).u64(out).u32(nch));
        Ok(())
    }

    /// Spitzenleistungs-Kern `peak` (MODE siehe `shaders/peak.comp`): `groups` × `local` Threads, `iters` Runden
    #[allow(clippy::too_many_arguments)]
    pub fn peak(
        &self,
        rec: &mut Recorder,
        mode: u32,
        buf: u64,
        mask16: u32,
        flag: u64,
        groups: u32,
        local: u32,
        iters: u32,
    ) -> VkResult<()> {
        let kern = self.get("peak", local, 16, &[mode], 24)?;
        let p = Push::new().u64(buf).u64(flag).u32(iters).u32(mask16);
        rec.dispatch(&kern, [groups, 1, 1], &p);
        Ok(())
    }

    /// Lesekern des Bandbreitentests (`n16` × 16 Byte ab `a`); `chunk16` = 0: Raster-Schritt,
    /// sonst zusammenhaengende Abschnitte je Arbeitsgruppe; `local` Threads (Subgruppe 16)
    #[allow(clippy::too_many_arguments)]
    pub fn bw_read(
        &self,
        rec: &mut Recorder,
        a: u64,
        n16: u64,
        flag: u64,
        groups: u32,
        chunk16: u32,
        local: u32,
    ) -> VkResult<()> {
        let kern = self.get("bw", local, 16, &[], 32)?;
        rec.dispatch(
            &kern,
            [groups, 1, 1],
            &Push::new().u64(a).u64(flag).u64(n16).u32(chunk16),
        );
        Ok(())
    }
}
