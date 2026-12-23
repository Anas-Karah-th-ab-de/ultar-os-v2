//! Sparse-Attention von Qwen4 (QSA) auf der Grafik: Indexer je voller Schicht (`qsa.comp`), Auswahlliste je
//! Spalte fuer `attn_part.comp`. Bis Budget + unvollstaendiger Block rechnet die Attention dicht; darunter
//! werden die Puffer gar nicht angelegt.

use super::super::layer::IdxW;
use super::{GpuModel, Opts, D, MAXN};
use crate::model::{LayerKind, ModelDesc, Qwen4Desc};
use crate::vk::kernels::{QsaAddr, QsaDims};
use crate::vk::{Buffer, Ctx, MemKind, Recorder, VkError, VkResult};

/// Puffer des Indexers: Schluessel/Query der Spalten, rohe und gepoolte Schluessel je volle Schicht,
/// Auswahlliste und Wertungen je Spalte; dazu die festen Abmessungen
pub(crate) struct QsaBufs {
    kr: Buffer,
    qi: Buffer,
    /// Ring der rohen Schluessel (Teil des Sicherungspunkts: der angefangene Block haengt daran)
    pub(crate) ik: Buffer,
    pk: Buffer,
    sel: Buffer,
    sc: Buffer,
    dims: QsaDims,
}

/// Positionen im Ring der rohen Schluessel: ein Block von MAXN Spalten, ein Ruecksprung der Spekulation und der
/// angefangene Pool-Block passen hinein; Vielfaches jeder Blockgroesse, die eine Zweierpotenz ist
const RING: u32 = 64;

/// Hoechstens gewaehlte Positionen je Spalte (Budget und angefangener Block); `None`: die Attention ist immer
/// dicht (kein Indexer, Kontext im Budget oder Versuch `ULTAR_QSA=off`)
pub(in crate::gpu::model) fn most_cells(desc: &ModelDesc, opts: &Opts) -> Option<u32> {
    let q = desc.q4.as_ref()?;
    let most = q.idx_top_k + q.kpool.saturating_sub(1);
    let off = std::env::var("ULTAR_QSA").is_ok_and(|v| v == "off");
    (q.kpool != 0 && opts.ctx as usize > most && !off).then_some(most as u32)
}

impl QsaBufs {
    /// Puffer, wenn der Kontext ueber das Budget reicht (Versuch `ULTAR_QSA=off`: immer dicht)
    pub(super) fn for_model(
        ctx: &Ctx,
        desc: &ModelDesc,
        q: &Qwen4Desc,
        opts: &Opts,
    ) -> VkResult<Option<QsaBufs>> {
        let Some(most) = most_cells(desc, opts) else {
            return Ok(None);
        };
        if !(RING as usize).is_multiple_of(q.kpool) {
            return Err(VkError(format!(
                "Indexer-Block {} passt nicht in den Ring",
                q.kpool
            )));
        }
        // die Wertung (`qsa.comp`, op 2) ist fuer diese Abmessungen ausgerollt
        if q.idx_heads != 4 || q.idx_dim != 128 {
            return Err(VkError(format!(
                "Indexer mit {} Koepfen zu {} wird nicht unterstuetzt",
                q.idx_heads, q.idx_dim
            )));
        }
        // dazu ein Platz fuer den MTP-Block (Spekulation)
        let n_full = desc
            .layers
            .iter()
            .filter(|l| l.kind == LayerKind::FullAttention)
            .count() as u64
            + opts.snapshots as u64;
        let (dim, heads, kp) = (q.idx_dim as u64, q.idx_heads as u64, q.kpool as u64);
        let pools = (opts.ctx as u64).div_ceil(kp);
        let mw = 1 + most as u64;
        let m = MAXN as u64;
        let buf = |b: u64| ctx.buffer(b.max(4), MemKind::Device);
        Ok(Some(QsaBufs {
            kr: buf(m * dim * 4)?,
            qi: buf(m * heads * dim * 4)?,
            ik: buf(n_full * RING as u64 * dim * 4)?,
            pk: buf(n_full * pools * dim * 4)?,
            sel: buf(m * mw * 4)?,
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
                ring: RING,
            },
        }))
    }
}

impl QsaBufs {
    /// Gepoolte Schluessel mit Zufallswerten fuellen, wie nach einem langen Prompt (`bench --pos`)
    pub(crate) fn fill(&self) -> VkResult<()> {
        const PART: usize = 1 << 20;
        let mut x = 0x9e37_79b9_7f4a_7c15u64;
        let mut part = vec![0f32; PART];
        for at in (0..self.pk.size as usize).step_by(PART * 4) {
            for v in &mut part {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                *v = (x >> 40) as f32 / (1u32 << 23) as f32 - 1.0;
            }
            let n = PART.min((self.pk.size as usize - at) / 4);
            self.pk.write(at, &part[..n])?;
        }
        Ok(())
    }
}

impl GpuModel<'_> {
    /// Indexer einer vollen Schicht (Eingang xn) → (Adresse, Woerter je Spalte) der Auswahlliste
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
            ik: qs.ik.addr + slot * d.ring as u64 * d.dim as u64 * 4,
            pk: qs.pk.addr + slot * d.spc as u64 * d.dim as u64 * 4,
            kn: ix.kn.addr,
            qn: ix.qn.addr,
            rope: b.mem.rope.addr,
            pos,
            sel: qs.sel.addr,
            sc: qs.sc.addr,
        };
        let dims = QsaDims { n, ..*d };
        for op in 0..4 {
            self.k.qsa(rec, op, &a, &dims)?;
            rec.barrier();
        }
        Ok((qs.sel.addr, d.mw))
    }
}
