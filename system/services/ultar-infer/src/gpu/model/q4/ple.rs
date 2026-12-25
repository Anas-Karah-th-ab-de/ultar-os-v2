//! N-Gramm-Einbettung (PLE) von Qwen4 auf der Grafik: Tabelle in eigenen Geraetepuffern (ganze Zeilen je
//! Puffer), Token-Einbettung und N-Gramm-Zeilen per Hash (`q4rows.comp`), Gate und Conv mit Verlauf
//! (`ple.comp`).

use super::{dev, wr, GpuModel, Opts, Q4Gpu, D, PD, SNAPN};
use crate::gguf::Gguf;
use crate::model::{PleLayer, Qwen4Desc};
use crate::vk::kernels::RowsPar;
use crate::vk::{Buffer, CopyRegion, Ctx, MemKind, Recorder, VkError, VkResult, WRef, Weights};

/// Groesstes Fenster der N-Gramm-Tabelle (Bytes)
const WIN_MAX: u64 = 1 << 30;

/// Gewichte der N-Gramm-Einbettung einer Schicht
pub(crate) struct PleW {
    key: WRef,
    value: WRef,
    nk: WRef,
    nq: WRef,
    nc: WRef,
    conv: WRef,
}

impl PleW {
    pub(super) fn new(w: &Weights, p: &PleLayer) -> VkResult<PleW> {
        Ok(PleW {
            key: wr(w, &p.key)?,
            value: wr(w, &p.value)?,
            nk: wr(w, &p.norm_key)?,
            nq: wr(w, &p.norm_query)?,
            nc: wr(w, &p.norm_conv)?,
            conv: wr(w, &p.conv1d)?,
        })
    }
}

/// Zwischenwerte je Spalte: Einbettung, Schluessel, Wert, Normen, Gate-Ausgang, Conv-Eingang
struct PleBufs {
    pe: Buffer,
    pk: Buffer,
    pv: Buffer,
    pkn: Buffer,
    pqn: Buffer,
    pg: Buffer,
    pnd: Buffer,
}

/// Tabelle, Parameter und Zustaende der N-Gramm-Einbettung
pub(crate) struct PleGpu {
    rp: RowsPar,
    /// Kopfdimension (0: Modell ohne PLE) und Bytes je Zeile
    k: u32,
    rowb: u32,
    kern: u32,
    dil: u32,
    bufs: PleBufs,
    /// Tokenverlauf je Position (u32)
    th: Buffer,
    /// Verlauf der Conv [(kern-1)·dil][hc·D]
    pub(crate) st: Buffer,
    /// Verlauf nach jeder Spalte (nur mit Spekulation): [SNAPN][(kern-1)·dil][hc·D]
    hist: Option<Buffer>,
    _par: Buffer,
    win: Buffer,
    _tab: Vec<Buffer>,
}

impl PleGpu {
    pub(super) fn new(
        ctx: &Ctx,
        g: &Gguf,
        q: &Qwen4Desc,
        opts: &Opts,
        cols: u32,
    ) -> VkResult<PleGpu> {
        let wd = q.hc as u64 * D as u64;
        let (tab, win, rp, k, rowb) = Self::table(ctx, g, q)?;
        let kern = q.ple_conv_kernel.max(1) as u32;
        let dil = q.ple_ngram as u32;
        let st_len = (kern as u64 - 1) * dil as u64 * wd;
        let mut par: Vec<u64> = q.ple_multipliers.clone();
        par.extend(&q.ple_vocab);
        par.extend(&q.ple_offsets);
        par.push(0);
        let parb = ctx.buffer(par.len() as u64 * 8, MemKind::Device)?;
        parb.write(0, &par)?;
        Ok(PleGpu {
            rp: RowsPar {
                par: parb.addr,
                ..rp
            },
            k,
            rowb,
            kern,
            dil,
            bufs: PleBufs {
                pe: dev(ctx, PD as u64, cols)?,
                pk: dev(ctx, wd, cols)?,
                pv: dev(ctx, D as u64, cols)?,
                pkn: dev(ctx, wd, cols)?,
                pqn: dev(ctx, wd, cols)?,
                pg: dev(ctx, wd, cols)?,
                pnd: dev(ctx, wd, cols)?,
            },
            th: ctx.buffer((opts.ctx as u64 + cols as u64) * 4, MemKind::Device)?,
            st: ctx.buffer(st_len.max(1) * 4, MemKind::Device)?,
            hist: match opts.snapshots {
                true => Some(ctx.buffer(st_len.max(1) * 4 * SNAPN as u64, MemKind::Device)?),
                false => None,
            },
            _par: parb,
            win,
            _tab: tab,
        })
    }

    /// Tabelle in Geraetepuffer zu je hoechstens `max_buffer` Bytes (ganze Zeilen), Fensteradressen
    #[allow(clippy::type_complexity)]
    fn table(
        ctx: &Ctx,
        g: &Gguf,
        q: &Qwen4Desc,
    ) -> VkResult<(Vec<Buffer>, Buffer, RowsPar, u32, u32)> {
        let Some(t) = &q.ple_table else {
            let win = ctx.buffer(8, MemKind::Device)?;
            return Ok((Vec::new(), win, RowsPar::default(), 0, 0));
        };
        let heads = ((q.ple_ngram - 1) * q.ple_heads_per_ngram) as u32;
        if heads as u64 * t.n_in() as u64 != PD as u64 || q.ple_ngram > 8 {
            return Err(VkError("PLE-Abmessungen nicht unterstuetzt".into()));
        }
        let (rows, rowb) = (t.n_out(), t.row_bytes());
        let info = ctx.info();
        // Fenster hoechstens 1 GiB: Mesa legt um den Puffer noch Ausrichtung an, und der Ultar-Kern nimmt
        // Grafikpuffer nur bis 4 GiB (Beelink 14.12.: Fenster an der Vulkan-Grenze → 4 GiB + 16 MiB abgelehnt)
        let cap = info.max_buffer.min(info.max_alloc).min(WIN_MAX);
        let rpw = (cap as usize / rowb).min(rows).min(u32::MAX as usize);
        let (mut tab, mut addrs) = (Vec::new(), Vec::<u64>::new());
        let mut r0 = 0;
        while r0 < rows {
            let nr = rpw.min(rows - r0);
            let b = ctx.buffer((nr * rowb) as u64, MemKind::Device)?;
            let s = t.offset + r0 * rowb;
            b.write(0, &g.map[s..s + nr * rowb])?;
            addrs.push(b.addr);
            tab.push(b);
            r0 += nr;
        }
        let win = ctx.buffer(addrs.len() as u64 * 8, MemKind::Device)?;
        win.write(0, &addrs)?;
        let rp = RowsPar {
            heads,
            ngram: q.ple_ngram as u32,
            per: q.ple_heads_per_ngram as u32,
            eos: q.ple_eos,
            rpw: rpw as u32,
            par: 0,
        };
        Ok((tab, win, rp, t.n_in() as u32, rowb as u32))
    }
}

impl PleGpu {
    /// Adresse des Tokenverlaufs (der MTP-Block liest seine Einbettung ohne ihn zu schreiben)
    pub(super) fn th_addr(&self) -> u64 {
        self.th.addr
    }
}

impl GpuModel<'_> {
    /// Verlauf der N-Gramm-Conv auf die Sicherung der Spalte c setzen (Ruecksprung der Spekulation)
    pub(crate) fn rec_ple_rollback(&self, rec: &mut Recorder, c: u32) -> VkResult<()> {
        let Some(p) = self.io.q4.as_ref().map(|q| &q.ple) else {
            return Ok(());
        };
        let Some(h) = &p.hist else {
            return Err(VkError("Sicherung der PLE-Zustaende fehlt".into()));
        };
        let reg = [CopyRegion {
            src_offset: c as u64 * p.st.size,
            dst_offset: 0,
            size: p.st.size,
        }];
        rec.copy(h, &p.st, &reg)?;
        Ok(())
    }

    /// Token-Einbettung (schreibt den Tokenverlauf), hc Kopien in die Stroeme, N-Gramm-Zeilen
    pub(crate) fn rec_q4_rows(&self, rec: &mut Recorder, q: &Q4Gpu, n: u32) -> VkResult<()> {
        let (b, p) = (&self.b, &q.ple);
        let (tok, pos) = (b.io.tok.addr, b.io.st.addr);
        rec.mark("Embedding");
        let emb = &self.io.emb;
        let rowb = emb.row_bytes as u32;
        let x = b.act.x.addr;
        let none = RowsPar::default();
        self.k.q4_rows(
            rec, 0, emb.addr, tok, p.th.addr, pos, x, D, n, D, rowb, none,
        )?;
        rec.barrier();
        let dm = Self::hc_dims(q, &q.head, n);
        let res = q.bufs.res.addr;
        self.k
            .hc(rec, crate::vk::kernels::HcOp::Init, x, 0, res, dm, 0.0)?;
        if p.k > 0 {
            let pe = p.bufs.pe.addr;
            self.k.q4_rows(
                rec, 1, p.win.addr, tok, p.th.addr, pos, pe, PD, n, p.k, p.rowb, p.rp,
            )?;
        }
        rec.barrier();
        Ok(())
    }

    /// N-Gramm-Einbettung einer Schicht auf den Residualstrom
    pub(super) fn rec_ple(
        &self,
        rec: &mut Recorder,
        q: &Q4Gpu,
        w: &PleW,
        n: u32,
        snap: bool,
    ) -> VkResult<()> {
        let (k, p, eps) = (&self.k, &q.ple, self.eps);
        let (pb, wd, rows) = (&p.bufs, q.hc * D, n * q.hc);
        let res = q.bufs.res.addr;
        rec.mark("PLE");
        self.wide_ready(rec, (pb.pe.addr, PD), PD, n)?;
        self.mv_cols(rec, &w.key, pb.pe.addr, (pb.pk.addr, wd), n)?;
        self.mv_cols(rec, &w.value, pb.pe.addr, (pb.pv.addr, D), n)?;
        rec.barrier();
        k.rmsnorm_grouped(
            rec,
            pb.pk.addr,
            D,
            w.nk.addr,
            q.hc,
            pb.pkn.addr,
            D,
            D,
            rows,
            eps,
        )?;
        k.rmsnorm_grouped(rec, res, D, w.nq.addr, q.hc, pb.pqn.addr, D, D, rows, eps)?;
        rec.barrier();
        let gate = [pb.pkn.addr, pb.pqn.addr, pb.pv.addr, 0, pb.pg.addr, 0];
        k.ple(rec, 0, gate, n, D, q.hc, p.kern, p.dil)?;
        rec.barrier();
        k.rmsnorm_grouped(
            rec,
            pb.pg.addr,
            D,
            w.nc.addr,
            q.hc,
            pb.pnd.addr,
            D,
            D,
            rows,
            eps,
        )?;
        rec.barrier();
        let hist = match (&p.hist, snap) {
            (Some(h), true) => h.addr,
            _ => 0,
        };
        let conv = [pb.pnd.addr, pb.pg.addr, p.st.addr, w.conv.addr, res, hist];
        k.ple(rec, 1, conv, n, D, q.hc, p.kern, p.dil)?;
        rec.barrier();
        Ok(())
    }
}
