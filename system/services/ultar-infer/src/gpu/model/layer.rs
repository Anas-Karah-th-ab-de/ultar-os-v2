//! Schichten der Grafik-Rechnung: Gewichte je Schicht und Aufzeichnung (DeltaNet bzw. volle Attention, MoE).
//! Die Aufzeichnung ist in benannte Abschnitte zerlegt; Reihenfolge der Dispatches und Barrieren wie zuvor.

use super::{
    wget, GpuModel, CONV_BYTES, D, HD, MAXN, NH, NKV, NV, QG, QKV, SNAPN, SSM_BYTES, ZD,
};
use crate::gguf::Gguf;
use crate::model::{LayerKind, ModelDesc};
use crate::vk::kernels_seq::SeqKernels;
use crate::vk::{Buffer, QAct, Recorder, VkError, VkResult, WRef, Weights};

pub(crate) struct LinW {
    pub(crate) qkv: WRef,
    pub(crate) gate: WRef,
    pub(crate) alpha: WRef,
    pub(crate) beta: WRef,
    pub(crate) out: WRef,
    pub(crate) conv: WRef,
    pub(crate) dt: WRef,
    pub(crate) a: WRef,
    pub(crate) norm: WRef,
    pub(crate) slot: u64,
    /// Gate der Norm sigmoid (Qwen4) statt silu
    pub(crate) zsig: bool,
}

pub(crate) struct FullW {
    pub(crate) q: WRef,
    pub(crate) k: WRef,
    pub(crate) v: WRef,
    pub(crate) o: WRef,
    pub(crate) qn: WRef,
    pub(crate) kn: WRef,
    pub(crate) slot: u64,
    /// Qwen4: Indexer der Sparse-Attention
    pub(crate) idx: Option<IdxW>,
}

/// Indexer einer vollen Schicht (Qwen4)
pub(crate) struct IdxW {
    pub(crate) qp: WRef,
    pub(crate) kp: WRef,
    pub(crate) qn: WRef,
    pub(crate) kn: WRef,
}

pub(crate) enum Mix {
    Lin(LinW),
    Full(FullW),
}

pub(crate) struct LayerW {
    pub(crate) attn_norm: WRef,
    pub(crate) post_norm: WRef,
    pub(crate) mix: Mix,
    pub(crate) router: WRef,
    pub(crate) gate_exps: WRef,
    pub(crate) up_exps: WRef,
    pub(crate) down_exps: WRef,
    pub(crate) sh_gate: WRef,
    pub(crate) sh_up: WRef,
    pub(crate) sh_down: WRef,
    pub(crate) sh_inp: WRef,
}

/// Gewichte aller Hauptschichten; zaehlt lineare und volle Schichten (Plaetze fuer Zustaende bzw. KV)
pub(super) fn load_layers(
    g: &Gguf,
    w: &Weights,
    desc: &ModelDesc,
) -> VkResult<(Vec<LayerW>, u64, u64)> {
    let mut layers = Vec::new();
    let (mut n_lin, mut n_full) = (0u64, 0u64);
    for l in &desc.layers {
        let il = l.index;
        let t = |s: &str| wget(g, w, &format!("blk.{il}.{s}"));
        let mix = match l.kind {
            LayerKind::LinearAttention => {
                n_lin += 1;
                Mix::Lin(LinW {
                    qkv: t("attn_qkv.weight")?,
                    gate: t("attn_gate.weight")?,
                    alpha: t("ssm_alpha.weight")?,
                    beta: t("ssm_beta.weight")?,
                    out: t("ssm_out.weight")?,
                    conv: t("ssm_conv1d.weight")?,
                    dt: t("ssm_dt.bias")?,
                    a: t("ssm_a")?,
                    norm: t("ssm_norm.weight")?,
                    slot: n_lin - 1,
                    zsig: false,
                })
            }
            LayerKind::FullAttention => {
                n_full += 1;
                Mix::Full(FullW {
                    q: t("attn_q.weight")?,
                    k: t("attn_k.weight")?,
                    v: t("attn_v.weight")?,
                    o: t("attn_output.weight")?,
                    qn: t("attn_q_norm.weight")?,
                    kn: t("attn_k_norm.weight")?,
                    slot: n_full - 1,
                    idx: None,
                })
            }
        };
        layers.push(LayerW {
            attn_norm: t("attn_norm.weight")?,
            post_norm: t("post_attention_norm.weight")?,
            mix,
            router: t("ffn_gate_inp.weight")?,
            gate_exps: t("ffn_gate_exps.weight")?,
            up_exps: t("ffn_up_exps.weight")?,
            down_exps: t("ffn_down_exps.weight")?,
            sh_gate: t("ffn_gate_shexp.weight")?,
            sh_up: t("ffn_up_shexp.weight")?,
            sh_down: t("ffn_down_shexp.weight")?,
            sh_inp: t("ffn_gate_inp_shexp.weight")?,
        });
    }
    Ok((layers, n_lin, n_full))
}

impl GpuModel<'_> {
    /// x (f32, Abstand = k) auf 8 Bit quantisieren, falls eingeschaltet (mit Barriere)
    pub(crate) fn quant(
        &self,
        rec: &mut Recorder,
        x: u64,
        k: u32,
        n: u32,
        base: u64,
    ) -> VkResult<Option<QAct>> {
        if !self.opts.q8 {
            return Ok(None);
        }
        let q = self.k.quantize_x(rec, x, k, k, n, base)?;
        rec.barrier();
        Ok(Some(q))
    }

    /// Matvec ueber den 8-Bit-Weg (falls quantisiert und Format vorhanden) oder f32
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn mv(
        &self,
        rec: &mut Recorder,
        w: &WRef,
        x: u64,
        xs: u32,
        q: Option<&QAct>,
        y: u64,
        ys: u32,
        n: u32,
        acc: bool,
    ) -> VkResult<()> {
        match q {
            Some(qa)
                if self.k.has_q(w.ty) && self.k.x_fits(w.ty, w.ne[0]) && qa.k as u64 == w.ne[0] =>
            {
                self.k.matvec_q(rec, w, w.rows(), qa, y, ys, acc)
            }
            _ if SeqKernels::has_f(w) => self.s.matvec_f(rec, w, w.rows(), x, xs, y, ys, n, acc),
            _ => self.k.matvec_ex(rec, w, w.rows(), x, xs, y, ys, n, acc),
        }
    }

    /// RMSNorm x → xn (f32) und bei `q8` zugleich 8-Bit-Aktivierungen nach qx (ein Dispatch, Agent D); mit Barriere
    pub(super) fn norm_q(
        &self,
        rec: &mut Recorder,
        x: u64,
        w: u64,
        n: u32,
        q8: bool,
    ) -> VkResult<Option<QAct>> {
        let b = &self.b;
        let q = if q8 {
            Some(self.k.rmsnorm_q(
                rec,
                x,
                D,
                Some((w, D)),
                Some((b.act.xn.addr, D)),
                D,
                n,
                self.eps,
                b.act.qx.addr,
            )?)
        } else {
            self.k
                .rmsnorm(rec, x, D, Some((w, D)), b.act.xn.addr, D, D, n, self.eps)?;
            None
        };
        rec.barrier();
        Ok(q)
    }

    /// Byte-Versatz der Zustandssicherung (Schicht `slot`, Spalte `c`) in conv_hist bzw. ssm_hist
    pub fn hist_off(slot: u64, c: u32, conv: bool) -> u64 {
        let b = if conv { CONV_BYTES } else { SSM_BYTES };
        (slot * SNAPN as u64 + c as u64) * b
    }

    fn hist(&self, h: &Option<Buffer>, slot: u64, snap: bool, conv: bool) -> u64 {
        match h {
            Some(h) if snap => h.addr + Self::hist_off(slot, 0, conv),
            _ => 0,
        }
    }

    /// Zeichnet eine Schicht auf; `pos` = Geraeteadresse der Position (u32), `snap` = Zustaende je Spalte sichern
    pub(crate) fn rec_layer(
        &self,
        rec: &mut Recorder,
        l: &LayerW,
        n: u32,
        pos: u64,
        snap: bool,
    ) -> VkResult<()> {
        if snap && n > SNAPN {
            return Err(VkError(format!(
                "Zustandssicherung nur fuer <= {SNAPN} Spalten"
            )));
        }
        if n > MAXN {
            return self.rec_layer_wide(rec, l, n, pos);
        }
        let b = &self.b;
        rec.mark("Normen/Elementweise");
        let qx = self.norm_q(rec, b.act.x.addr, l.attn_norm.addr, n, self.opts.q8)?;
        match &l.mix {
            Mix::Lin(m) => self.rec_lin(rec, m, qx.as_ref(), n, snap)?,
            Mix::Full(m) => self.rec_full(rec, m, qx.as_ref(), n, pos, (0, 0))?,
        }
        rec.barrier();
        rec.mark("Normen/Elementweise");
        if self.opts.q8moe {
            return self.rec_moe_q(rec, l, n);
        }
        self.rec_moe(rec, l, n)
    }

    /// Gated DeltaNet: Projektionen, Conv, Schritt, Norm, Ausgang (+= x)
    pub(super) fn rec_lin(
        &self,
        rec: &mut Recorder,
        m: &LinW,
        qx: Option<&QAct>,
        n: u32,
        snap: bool,
    ) -> VkResult<()> {
        let b = &self.b;
        rec.mark("Matvec qkv/gate/alpha/beta");
        self.rec_lin_proj(rec, m, qx, n)?;
        rec.barrier();
        rec.mark("DeltaNet (Conv, Schritt, Norm)");
        self.rec_lin_step(rec, m, n, snap)?;
        let qo = self.quant(rec, b.act.o.addr, ZD, n, b.act.qo.addr)?;
        rec.mark("Matvec ssm_out/attn_output");
        self.mv(
            rec,
            &m.out,
            b.act.o.addr,
            ZD,
            qo.as_ref(),
            b.act.x.addr,
            D,
            n,
            true,
        )
    }

    /// qkv, gate (z), alpha, beta aus xn
    fn rec_lin_proj(
        &self,
        rec: &mut Recorder,
        m: &LinW,
        qx: Option<&QAct>,
        n: u32,
    ) -> VkResult<()> {
        let b = &self.b;
        let xn = b.act.xn.addr;
        self.mv(rec, &m.qkv, xn, D, qx, b.act.big.addr, QKV, n, false)?;
        self.mv(rec, &m.gate, xn, D, qx, b.act.z.addr, ZD, n, false)?;
        self.mv(rec, &m.alpha, xn, D, qx, b.act.ab.addr, 64, n, false)?;
        self.mv(rec, &m.beta, xn, D, qx, b.act.ab.addr + 128, 64, n, false)
    }

    /// Conv (mit Zustandssicherung), DeltaNet-Schritt, gated RMSNorm → o (mit Barrieren)
    pub(super) fn rec_lin_step(
        &self,
        rec: &mut Recorder,
        m: &LinW,
        n: u32,
        snap: bool,
    ) -> VkResult<()> {
        let (s, b, eps) = (&self.s, &self.b, self.eps);
        let hc = self.hist(&b.mem.conv_hist, m.slot, snap, true);
        let conv_state = b.mem.conv.addr + m.slot * CONV_BYTES;
        s.conv_step(
            rec,
            b.act.big.addr,
            QKV,
            m.conv.addr,
            conv_state,
            b.act.u.addr,
            QKV,
            hc,
            QKV,
            n,
        )?;
        rec.barrier();
        let st = b.mem.ssm.addr + m.slot * SSM_BYTES;
        let hs = self.hist(&b.mem.ssm_hist, m.slot, snap, false);
        s.dn_step(
            rec,
            b.act.u.addr,
            QKV,
            b.act.ab.addr,
            b.act.ab.addr + 128,
            64,
            m.dt.addr,
            m.a.addr,
            st,
            b.act.o.addr,
            ZD,
            hs,
            n,
            eps,
        )?;
        rec.barrier();
        s.gated_norm(
            rec,
            b.act.o.addr,
            ZD,
            b.act.z.addr,
            ZD,
            m.norm.addr,
            b.act.o.addr,
            ZD,
            NV,
            n,
            eps,
            m.zsig,
        )?;
        rec.barrier();
        Ok(())
    }

    /// Volle Attention: q/k/v, Norm + RoPE + KV, Softmax, Ausgang (+= x)
    pub(super) fn rec_full(
        &self,
        rec: &mut Recorder,
        m: &FullW,
        qx: Option<&QAct>,
        n: u32,
        pos: u64,
        mask: (u64, u32),
    ) -> VkResult<()> {
        let b = &self.b;
        rec.mark("Matvec q/k/v");
        let xn = b.act.xn.addr;
        self.mv(rec, &m.q, xn, D, qx, b.act.big.addr, QG, n, false)?;
        self.mv(rec, &m.k, xn, D, qx, b.act.kk.addr, NKV * HD, n, false)?;
        self.mv(rec, &m.v, xn, D, qx, b.act.vv.addr, NKV * HD, n, false)?;
        rec.barrier();
        rec.mark("Attention (Norm, RoPE, KV, Softmax)");
        self.rec_attn(rec, m, n, pos, mask)?;
        let qo = self.quant(rec, b.act.o.addr, ZD, n, b.act.qo.addr)?;
        rec.mark("Matvec ssm_out/attn_output");
        self.mv(
            rec,
            &m.o,
            b.act.o.addr,
            ZD,
            qo.as_ref(),
            b.act.x.addr,
            D,
            n,
            true,
        )
    }

    /// Norm, RoPE und KV-Eintrag (attn_prep), dann Attention ueber den KV-Cache → o (mit Barrieren)
    fn rec_attn(
        &self,
        rec: &mut Recorder,
        m: &FullW,
        n: u32,
        pos: u64,
        mask: (u64, u32),
    ) -> VkResult<()> {
        self.rec_attn_prep(rec, m, n, pos)?;
        rec.barrier();
        self.rec_attn_cols(rec, m, (0, n), pos, mask)?;
        rec.barrier();
        Ok(())
    }

    /// Plaetze der Schicht im KV-Cache (Key, Value)
    fn kv_slots(&self, m: &FullW) -> (u64, u64) {
        let b = &self.b.mem;
        let kvoff =
            m.slot * self.opts.ctx as u64 * (NKV * HD) as u64 * if self.opts.kv32 { 4 } else { 2 };
        (b.kc.addr + kvoff, b.vc.addr + kvoff)
    }

    /// Norm und RoPE fuer Query und Key, Key/Value aller n Spalten in den KV-Cache
    pub(super) fn rec_attn_prep(
        &self,
        rec: &mut Recorder,
        m: &FullW,
        n: u32,
        pos: u64,
    ) -> VkResult<()> {
        let b = &self.b;
        let (kc, vc) = self.kv_slots(m);
        self.s.attn_prep(
            rec,
            b.act.big.addr,
            QG,
            b.act.kk.addr,
            b.act.vv.addr,
            NKV * HD,
            m.qn.addr,
            m.kn.addr,
            b.mem.rope.addr,
            pos,
            b.act.qr.addr,
            kc,
            vc,
            NH,
            NKV,
            64,
            n,
            self.eps,
        )
    }

    /// Attention der Spalten c0..c0+n (hoechstens `MAXN`) ueber den KV-Cache → o
    pub(super) fn rec_attn_cols(
        &self,
        rec: &mut Recorder,
        m: &FullW,
        cols: (u32, u32),
        pos: u64,
        mask: (u64, u32),
    ) -> VkResult<()> {
        let b = &self.b;
        let (kc, vc) = self.kv_slots(m);
        self.s.attn_cols(
            rec,
            b.act.qr.addr,
            kc,
            vc,
            pos,
            b.mem.part.addr,
            b.act.big.addr,
            QG,
            b.act.o.addr,
            ZD,
            NH,
            NKV,
            self.shape.max_chunks,
            cols,
            mask,
        )
    }
}
