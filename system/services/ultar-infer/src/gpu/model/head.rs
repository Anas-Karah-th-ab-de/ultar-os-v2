//! Ausgabekopf, Aufzeichnung eines Blocks (Embedding, Schichten, Kopf, Schrittzaehler) und der MTP-Block.

use super::layer::{FullW, LayerW, Mix};
use super::{mtp_h_raw, wget, GpuModel, Key, Out, ADV_HM, ADV_SKIP, ADV_SNAP, ADV_VOUT, D, MAXN};
use crate::vk::kernels_seq::SeqKernels;
use crate::vk::{EltOp, QAct, Recorder, VkError, VkResult, WRef, Weights};

impl GpuModel<'_> {
    /// Ausgabekopf: x (nc Spalten ab `xa`) → Norm (`norm`) → `xn` → Logits (erste `rows` Zeilen) → Argmax → `dst`
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn rec_head_ex(
        &self,
        rec: &mut Recorder,
        xa: u64,
        norm: &WRef,
        out: &WRef,
        nc: u32,
        rows: u32,
        dst: u64,
    ) -> VkResult<()> {
        let (k, b) = (&self.k, &self.b);
        rec.mark("Ausgabekopf + Argmax");
        let q = self.head_norm(rec, xa, norm, nc)?;
        rec.barrier();
        self.head_matvec(rec, out, q, nc, rows)?;
        rec.barrier();
        k.argmax(
            rec,
            b.io.logits.addr,
            rows,
            rows,
            nc,
            b.io.scratch.addr,
            dst,
        )?;
        rec.barrier();
        Ok(())
    }

    /// Endnorm von nc Spalten ab `xa` nach xn (bei `q8` zugleich 8-Bit-Aktivierungen nach qx)
    fn head_norm(
        &self,
        rec: &mut Recorder,
        xa: u64,
        norm: &WRef,
        nc: u32,
    ) -> VkResult<Option<QAct>> {
        let (k, b) = (&self.k, &self.b);
        Ok(if self.opts.q8 {
            Some(k.rmsnorm_q(
                rec,
                xa,
                D,
                Some((norm.addr, D)),
                Some((b.act.xn.addr, D)),
                D,
                nc,
                self.eps,
                b.act.qx.addr,
            )?)
        } else {
            k.rmsnorm(
                rec,
                xa,
                D,
                Some((norm.addr, D)),
                b.act.xn.addr,
                D,
                D,
                nc,
                self.eps,
            )?;
            None
        })
    }

    /// Logits (erste `rows` Zeilen von `out`) aus xn bzw. den 8-Bit-Aktivierungen
    pub(super) fn head_matvec(
        &self,
        rec: &mut Recorder,
        out: &WRef,
        q: Option<QAct>,
        nc: u32,
        rows: u32,
    ) -> VkResult<()> {
        let (k, b) = (&self.k, &self.b);
        match q {
            Some(qa) if k.has_q(out.ty) && k.x_fits(out.ty, D as u64) => {
                k.matvec_q(rec, out, rows as u64, &qa, b.io.logits.addr, rows, false)?
            }
            _ if SeqKernels::has_f(out) => self.s.matvec_f(
                rec,
                out,
                rows as u64,
                b.act.xn.addr,
                D,
                b.io.logits.addr,
                rows,
                nc,
                false,
            )?,
            _ => k.matvec_ex(
                rec,
                out,
                rows as u64,
                b.act.xn.addr,
                D,
                b.io.logits.addr,
                rows,
                nc,
                false,
            )?,
        }
        Ok(())
    }

    /// Ausgabekopf fuer die Spalten c0..c0+nc (volles Vokabular)
    fn rec_head(&self, rec: &mut Recorder, c0: u32, nc: u32, dst: u64) -> VkResult<()> {
        let xa = self.b.act.x.addr + (c0 * D) as u64 * 4;
        self.rec_head_ex(
            rec,
            xa,
            &self.io.out_norm,
            &self.output,
            nc,
            self.n_vocab,
            dst,
        )
    }

    /// Zeichnet einen Block von n Spalten auf (Embedding aus tok[0..n] bis Schrittzaehler)
    pub fn record_block(&self, rec: &mut Recorder, key: Key) -> VkResult<()> {
        let n = key.n;
        if n == 0 || n > MAXN {
            return Err(VkError(format!("Blockgroesse {n} nicht in 1..{MAXN}")));
        }
        if self.io.q4.is_some() {
            return self.record_block_q4(rec, key);
        }
        self.rec_embedding(rec, n)?;
        let snap = key.adv & ADV_SNAP != 0;
        for l in &self.layers {
            self.rec_layer(rec, l, n, self.b.io.st.addr, snap)?;
        }
        self.rec_block_end(rec, key)
    }

    /// Einbettung der Token tok[0..n] → x (mit Barriere)
    pub(super) fn rec_embedding(&self, rec: &mut Recorder, n: u32) -> VkResult<()> {
        let b = &self.b;
        rec.mark("Embedding");
        self.k
            .embed(rec, &self.io.emb, b.io.tok.addr, b.act.x.addr, D, n)?;
        rec.barrier();
        Ok(())
    }

    /// Was nach den Schichten kommt: Endzustaende, Ausgabekopf, Schrittzaehler
    pub(super) fn rec_block_end(&self, rec: &mut Recorder, key: Key) -> VkResult<()> {
        let (b, n) = (&self.b, key.n);
        if key.adv & ADV_HM != 0 {
            self.rec_hm(rec, n)?;
        }
        let dst = if key.adv & ADV_VOUT != 0 {
            b.io.vout.addr
        } else {
            b.io.tok.addr
        };
        match key.out {
            Out::None => {}
            Out::Last => self.rec_head(rec, n - 1, 1, dst)?,
            // Pruefblock der Spekulation: nur das Argmax zaehlt, die Endzustaende liegen in hm
            Out::All => match &self.io.kopf {
                Some(kp) if key.adv & (ADV_HM | ADV_VOUT) == ADV_HM | ADV_VOUT => {
                    self.rec_kopf(rec, kp, n, dst)?
                }
                _ => self.rec_head(rec, 0, n, dst)?,
            },
        }
        if key.adv & ADV_SKIP == 0 {
            rec.mark("Schrittzaehler");
            self.s.advance(
                rec,
                b.io.st.addr,
                b.io.tok.addr,
                b.io.out_ids.addr,
                b.io.acc.addr,
                n,
                key.adv & 3,
            )?;
            rec.barrier();
        }
        Ok(())
    }

    /// Endzustand aller Spalten nach hm (normiert bzw. roh mit `ULTAR_MTP_H=raw`), Eingang des MTP-Blocks
    fn rec_hm(&self, rec: &mut Recorder, n: u32) -> VkResult<()> {
        let b = &self.b;
        if mtp_h_raw() {
            self.k.eltwise(
                rec,
                EltOp::Copy,
                b.act.x.addr,
                D,
                0,
                0,
                0,
                b.act.hm.addr,
                D,
                D,
                n,
                0.0,
            )?;
        } else {
            self.k.rmsnorm(
                rec,
                b.act.x.addr,
                D,
                Some((self.io.out_norm.addr, D)),
                b.act.hm.addr,
                D,
                D,
                n,
                self.eps,
            )?;
        }
        rec.barrier();
        Ok(())
    }

    /// MTP-Block (blk.<n_layer>): volle Attention mit eigenem KV-Platz (hinter den vollen Schichten) + MoE
    pub(crate) fn mtp_layer(&self, w: &Weights, il: usize) -> VkResult<LayerW> {
        if !self.opts.snapshots {
            return Err(VkError("MTP braucht Opts::snapshots".into()));
        }
        let g = self.g;
        let t = |s: &str| wget(g, w, &format!("blk.{il}.{s}"));
        Ok(LayerW {
            attn_norm: t("attn_norm.weight")?,
            post_norm: t("post_attention_norm.weight")?,
            mix: Mix::Full(FullW {
                q: t("attn_q.weight")?,
                k: t("attn_k.weight")?,
                v: t("attn_v.weight")?,
                o: t("attn_output.weight")?,
                qn: t("attn_q_norm.weight")?,
                kn: t("attn_k_norm.weight")?,
                slot: self.shape.n_full,
                idx: None,
            }),
            router: t("ffn_gate_inp.weight")?,
            gate_exps: t("ffn_gate_exps.weight")?,
            up_exps: t("ffn_up_exps.weight")?,
            down_exps: t("ffn_down_exps.weight")?,
            sh_gate: t("ffn_gate_shexp.weight")?,
            sh_up: t("ffn_up_shexp.weight")?,
            sh_down: t("ffn_down_shexp.weight")?,
            sh_inp: t("ffn_gate_inp_shexp.weight")?,
        })
    }
}
