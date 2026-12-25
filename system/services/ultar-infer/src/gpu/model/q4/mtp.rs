//! MTP-Block von Qwen4 (`blk.<n_layer>`, `nextn.*`) fuer die Spekulation: Eingang je Strom
//! eh_proj · [enorm(emb(t)) | hnorm(h_s)] mit h = breiter Residualstrom (hc·D) des Hauptmodells bzw. des vorigen
//! Entwurfsschritts; eine volle Schicht mit HC (eigener KV- und Indexer-Platz); der breite Ausgang ist das h des
//! naechsten Schritts (hmtp); Kopf ueber den eigenen HC-Mischer `nextn.hc_head_*`. Wie llama.cpp `graph_mtp`.

use super::super::layer::LayerW;
use super::super::{GpuModel, WIDE};
use super::{layer_w, mix_w, HcW, LayerHc, Q4Gpu, D, MAXN};
use crate::model::{LayerKind, ModelDesc};
use crate::vk::kernels::RowsPar;
use crate::vk::{Buffer, CopyRegion, MemKind, Recorder, VkError, VkResult, WRef, Weights};

/// Gewichte des MTP-Blocks von Qwen4
pub(crate) struct Q4Mtp {
    layer: LayerW,
    hcs: LayerHc,
    eh: WRef,
    enorm: WRef,
    hnorm: WRef,
    head: HcW,
    /// [Spalte][Strom][enorm | hnorm]
    cat: Buffer,
}

impl Q4Mtp {
    pub(crate) fn new(m: &GpuModel, w: &Weights) -> VkResult<Q4Mtp> {
        let g = m.g;
        let q =
            m.io.q4
                .as_ref()
                .ok_or_else(|| VkError("kein Qwen4".into()))?;
        let il = m.layers.len();
        let err = |e: crate::model::ModelError| VkError(e.to_string());
        let hc = q.hc as usize;
        let l = ModelDesc::layer_q4(g, il, LayerKind::FullAttention, hc).map_err(err)?;
        let mut n = m.n_layers();
        let mix = mix_w(w, &l, &mut n)?;
        let p = format!("blk.{il}.nextn.");
        let t = |s: &str| {
            w.get(g, &format!("{p}{s}"))
                .ok_or_else(|| VkError(format!("Tensor {p}{s} fehlt")))
        };
        let head = ModelDesc::hc_mix(g, &format!("{p}hc_head"), hc).map_err(err)?;
        Ok(Q4Mtp {
            hcs: Q4Gpu::layer_w(w, &l)?,
            layer: layer_w(w, &l, mix)?,
            eh: t("eh_proj.weight")?,
            enorm: t("enorm.weight")?,
            hnorm: t("hnorm.weight")?,
            head: HcW::new(w, &head)?,
            cat: m.ctx.buffer(
                m.shape.cols as u64 * hc as u64 * 2 * D as u64 * 4,
                MemKind::Device,
            )?,
        })
    }

    pub(crate) fn layer(&self) -> &LayerW {
        &self.layer
    }
}

impl GpuModel<'_> {
    /// MTP-Block ueber n Spalten (Token `ids`, breite Zustaende `h`, Position st[2]); Entwurf → `dst` (ueber
    /// den Teilkopf `sub` = (Matrix, Index → Token-ID) oder die ersten `rows` Zeilen des Ausgabekopfs),
    /// breiter Ausgang der letzten Spalte → hmtp; st[2] += n
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn rec_q4_mtp(
        &self,
        rec: &mut Recorder,
        mt: &Q4Mtp,
        ids: u64,
        h: u64,
        n: u32,
        dst: u64,
        sub: Option<(&WRef, u64)>,
        rows: u32,
    ) -> VkResult<()> {
        let q = self
            .io
            .q4
            .as_ref()
            .ok_or_else(|| VkError("kein Qwen4".into()))?;
        let mpos = self.b.io.st.addr + 8;
        self.rec_q4_mtp_input(rec, q, mt, ids, h, n)?;
        self.rec_q4_layer(rec, q, &mt.layer, &mt.hcs, n, None, mpos, false)?;
        self.rec_hc_post(rec, q, &mt.hcs.1, n)?;
        let (b, wd) = (&self.b, (q.hc * D) as u64 * 4);
        let res = q.bufs.res.addr + (n as u64 - 1) * wd;
        rec.mark("MTP");
        let reg = [CopyRegion {
            src_offset: (n as u64 - 1) * wd,
            dst_offset: 0,
            size: wd,
        }];
        rec.copy(&q.bufs.res, &b.io.hmtp, &reg)?;
        self.rec_hc_mix(rec, q, &mt.head, res, 1, b.act.xn.addr, None)?;
        let nv = |w: &WRef| w.ne[1] as u32;
        match sub {
            Some((w, table)) => {
                self.head_matvec(rec, w, None, 1, nv(w))?;
                rec.barrier();
                let sc = b.io.scratch.addr;
                self.k
                    .argmax(rec, b.io.logits.addr, nv(w), nv(w), 1, sc, dst)?;
                rec.barrier();
                self.s.map_id(rec, dst, table)?;
            }
            None => {
                self.head_matvec(rec, &self.output, None, 1, rows)?;
                rec.barrier();
                let sc = b.io.scratch.addr;
                self.k
                    .argmax(rec, b.io.logits.addr, rows, rows, 1, sc, dst)?;
            }
        }
        rec.barrier();
        let io = &b.io;
        self.s
            .advance(rec, mpos, io.tok.addr, io.out_ids.addr, io.acc.addr, n, 0)?;
        rec.barrier();
        Ok(())
    }

    /// Eingang: Einbettung (ohne Tokenverlauf), je Strom [enorm(e) | hnorm(h_s)], eh_proj → Residualstroeme
    #[allow(clippy::too_many_arguments)]
    fn rec_q4_mtp_input(
        &self,
        rec: &mut Recorder,
        q: &Q4Gpu,
        mt: &Q4Mtp,
        ids: u64,
        h: u64,
        n: u32,
    ) -> VkResult<()> {
        let (k, b, eps) = (&self.k, &self.b, self.eps);
        let (x, cat, res) = (b.act.x.addr, mt.cat.addr, q.bufs.res.addr);
        let emb = &self.io.emb;
        rec.mark("MTP");
        let none = RowsPar::default();
        let th = q.ple.th_addr();
        let mpos = b.io.st.addr + 8;
        let rowb = emb.row_bytes as u32;
        k.q4_rows(rec, 2, emb.addr, ids, th, mpos, x, D, n, D, rowb, none)?;
        rec.barrier();
        let row = 2 * D;
        for s in 0..q.hc {
            let y = cat + (s * row) as u64 * 4;
            k.rmsnorm(
                rec,
                x,
                D,
                Some((mt.enorm.addr, D)),
                y,
                q.hc * row,
                D,
                n,
                eps,
            )?;
        }
        let y = cat + D as u64 * 4;
        k.rmsnorm_grouped(rec, h, D, mt.hnorm.addr, q.hc, y, row, D, n * q.hc, eps)?;
        rec.barrier();
        // Spalten und Stroeme liegen hintereinander: jeder Strom ist fuer die Matrix eine Spalte
        let (all, most) = (n * q.hc, if n > MAXN { WIDE } else { q.hc });
        for c0 in (0..all).step_by(most as usize) {
            let xc = cat + (c0 * row) as u64 * 4;
            let yc = res + (c0 * D) as u64 * 4;
            let nc = most.min(all - c0);
            if n > MAXN {
                self.wide_mul(rec, &mt.eh, (xc, row), (yc, D), nc)?;
            } else {
                self.mv(rec, &mt.eh, xc, row, None, yc, D, nc, false)?;
            }
        }
        rec.barrier();
        Ok(())
    }
}
