//! Wie `plain::record`, aber mit verschmolzenen Kernen (Agent D, Standard mit ULTAR_TB_Q8; ULTAR_TB_NOFUSE
//! schaltet ab): rmsnorm_q (Norm + Quantisierung), quantize_x_op (SiLU·Mul + Quantisierung), Residuen direkt
//! im Matvec (`accumulate`), geteilter Experte down mit Sigmoid-Gate ins Residuum (`matvec_q_gated`), MoE down
//! ins Residuum. Spart je Schicht 6 Barrieren und 4 elementweise Dispatches. Setzt 8-Bit-faehige Formate voraus.

use super::plain::{attn_gate, ssm_norm, MoeW};
use super::*;

/// RMSNorm ueber 2048 mit Gewicht `nw` und gleichzeitiger Quantisierung: x → xn, qx
fn norm_q(tb: &Tb, rec: &mut Recorder, nw: &WRef) -> VkResult<QAct> {
    let a = tb.a;
    tb.k.rmsnorm_q(
        rec,
        a.l.x.addr,
        2048,
        Some((nw.addr, 2048)),
        Some((a.l.xn.addr, 2048)),
        2048,
        tb.n,
        EPS,
        a.q.qx.addr,
    )
}

/// Zeichnet einen Token (N Spalten) auf. Rueckgabe: gelesene Gewichtsbytes.
pub(super) fn record(tb: &Tb, rec: &mut Recorder) -> VkResult<u64> {
    let (k, a, n) = (tb.k, tb.a, tb.n);
    let mut bytes = 0u64;
    let emb = t(tb.g, tb.w, "token_embd.weight")?;
    k.embed(rec, &emb, a.tok.addr, a.l.x.addr, 2048, n)?;
    rec.barrier();
    for il in 0..40 {
        let full = (il + 1) % 4 == 0;
        rec.mark("Normen/Elementweise");
        let an = tb.lt(il, "attn_norm.weight")?;
        let qx = norm_q(tb, rec, &an)?;
        rec.barrier();
        rec.mark("Attention-Matvecs (q/k/v/qkv/gate)");
        bytes += if full {
            attn_full(tb, rec, il, &qx)?
        } else {
            attn_lin(tb, rec, il, &qx)?
        };
        rec.barrier();
        rec.mark("Normen/Elementweise");
        let pn = tb.lt(il, "post_attention_norm.weight")?;
        let qn = norm_q(tb, rec, &pn)?;
        rec.barrier();
        bytes += moe(tb, rec, il, &qn)?;
    }
    let on = t(tb.g, tb.w, "output_norm.weight")?;
    norm_q(tb, rec, &on)?;
    rec.barrier();
    let out = t(tb.g, tb.w, "output.weight")?;
    Ok(bytes + out.n_bytes)
}

/// Volle Attention; attn_output addiert direkt ins Residuum x
fn attn_full(tb: &Tb, rec: &mut Recorder, il: u32, qx: &QAct) -> VkResult<u64> {
    let (k, a, n) = (tb.k, tb.a, tb.n);
    let (q, kk, v, ao) = (
        tb.lt(il, "attn_q.weight")?,
        tb.lt(il, "attn_k.weight")?,
        tb.lt(il, "attn_v.weight")?,
        tb.lt(il, "attn_output.weight")?,
    );
    let xn = a.l.xn.addr;
    mv(k, rec, &q, xn, Some(qx), a.l.big.addr, n)?;
    mv(k, rec, &kk, xn, Some(qx), a.l.gate.addr, n)?;
    mv(k, rec, &v, xn, Some(qx), a.l.o.addr, n)?;
    rec.barrier();
    rec.mark("Normen/Elementweise");
    attn_gate(tb, rec, il)?;
    let qo = k.quantize_x(rec, a.l.o.addr, 4096, 4096, n, a.q.qo.addr)?;
    rec.barrier();
    rec.mark("Attention-Ausgang (attn_output/ssm_out)");
    k.matvec_q(rec, &ao, ao.rows(), &qo, a.l.x.addr, 2048, true)?;
    Ok(q.n_bytes + kk.n_bytes + v.n_bytes + ao.n_bytes)
}

/// DeltaNet; SiLU(z)·o gleich in die Quantisierung, ssm_out addiert direkt ins Residuum x
fn attn_lin(tb: &Tb, rec: &mut Recorder, il: u32, qx: &QAct) -> VkResult<u64> {
    let (k, a, n) = (tb.k, tb.a, tb.n);
    let (qkv, gt, al, be, so) = (
        tb.lt(il, "attn_qkv.weight")?,
        tb.lt(il, "attn_gate.weight")?,
        tb.lt(il, "ssm_alpha.weight")?,
        tb.lt(il, "ssm_beta.weight")?,
        tb.lt(il, "ssm_out.weight")?,
    );
    let (xn, small) = (a.l.xn.addr, a.l.small.addr);
    mv(k, rec, &qkv, xn, Some(qx), a.l.big.addr, n)?;
    mv(k, rec, &gt, xn, Some(qx), a.l.gate.addr, n)?;
    mv(k, rec, &al, xn, Some(qx), small, n)?;
    mv(k, rec, &be, xn, Some(qx), small + 128 * n as u64, n)?;
    rec.barrier();
    rec.mark("Normen/Elementweise");
    ssm_norm(tb, rec, il)?;
    let qo = k.quantize_x_op(
        rec,
        EltOp::SiluMul,
        a.l.gate.addr,
        4096,
        a.l.o.addr,
        4096,
        4096,
        n,
        a.q.qo.addr,
    )?;
    rec.barrier();
    rec.mark("Attention-Ausgang (attn_output/ssm_out)");
    k.matvec_q(rec, &so, so.rows(), &qo, a.l.x.addr, 2048, true)?;
    Ok(qkv.n_bytes + gt.n_bytes + al.n_bytes + be.n_bytes + so.n_bytes)
}

/// MoE ganz im 8-Bit-Weg; geteilter Experte und Experten addieren direkt ins Residuum x
fn moe(tb: &Tb, rec: &mut Recorder, il: u32, qn: &QAct) -> VkResult<u64> {
    let (k, a, n) = (tb.k, tb.a, tb.n);
    let (m, xn) = (&a.m, a.l.xn.addr);
    rec.mark("Router + geteilter Experte gate/up");
    let mw = MoeW::load(tb, il)?;
    k.router(
        rec,
        &mw.r,
        xn,
        2048,
        m.logits.addr,
        m.ids.addr,
        m.wts.addr,
        8,
        n,
        true,
    )?;
    k.moe_gate_up_q(rec, &mw.sg, &mw.su, qn, m.one.addr, 1, m.hs.addr)?;
    k.matvec(rec, &mw.sgi, xn, m.gs.addr, n)?;
    rec.barrier();
    rec.mark("MoE gate+up (+ shexp down)");
    k.moe_gate_up_q(rec, &mw.ge, &mw.ue, qn, m.ids.addr, 8, m.h.addr)?;
    let qhs = k.quantize_x(rec, m.hs.addr, 512, 512, n, a.q.qhs.addr)?;
    rec.barrier();
    rec.mark("MoE down");
    let qh = k.quantize_x(rec, m.h.addr, 512, 512, 8 * n, a.q.qh.addr)?;
    // geteilter Experte: x += sigmoid(gs) · down·hs
    k.matvec_q_gated(rec, &mw.sd, mw.sd.rows(), &qhs, a.l.x.addr, 2048, m.gs.addr)?;
    rec.barrier();
    // Experten: x += Σ w·down·h
    k.moe_down_q(
        rec, &mw.de, &qh, m.ids.addr, m.wts.addr, 8, a.l.x.addr, 2048, n, true,
    )?;
    rec.barrier();
    Ok(mw.bytes(n))
}
