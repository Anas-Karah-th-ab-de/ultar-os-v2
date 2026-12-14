//! Sparse-Attention von Qwen4 (QSA) auf der Grafik: Indexer je voller Schicht (`qsa.comp`), Auswahlmaske je
//! Spalte fuer `attn_part.comp`. Bis Budget + unvollstaendiger Block rechnet die Attention dicht; darunter
//! werden die Puffer gar nicht angelegt.

use super::super::layer::IdxW;
use super::{GpuModel, Opts, D, MAXN};
use crate::model::{LayerKind, ModelDesc, Qwen4Desc};
use crate::vk::kernels::{QsaAddr, QsaDims};
use crate::vk::{Buffer, Ctx, MemKind, Recorder, VkResult};

/// Puffer des Indexers: Schluessel/Query der Spalten, rohe und gepoolte Schluessel je volle Schicht,
/// Auswahlmaske und Wertungen je Spalte; dazu die festen Abmessungen
pub(super) struct QsaBufs {
    kr: Buffer,
    qi: Buffer,
    ik: Buffer,
    pk: Buffer,
    mask: Buffer,
    sc: Buffer,
    dims: QsaDims,
    ctx: u32,
}

impl QsaBufs {
    /// Puffer, wenn der Kontext ueber das Budget reicht (Versuch `ULTAR_QSA=off`: immer dicht)
    pub(super) fn for_model(
        ctx: &Ctx,
        desc: &ModelDesc,
        q: &Qwen4Desc,
        opts: &Opts,
    ) -> VkResult<Option<QsaBufs>> {
        let dense = q.idx_top_k + q.kpool.saturating_sub(1);
        let off = std::env::var("ULTAR_QSA").is_ok_and(|v| v == "off");
        if q.kpool == 0 || opts.ctx as usize <= dense || off {
            return Ok(None);
        }
        // dazu ein Platz fuer den MTP-Block (Spekulation)
        let n_full = desc
            .layers
            .iter()
            .filter(|l| l.kind == LayerKind::FullAttention)
            .count() as u64
            + opts.snapshots as u64;
        let (dim, heads, kp) = (q.idx_dim as u64, q.idx_heads as u64, q.kpool as u64);
        let n_ctx = opts.ctx;
        let pools = (n_ctx as u64).div_ceil(kp);
        let mw = 1 + (n_ctx as u64).div_ceil(32);
        let m = MAXN as u64;
        let buf = |b: u64| ctx.buffer(b.max(4), MemKind::Device);
        Ok(Some(QsaBufs {
            kr: buf(m * dim * 4)?,
            qi: buf(m * heads * dim * 4)?,
            ik: buf(n_full * n_ctx as u64 * dim * 4)?,
            pk: buf(n_full * pools * dim * 4)?,
            mask: buf(m * mw * 4)?,
            sc: buf(m * pools * 4)?,
            dims: QsaDims {
                n: 0,
                dim: dim as u32,
                heads: heads as u32,
                kp: kp as u32,
                top: (q.idx_top_k / q.kpool) as u32,
                nr: desc.rope.n_rot as u32 / 2,
                mw: mw as u32,
                spc: pools as u32,
                eps: desc.rms_eps,
            },
            ctx: n_ctx,
        }))
    }
}

impl GpuModel<'_> {
    /// Indexer einer vollen Schicht (Eingang xn) → (Adresse, Woerter je Spalte) der Auswahlmaske
    pub(super) fn rec_qsa(
        &self,
        rec: &mut Recorder,
        qs: &QsaBufs,
        ix: &IdxW,
        slot: u64,
        n: u32,
        pos: u64,
    ) -> VkResult<(u64, u32)> {
        let (b, d) = (&self.b, &qs.dims);
        rec.mark("Sparse-Attention (Indexer)");
        let xn = b.act.xn.addr;
        self.mv(rec, &ix.kp, xn, D, None, qs.kr.addr, d.dim, n, false)?;
        self.mv(
            rec,
            &ix.qp,
            xn,
            D,
            None,
            qs.qi.addr,
            d.heads * d.dim,
            n,
            false,
        )?;
        rec.barrier();
        let a = QsaAddr {
            kr: qs.kr.addr,
            qi: qs.qi.addr,
            ik: qs.ik.addr + slot * qs.ctx as u64 * d.dim as u64 * 4,
            pk: qs.pk.addr + slot * d.spc as u64 * d.dim as u64 * 4,
            kn: ix.kn.addr,
            qn: ix.qn.addr,
            rope: b.mem.rope.addr,
            pos,
            mask: qs.mask.addr,
            sc: qs.sc.addr,
        };
        let dims = QsaDims { n, ..*d };
        for op in 0..3 {
            self.k.qsa(rec, op, &a, &dims)?;
            rec.barrier();
        }
        Ok((qs.mask.addr, d.mw))
    }
}
