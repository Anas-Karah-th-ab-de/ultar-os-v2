//! Geruest-Token (`ultar-infer tokbench`): zeichnet fuer alle Schichten genau die Gewichtszugriffe und
//! Abhaengigkeiten eines Decode-Schritts von qwen35moe als **einen** Befehlspuffer auf und misst Token/s.
//! Die Rechnung ist absichtlich unvollstaendig (Attention-/DeltaNet-Kern, RoPE, Conv fehlen – das baut
//! Agent C), Gewichte, Router, Experten, Normen und Ausgabekopf sind echt. Ergebnis = Obergrenze der
//! Geschwindigkeit dieser Kerne und gleichzeitig Beispiel fuer die Nutzung der Laufzeit.

use std::time::{Duration, Instant};

use super::buffer::{Buffer, MemKind};
use super::cmd::Recorder;
use super::ctx::{Ctx, VkError, VkResult};
use super::kernels::{EltOp, Kernels, MvItem, QAct};
use super::weights::{WRef, Weights};
use crate::gguf::Gguf;

/// Arbeitspuffer eines Tokens (N Spalten)
struct Act {
    x: Buffer,
    xn: Buffer,
    big: Buffer,
    gate: Buffer,
    o: Buffer,
    t: Buffer,
    small: Buffer,
    logits: Buffer,
    ids: Buffer,
    wts: Buffer,
    h: Buffer,
    y: Buffer,
    hs: Buffer,
    ys: Buffer,
    one: Buffer,
    gs: Buffer,
    scratch: Buffer,
    tok: Buffer,
    /// 8-Bit-Aktivierungen (ULTAR_TB_Q8)
    qx: Buffer,
    qo: Buffer,
    /// 8-Bit-h der Experten (8 Plaetze je Spalte)
    qh: Buffer,
    /// 8-Bit-h des geteilten Experten
    qhs: Buffer,
    q8: bool,
    /// MoE ebenfalls ueber 8-Bit-x (Standard mit ULTAR_TB_Q8; ULTAR_TB_MOE_F32 schaltet ab)
    moe_q: bool,
    /// Projektionen einer Schicht ueber `matvec_multi` (ULTAR_TB_MULTI, nur mit ULTAR_TB_Q8)
    multi: bool,
}

impl Act {
    fn new(ctx: &Ctx, n: u64) -> VkResult<Act> {
        let f = |len: u64| ctx.buffer(len * 4 * n, MemKind::Device);
        let one = ctx.buffer(64, MemKind::Device)?;
        one.write(0, &[0u32; 16]);
        Ok(Act {
            x: f(2048)?,
            xn: f(2048)?,
            big: f(8192)?,
            gate: f(4096)?,
            o: f(4096)?,
            t: f(2048)?,
            small: f(64)?,
            logits: f(256)?,
            ids: f(8)?,
            wts: f(8)?,
            h: f(8 * 512)?,
            y: f(2048)?,
            hs: f(512)?,
            ys: f(2048)?,
            one,
            gs: f(4)?,
            scratch: ctx.buffer(
                Kernels::argmax_scratch_bytes(248_320, n as u32),
                MemKind::Device,
            )?,
            tok: ctx.buffer(64, MemKind::Device)?,
            qx: ctx.buffer(QAct::bytes(2048, n as u32), MemKind::Device)?,
            qo: ctx.buffer(QAct::bytes(4096, n as u32), MemKind::Device)?,
            qh: ctx.buffer(QAct::bytes(512, 8 * n as u32), MemKind::Device)?,
            qhs: ctx.buffer(QAct::bytes(512, n as u32), MemKind::Device)?,
            q8: std::env::var("ULTAR_TB_Q8").is_ok(),
            moe_q: std::env::var("ULTAR_TB_MOE_F32").is_err(),
            multi: std::env::var("ULTAR_TB_MULTI").is_ok(),
        })
    }
}

/// Matvec ueber den f32-Weg oder (ULTAR_TB_Q8, Format vorhanden) mit vorher quantisiertem x
fn mv(
    k: &Kernels,
    rec: &mut Recorder,
    wt: &WRef,
    x: u64,
    q: Option<&QAct>,
    y: u64,
    n: u32,
) -> VkResult<()> {
    match q {
        Some(qa) if k.has_q(wt.ty) && qa.k as u64 == wt.ne[0] => {
            k.matvec_q(rec, wt, wt.rows(), qa, y, wt.rows() as u32, false)
        }
        _ => k.matvec(rec, wt, x, y, n),
    }
}

fn t(g: &Gguf, w: &Weights, name: &str) -> VkResult<WRef> {
    w.get(g, name)
        .ok_or_else(|| VkError(format!("Tensor {name} fehlt")))
}

/// Zeichnet einen Token (N Spalten) auf. Rueckgabe: gelesene Gewichtsbytes.
fn record(
    k: &Kernels,
    rec: &mut Recorder,
    g: &Gguf,
    w: &Weights,
    a: &Act,
    n: u32,
) -> VkResult<u64> {
    let eps = 1e-6;
    let mut bytes = 0u64;
    let emb = t(g, w, "token_embd.weight")?;
    k.embed(rec, &emb, a.tok.addr, a.x.addr, 2048, n)?;
    rec.barrier();
    for il in 0..40 {
        let p = |s: &str| format!("blk.{il}.{s}");
        let full = (il + 1) % 4 == 0;
        rec.mark("Normen/Elementweise");
        let an = t(g, w, &p("attn_norm.weight"))?;
        k.rmsnorm(
            rec,
            a.x.addr,
            2048,
            Some((an.addr, 2048)),
            a.xn.addr,
            2048,
            2048,
            n,
            eps,
        )?;
        rec.barrier();
        let qx = if a.q8 {
            let q = k.quantize_x(rec, a.xn.addr, 2048, 2048, n, a.qx.addr)?;
            rec.barrier();
            Some(q)
        } else {
            None
        };
        rec.mark("Attention-Matvecs (q/k/v/qkv/gate)");
        if full {
            let (q, kk, v, ao) = (
                t(g, w, &p("attn_q.weight"))?,
                t(g, w, &p("attn_k.weight"))?,
                t(g, w, &p("attn_v.weight"))?,
                t(g, w, &p("attn_output.weight"))?,
            );
            match (&qx, a.multi) {
                (Some(qa), true) => {
                    let items = [
                        MvItem::new(&q, a.big.addr),
                        MvItem::new(&kk, a.gate.addr),
                        MvItem::new(&v, a.o.addr),
                    ];
                    k.matvec_multi(rec, &items, qa)?;
                }
                _ => {
                    mv(k, rec, &q, a.xn.addr, qx.as_ref(), a.big.addr, n)?;
                    mv(k, rec, &kk, a.xn.addr, qx.as_ref(), a.gate.addr, n)?;
                    mv(k, rec, &v, a.xn.addr, qx.as_ref(), a.o.addr, n)?;
                }
            }
            bytes += q.n_bytes + kk.n_bytes + v.n_bytes;
            rec.barrier();
            rec.mark("Normen/Elementweise");
            let qn = t(g, w, &p("attn_q_norm.weight"))?;
            k.rmsnorm(
                rec,
                a.big.addr,
                512,
                Some((qn.addr, 256)),
                a.big.addr,
                512,
                256,
                16 * n,
                eps,
            )?;
            rec.barrier();
            // [Attention-Kern fehlt] Ergebnis · sigmoid(Gate) → o (4096)
            k.eltwise(
                rec,
                EltOp::SigmoidGate,
                a.big.addr,
                512,
                a.big.addr + 1024,
                512,
                1,
                a.o.addr,
                256,
                256,
                16 * n,
                0.0,
            )?;
            rec.barrier();
            let qo = if a.q8 {
                let q = k.quantize_x(rec, a.o.addr, 4096, 4096, n, a.qo.addr)?;
                rec.barrier();
                Some(q)
            } else {
                None
            };
            rec.mark("Attention-Ausgang (attn_output/ssm_out)");
            mv(k, rec, &ao, a.o.addr, qo.as_ref(), a.t.addr, n)?;
            bytes += ao.n_bytes;
        } else {
            let (qkv, gt, al, be, so) = (
                t(g, w, &p("attn_qkv.weight"))?,
                t(g, w, &p("attn_gate.weight"))?,
                t(g, w, &p("ssm_alpha.weight"))?,
                t(g, w, &p("ssm_beta.weight"))?,
                t(g, w, &p("ssm_out.weight"))?,
            );
            match (&qx, a.multi) {
                (Some(qa), true) => {
                    let items = [
                        MvItem::new(&qkv, a.big.addr),
                        MvItem::new(&gt, a.gate.addr),
                        MvItem::new(&al, a.small.addr),
                        MvItem::new(&be, a.small.addr + 128 * n as u64),
                    ];
                    k.matvec_multi(rec, &items, qa)?;
                }
                _ => {
                    mv(k, rec, &qkv, a.xn.addr, qx.as_ref(), a.big.addr, n)?;
                    mv(k, rec, &gt, a.xn.addr, qx.as_ref(), a.gate.addr, n)?;
                    k.matvec(rec, &al, a.xn.addr, a.small.addr, n)?;
                    k.matvec(rec, &be, a.xn.addr, a.small.addr + 128 * n as u64, n)?;
                }
            }
            bytes += qkv.n_bytes + gt.n_bytes + al.n_bytes + be.n_bytes;
            rec.barrier();
            rec.mark("Normen/Elementweise");
            // [DeltaNet-Kern fehlt] Ausgabe-Norm je Kopf · SiLU(z) → o (4096)
            let sn = t(g, w, &p("ssm_norm.weight"))?;
            k.rmsnorm(
                rec,
                a.big.addr,
                128,
                Some((sn.addr, 128)),
                a.o.addr,
                128,
                128,
                32 * n,
                eps,
            )?;
            rec.barrier();
            k.eltwise(
                rec,
                EltOp::SiluMul,
                a.gate.addr,
                4096,
                a.o.addr,
                4096,
                1,
                a.o.addr,
                4096,
                4096,
                n,
                0.0,
            )?;
            rec.barrier();
            let qo = if a.q8 {
                let q = k.quantize_x(rec, a.o.addr, 4096, 4096, n, a.qo.addr)?;
                rec.barrier();
                Some(q)
            } else {
                None
            };
            rec.mark("Attention-Ausgang (attn_output/ssm_out)");
            mv(k, rec, &so, a.o.addr, qo.as_ref(), a.t.addr, n)?;
            bytes += so.n_bytes;
        }
        rec.barrier();
        rec.mark("Normen/Elementweise");
        k.elt(rec, EltOp::Add, a.x.addr, a.t.addr, a.x.addr, 2048 * n)?;
        rec.barrier();
        let pn = t(g, w, &p("post_attention_norm.weight"))?;
        k.rmsnorm(
            rec,
            a.x.addr,
            2048,
            Some((pn.addr, 2048)),
            a.xn.addr,
            2048,
            2048,
            n,
            eps,
        )?;
        rec.barrier();
        rec.mark("Router + geteilter Experte gate/up");
        // Router + geteilter Experte (unabhaengig voneinander)
        let r = t(g, w, &p("ffn_gate_inp.weight"))?;
        let (sg, su, sd, sgi) = (
            t(g, w, &p("ffn_gate_shexp.weight"))?,
            t(g, w, &p("ffn_up_shexp.weight"))?,
            t(g, w, &p("ffn_down_shexp.weight"))?,
            t(g, w, &p("ffn_gate_inp_shexp.weight"))?,
        );
        let (ge, ue, de) = (
            t(g, w, &p("ffn_gate_exps.weight"))?,
            t(g, w, &p("ffn_up_exps.weight"))?,
            t(g, w, &p("ffn_down_exps.weight"))?,
        );
        // 8-Bit-x auch fuer MoE (moe_gate_up_q/moe_down_q), wenn die Formate passen
        let moe_q = a.q8
            && a.moe_q
            && k.has_q(ge.ty)
            && k.x_fits(ge.ty, 2048)
            && k.has_q(de.ty)
            && k.x_fits(de.ty, 512);
        let qn = if moe_q {
            let q = k.quantize_x(rec, a.xn.addr, 2048, 2048, n, a.qx.addr)?;
            rec.barrier();
            Some(q)
        } else {
            None
        };
        k.router(
            rec,
            &r,
            a.xn.addr,
            2048,
            a.logits.addr,
            a.ids.addr,
            a.wts.addr,
            8,
            n,
            true,
        )?;
        let sh_q = moe_q
            && k.has_q(sg.ty)
            && k.x_fits(sg.ty, 2048)
            && k.has_q(sd.ty)
            && k.x_fits(sd.ty, 512);
        match &qn {
            Some(q) if sh_q => k.moe_gate_up_q(rec, &sg, &su, q, a.one.addr, 1, a.hs.addr)?,
            _ => k.moe_gate_up(rec, &sg, &su, a.xn.addr, 2048, a.one.addr, 1, a.hs.addr, n)?,
        }
        k.matvec(rec, &sgi, a.xn.addr, a.gs.addr, n)?;
        bytes += r.n_bytes + sg.n_bytes + su.n_bytes + sgi.n_bytes;
        rec.barrier();
        rec.mark("MoE gate+up (+ shexp down)");
        match &qn {
            Some(q) => k.moe_gate_up_q(rec, &ge, &ue, q, a.ids.addr, 8, a.h.addr)?,
            None => k.moe_gate_up(rec, &ge, &ue, a.xn.addr, 2048, a.ids.addr, 8, a.h.addr, n)?,
        }
        let qhs = if sh_q {
            Some(k.quantize_x(rec, a.hs.addr, 512, 512, n, a.qhs.addr)?)
        } else {
            None
        };
        if !sh_q {
            k.matvec(rec, &sd, a.hs.addr, a.ys.addr, n)?;
        }
        bytes += (2 * ge.expert_stride() + de.expert_stride()) * 8 * n as u64 + sd.n_bytes;
        rec.barrier();
        rec.mark("MoE down");
        if moe_q {
            let qh = k.quantize_x(rec, a.h.addr, 512, 512, 8 * n, a.qh.addr)?;
            if let Some(q) = &qhs {
                k.matvec_q(rec, &sd, sd.rows(), q, a.ys.addr, 2048, false)?;
            }
            rec.barrier();
            k.moe_down_q(
                rec, &de, &qh, a.ids.addr, a.wts.addr, 8, a.y.addr, 2048, n, false,
            )?;
        } else {
            k.moe_down(
                rec, &de, a.h.addr, a.ids.addr, a.wts.addr, 8, a.y.addr, 2048, n, false,
            )?;
        }
        k.eltwise(
            rec,
            EltOp::SigmoidGate,
            a.ys.addr,
            2048,
            a.gs.addr,
            1,
            0,
            a.ys.addr,
            2048,
            2048,
            n,
            0.0,
        )?;
        rec.barrier();
        rec.mark("Normen/Elementweise");
        k.elt(rec, EltOp::Add, a.y.addr, a.ys.addr, a.y.addr, 2048 * n)?;
        rec.barrier();
        k.elt(rec, EltOp::Add, a.x.addr, a.y.addr, a.x.addr, 2048 * n)?;
        rec.barrier();
    }
    let on = t(g, w, "output_norm.weight")?;
    k.rmsnorm(
        rec,
        a.x.addr,
        2048,
        Some((on.addr, 2048)),
        a.xn.addr,
        2048,
        2048,
        n,
        eps,
    )?;
    rec.barrier();
    let out = t(g, w, "output.weight")?;
    Ok(bytes + out.n_bytes)
}

/// Wie `record`, aber mit verschmolzenen Kernen (Agent D, Standard mit ULTAR_TB_Q8; ULTAR_TB_NOFUSE schaltet ab):
/// rmsnorm_q (Norm + Quantisierung), quantize_x_op (SiLU·Mul + Quantisierung), Residuen direkt im Matvec
/// (`accumulate`), geteilter Experte down mit Sigmoid-Gate ins Residuum (`matvec_q_gated`), MoE down ins Residuum.
/// Spart je Schicht 6 Barrieren und 4 elementweise Dispatches. Setzt 8-Bit-faehige Formate voraus.
fn record_fused(
    k: &Kernels,
    rec: &mut Recorder,
    g: &Gguf,
    w: &Weights,
    a: &Act,
    n: u32,
) -> VkResult<u64> {
    let eps = 1e-6;
    let mut bytes = 0u64;
    let emb = t(g, w, "token_embd.weight")?;
    k.embed(rec, &emb, a.tok.addr, a.x.addr, 2048, n)?;
    rec.barrier();
    for il in 0..40 {
        let p = |s: &str| format!("blk.{il}.{s}");
        let full = (il + 1) % 4 == 0;
        rec.mark("Normen/Elementweise");
        let an = t(g, w, &p("attn_norm.weight"))?;
        let qx = k.rmsnorm_q(
            rec,
            a.x.addr,
            2048,
            Some((an.addr, 2048)),
            Some((a.xn.addr, 2048)),
            2048,
            n,
            eps,
            a.qx.addr,
        )?;
        rec.barrier();
        rec.mark("Attention-Matvecs (q/k/v/qkv/gate)");
        if full {
            let (q, kk, v, ao) = (
                t(g, w, &p("attn_q.weight"))?,
                t(g, w, &p("attn_k.weight"))?,
                t(g, w, &p("attn_v.weight"))?,
                t(g, w, &p("attn_output.weight"))?,
            );
            mv(k, rec, &q, a.xn.addr, Some(&qx), a.big.addr, n)?;
            mv(k, rec, &kk, a.xn.addr, Some(&qx), a.gate.addr, n)?;
            mv(k, rec, &v, a.xn.addr, Some(&qx), a.o.addr, n)?;
            bytes += q.n_bytes + kk.n_bytes + v.n_bytes;
            rec.barrier();
            rec.mark("Normen/Elementweise");
            let qn = t(g, w, &p("attn_q_norm.weight"))?;
            k.rmsnorm(
                rec,
                a.big.addr,
                512,
                Some((qn.addr, 256)),
                a.big.addr,
                512,
                256,
                16 * n,
                eps,
            )?;
            rec.barrier();
            // [Attention-Kern fehlt] Ergebnis · sigmoid(Gate) → o (4096)
            k.eltwise(
                rec,
                EltOp::SigmoidGate,
                a.big.addr,
                512,
                a.big.addr + 1024,
                512,
                1,
                a.o.addr,
                256,
                256,
                16 * n,
                0.0,
            )?;
            rec.barrier();
            let qo = k.quantize_x(rec, a.o.addr, 4096, 4096, n, a.qo.addr)?;
            rec.barrier();
            rec.mark("Attention-Ausgang (attn_output/ssm_out)");
            k.matvec_q(rec, &ao, ao.rows(), &qo, a.x.addr, 2048, true)?;
            bytes += ao.n_bytes;
        } else {
            let (qkv, gt, al, be, so) = (
                t(g, w, &p("attn_qkv.weight"))?,
                t(g, w, &p("attn_gate.weight"))?,
                t(g, w, &p("ssm_alpha.weight"))?,
                t(g, w, &p("ssm_beta.weight"))?,
                t(g, w, &p("ssm_out.weight"))?,
            );
            mv(k, rec, &qkv, a.xn.addr, Some(&qx), a.big.addr, n)?;
            mv(k, rec, &gt, a.xn.addr, Some(&qx), a.gate.addr, n)?;
            mv(k, rec, &al, a.xn.addr, Some(&qx), a.small.addr, n)?;
            mv(
                k,
                rec,
                &be,
                a.xn.addr,
                Some(&qx),
                a.small.addr + 128 * n as u64,
                n,
            )?;
            bytes += qkv.n_bytes + gt.n_bytes + al.n_bytes + be.n_bytes;
            rec.barrier();
            rec.mark("Normen/Elementweise");
            // [DeltaNet-Kern fehlt] Ausgabe-Norm je Kopf, dann SiLU(z)·o gleich in die Quantisierung
            let sn = t(g, w, &p("ssm_norm.weight"))?;
            k.rmsnorm(
                rec,
                a.big.addr,
                128,
                Some((sn.addr, 128)),
                a.o.addr,
                128,
                128,
                32 * n,
                eps,
            )?;
            rec.barrier();
            let qo = k.quantize_x_op(
                rec,
                EltOp::SiluMul,
                a.gate.addr,
                4096,
                a.o.addr,
                4096,
                4096,
                n,
                a.qo.addr,
            )?;
            rec.barrier();
            rec.mark("Attention-Ausgang (attn_output/ssm_out)");
            k.matvec_q(rec, &so, so.rows(), &qo, a.x.addr, 2048, true)?;
            bytes += so.n_bytes;
        }
        rec.barrier();
        rec.mark("Normen/Elementweise");
        let pn = t(g, w, &p("post_attention_norm.weight"))?;
        let qn = k.rmsnorm_q(
            rec,
            a.x.addr,
            2048,
            Some((pn.addr, 2048)),
            Some((a.xn.addr, 2048)),
            2048,
            n,
            eps,
            a.qx.addr,
        )?;
        rec.barrier();
        rec.mark("Router + geteilter Experte gate/up");
        let r = t(g, w, &p("ffn_gate_inp.weight"))?;
        let (sg, su, sd, sgi) = (
            t(g, w, &p("ffn_gate_shexp.weight"))?,
            t(g, w, &p("ffn_up_shexp.weight"))?,
            t(g, w, &p("ffn_down_shexp.weight"))?,
            t(g, w, &p("ffn_gate_inp_shexp.weight"))?,
        );
        let (ge, ue, de) = (
            t(g, w, &p("ffn_gate_exps.weight"))?,
            t(g, w, &p("ffn_up_exps.weight"))?,
            t(g, w, &p("ffn_down_exps.weight"))?,
        );
        k.router(
            rec,
            &r,
            a.xn.addr,
            2048,
            a.logits.addr,
            a.ids.addr,
            a.wts.addr,
            8,
            n,
            true,
        )?;
        k.moe_gate_up_q(rec, &sg, &su, &qn, a.one.addr, 1, a.hs.addr)?;
        k.matvec(rec, &sgi, a.xn.addr, a.gs.addr, n)?;
        bytes += r.n_bytes + sg.n_bytes + su.n_bytes + sgi.n_bytes;
        rec.barrier();
        rec.mark("MoE gate+up (+ shexp down)");
        k.moe_gate_up_q(rec, &ge, &ue, &qn, a.ids.addr, 8, a.h.addr)?;
        let qhs = k.quantize_x(rec, a.hs.addr, 512, 512, n, a.qhs.addr)?;
        bytes += (2 * ge.expert_stride() + de.expert_stride()) * 8 * n as u64 + sd.n_bytes;
        rec.barrier();
        rec.mark("MoE down");
        let qh = k.quantize_x(rec, a.h.addr, 512, 512, 8 * n, a.qh.addr)?;
        // geteilter Experte: x += sigmoid(gs) · down·hs
        k.matvec_q_gated(rec, &sd, sd.rows(), &qhs, a.x.addr, 2048, a.gs.addr)?;
        rec.barrier();
        // Experten: x += Σ w·down·h
        k.moe_down_q(
            rec, &de, &qh, a.ids.addr, a.wts.addr, 8, a.x.addr, 2048, n, true,
        )?;
        rec.barrier();
    }
    let on = t(g, w, "output_norm.weight")?;
    k.rmsnorm_q(
        rec,
        a.x.addr,
        2048,
        Some((on.addr, 2048)),
        Some((a.xn.addr, 2048)),
        2048,
        n,
        eps,
        a.qx.addr,
    )?;
    rec.barrier();
    let out = t(g, w, "output.weight")?;
    Ok(bytes + out.n_bytes)
}

/// Misst Token/s des Geruest-Tokens mit N Spalten (Ausgabekopf + Argmax + Embedding eingeschlossen)
pub fn tokbench(ctx: &Ctx, g: &Gguf, w: &Weights, n: u32, tokens: u32) -> VkResult<()> {
    let k = Kernels::new(ctx)?;
    let a = Act::new(ctx, n as u64)?;
    let logits = ctx.buffer(248_320 * 4 * n as u64, MemKind::Device)?;
    let x0 = vec![0.01f32; 2048 * n as usize];
    a.x.write(0, &x0);
    a.tok.write(0, &vec![1000u32; n as usize]);
    let out = t(g, w, "output.weight")?;
    let mut rec = ctx.recorder()?;
    rec.no_barriers = std::env::var("ULTAR_TB_NOBARRIER").is_ok();
    let prof = std::env::var("ULTAR_TB_PROFILE").is_ok();
    rec.profiling = prof;
    rec.begin()?;
    let ts0 = rec.timestamp();
    let fused = a.q8 && std::env::var("ULTAR_TB_NOFUSE").is_err();
    let bytes = if fused {
        record_fused(&k, &mut rec, g, w, &a, n)?
    } else {
        record(&k, &mut rec, g, w, &a, n)?
    };
    let qx = if fused {
        Some(QAct::at(a.qx.addr, 2048, n))
    } else if a.q8 {
        let q = k.quantize_x(&mut rec, a.xn.addr, 2048, 2048, n, a.qx.addr)?;
        rec.barrier();
        Some(q)
    } else {
        None
    };
    rec.mark("Ausgabekopf");
    mv(&k, &mut rec, &out, a.xn.addr, qx.as_ref(), logits.addr, n)?;
    rec.barrier();
    rec.mark("Argmax");
    k.argmax(
        &mut rec,
        logits.addr,
        248_320,
        248_320,
        n,
        a.scratch.addr,
        a.tok.addr,
    )?;
    rec.mark("Ende");
    let ts1 = rec.timestamp();

    rec.end()?;
    let nd = rec.n_dispatch;
    // Vorlauf
    rec.submit()?;
    rec.wait(Duration::from_secs(30))?;
    let mut gpu = vec![];
    let t0 = Instant::now();
    for _ in 0..tokens {
        rec.submit()?;
        rec.wait(Duration::from_secs(30))?;
        let tt = rec.times_ns()?;
        gpu.push((tt[ts1 as usize] - tt[ts0 as usize]) / 1e6);
    }
    let wall = t0.elapsed().as_secs_f64() / tokens as f64 * 1e3;
    if prof {
        for (l, ms) in rec.profile()? {
            println!("  {l:<45} {ms:8.2} ms");
        }
    }
    gpu.sort_by(|a, b| a.total_cmp(b));
    let med = gpu[gpu.len() / 2];
    let best = gpu[0];
    println!(
        "Geruest-Token N={n}: {nd} Dispatches in einem Befehlspuffer, {:.2} GB Gewichte; Grafik Median {med:.2} ms (bestes {best:.2} ms) = {:.1} Schritte/s, {:.1} Token/s (×N), {:.1} GB/s; Wanduhr je Schritt {wall:.2} ms",
        bytes as f64 / 1e9,
        1e3 / med,
        1e3 / med * n as f64,
        bytes as f64 / med / 1e6
    );
    let tok: Vec<u32> = {
        let rb = ctx.buffer(64, MemKind::Readback)?;
        let mut r2 = ctx.recorder()?;
        r2.begin()?;
        unsafe {
            let d = &ctx.dev.device;
            let reg = [ash::vk::BufferCopy {
                src_offset: 0,
                dst_offset: 0,
                size: 4 * n as u64,
            }];
            d.cmd_copy_buffer(r2.cb, a.tok.buf, rb.buf, &reg);
        }
        r2.run()?;
        rb.read(0, n as usize)
    };
    println!("letzte Token-IDs (bedeutungslos, Geruest): {tok:?}");
    Ok(())
}
