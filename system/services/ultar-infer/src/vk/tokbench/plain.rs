//! Aufzeichnung mit getrennten Kernen (f32-Weg bzw. 8-Bit-x mit ULTAR_TB_Q8, ohne Verschmelzung)

use super::*;

/// Zeichnet einen Token (N Spalten) auf. Rueckgabe: gelesene Gewichtsbytes.
pub(super) fn record(tb: &Tb, rec: &mut Recorder) -> VkResult<u64> {
    let (k, a, n) = (tb.k, tb.a, tb.n);
    let mut bytes = 0u64;
    let emb = t(tb.g, tb.w, "token_embd.weight")?;
    k.embed(rec, &emb, a.tok.addr, a.l.x.addr, 2048, n)?;
    rec.barrier();
    for il in 0..40 {
        bytes += layer(tb, rec, il)?;
    }
    let on = t(tb.g, tb.w, "output_norm.weight")?;
    tb.norm(rec, a.l.x.addr, &on, a.l.xn.addr)?;
    rec.barrier();
    let out = t(tb.g, tb.w, "output.weight")?;
    Ok(bytes + out.n_bytes)
}

/// Eine Schicht: Norm, Attention bzw. DeltaNet, Residuum, Norm, MoE
fn layer(tb: &Tb, rec: &mut Recorder, il: u32) -> VkResult<u64> {
    let (k, a, n) = (tb.k, tb.a, tb.n);
    let full = (il + 1).is_multiple_of(4);
    rec.mark("Normen/Elementweise");
    let an = tb.lt(il, "attn_norm.weight")?;
    tb.norm(rec, a.l.x.addr, &an, a.l.xn.addr)?;
    rec.barrier();
    let qx = tb.quant_opt(rec, a.l.xn.addr, 2048, a.q.qx.addr)?;
    rec.mark("Attention-Matvecs (q/k/v/qkv/gate)");
    let mut bytes = if full {
        attn_full(tb, rec, il, qx.as_ref())?
    } else {
        attn_lin(tb, rec, il, qx.as_ref())?
    };
    rec.barrier();
    rec.mark("Normen/Elementweise");
    k.elt(
        rec,
        EltOp::Add,
        a.l.x.addr,
        a.l.t.addr,
        a.l.x.addr,
        2048 * n,
    )?;
    rec.barrier();
    let pn = tb.lt(il, "post_attention_norm.weight")?;
    tb.norm(rec, a.l.x.addr, &pn, a.l.xn.addr)?;
    rec.barrier();
    bytes += moe(tb, rec, il)?;
    Ok(bytes)
}

/// Volle Attention: q/k/v, Kopf-Norm, [Kern fehlt] sigmoid(Gate) → o, attn_output → t
fn attn_full(tb: &Tb, rec: &mut Recorder, il: u32, qx: Option<&QAct>) -> VkResult<u64> {
    let (k, a, n) = (tb.k, tb.a, tb.n);
    let (q, kk, v, ao) = (
        tb.lt(il, "attn_q.weight")?,
        tb.lt(il, "attn_k.weight")?,
        tb.lt(il, "attn_v.weight")?,
        tb.lt(il, "attn_output.weight")?,
    );
    match (qx, a.f.multi) {
        (Some(qa), true) => {
            let items = [
                MvItem::new(&q, a.l.big.addr),
                MvItem::new(&kk, a.l.gate.addr),
                MvItem::new(&v, a.l.o.addr),
            ];
            k.matvec_multi(rec, &items, qa)?;
        }
        _ => {
            mv(k, rec, &q, a.l.xn.addr, qx, a.l.big.addr, n)?;
            mv(k, rec, &kk, a.l.xn.addr, qx, a.l.gate.addr, n)?;
            mv(k, rec, &v, a.l.xn.addr, qx, a.l.o.addr, n)?;
        }
    }
    rec.barrier();
    rec.mark("Normen/Elementweise");
    attn_gate(tb, rec, il)?;
    let qo = tb.quant_opt(rec, a.l.o.addr, 4096, a.q.qo.addr)?;
    rec.mark("Attention-Ausgang (attn_output/ssm_out)");
    mv(k, rec, &ao, a.l.o.addr, qo.as_ref(), a.l.t.addr, n)?;
    Ok(q.n_bytes + kk.n_bytes + v.n_bytes + ao.n_bytes)
}

/// Kopf-Norm von q und [Attention-Kern fehlt] Ergebnis · sigmoid(Gate) → o (4096); auch im verschmolzenen Weg
pub(super) fn attn_gate(tb: &Tb, rec: &mut Recorder, il: u32) -> VkResult<()> {
    let (k, a, n) = (tb.k, tb.a, tb.n);
    let qn = tb.lt(il, "attn_q_norm.weight")?;
    let big = a.l.big.addr;
    k.rmsnorm(
        rec,
        big,
        512,
        Some((qn.addr, 256)),
        big,
        512,
        256,
        16 * n,
        EPS,
    )?;
    rec.barrier();
    k.eltwise(
        rec,
        EltOp::SigmoidGate,
        big,
        512,
        big + 1024,
        512,
        1,
        a.l.o.addr,
        256,
        256,
        16 * n,
        0.0,
    )?;
    rec.barrier();
    Ok(())
}

/// DeltaNet: qkv/gate/alpha/beta, [Kern fehlt] Kopf-Norm · SiLU(z) → o, ssm_out → t
fn attn_lin(tb: &Tb, rec: &mut Recorder, il: u32, qx: Option<&QAct>) -> VkResult<u64> {
    let (k, a, n) = (tb.k, tb.a, tb.n);
    let (qkv, gt, al, be, so) = (
        tb.lt(il, "attn_qkv.weight")?,
        tb.lt(il, "attn_gate.weight")?,
        tb.lt(il, "ssm_alpha.weight")?,
        tb.lt(il, "ssm_beta.weight")?,
        tb.lt(il, "ssm_out.weight")?,
    );
    let (xn, small) = (a.l.xn.addr, a.l.small.addr);
    match (qx, a.f.multi) {
        (Some(qa), true) => {
            let items = [
                MvItem::new(&qkv, a.l.big.addr),
                MvItem::new(&gt, a.l.gate.addr),
                MvItem::new(&al, small),
                MvItem::new(&be, small + 128 * n as u64),
            ];
            k.matvec_multi(rec, &items, qa)?;
        }
        _ => {
            mv(k, rec, &qkv, xn, qx, a.l.big.addr, n)?;
            mv(k, rec, &gt, xn, qx, a.l.gate.addr, n)?;
            k.matvec(rec, &al, xn, small, n)?;
            k.matvec(rec, &be, xn, small + 128 * n as u64, n)?;
        }
    }
    rec.barrier();
    rec.mark("Normen/Elementweise");
    ssm_norm(tb, rec, il)?;
    let o = a.l.o.addr;
    k.eltwise(
        rec,
        EltOp::SiluMul,
        a.l.gate.addr,
        4096,
        o,
        4096,
        1,
        o,
        4096,
        4096,
        n,
        0.0,
    )?;
    rec.barrier();
    let qo = tb.quant_opt(rec, o, 4096, a.q.qo.addr)?;
    rec.mark("Attention-Ausgang (attn_output/ssm_out)");
    mv(k, rec, &so, o, qo.as_ref(), a.l.t.addr, n)?;
    Ok(qkv.n_bytes + gt.n_bytes + al.n_bytes + be.n_bytes + so.n_bytes)
}

/// [DeltaNet-Kern fehlt] Ausgabe-Norm je Kopf (big → o), mit Barriere; auch im verschmolzenen Weg
pub(super) fn ssm_norm(tb: &Tb, rec: &mut Recorder, il: u32) -> VkResult<()> {
    let (k, a, n) = (tb.k, tb.a, tb.n);
    let sn = tb.lt(il, "ssm_norm.weight")?;
    k.rmsnorm(
        rec,
        a.l.big.addr,
        128,
        Some((sn.addr, 128)),
        a.l.o.addr,
        128,
        128,
        32 * n,
        EPS,
    )?;
    rec.barrier();
    Ok(())
}

/// MoE-Gewichte einer Schicht
pub(super) struct MoeW {
    pub r: WRef,
    pub sg: WRef,
    pub su: WRef,
    pub sd: WRef,
    pub sgi: WRef,
    pub ge: WRef,
    pub ue: WRef,
    pub de: WRef,
}

impl MoeW {
    pub(super) fn load(tb: &Tb, il: u32) -> VkResult<MoeW> {
        Ok(MoeW {
            r: tb.lt(il, "ffn_gate_inp.weight")?,
            sg: tb.lt(il, "ffn_gate_shexp.weight")?,
            su: tb.lt(il, "ffn_up_shexp.weight")?,
            sd: tb.lt(il, "ffn_down_shexp.weight")?,
            sgi: tb.lt(il, "ffn_gate_inp_shexp.weight")?,
            ge: tb.lt(il, "ffn_gate_exps.weight")?,
            ue: tb.lt(il, "ffn_up_exps.weight")?,
            de: tb.lt(il, "ffn_down_exps.weight")?,
        })
    }
    /// Gelesene Bytes des MoE-Teils bei N Spalten
    pub(super) fn bytes(&self, n: u32) -> u64 {
        self.r.n_bytes
            + self.sg.n_bytes
            + self.su.n_bytes
            + self.sgi.n_bytes
            + (2 * self.ge.expert_stride() + self.de.expert_stride()) * 8 * n as u64
            + self.sd.n_bytes
    }
}

/// MoE: Router + geteilter Experte gate/up, Experten gate/up (+ geteilter down), Experten down, Summe
fn moe(tb: &Tb, rec: &mut Recorder, il: u32) -> VkResult<u64> {
    let (k, a, n) = (tb.k, tb.a, tb.n);
    rec.mark("Router + geteilter Experte gate/up");
    // Router + geteilter Experte (unabhaengig voneinander)
    let mw = MoeW::load(tb, il)?;
    // 8-Bit-x auch fuer MoE (moe_gate_up_q/moe_down_q), wenn die Formate passen
    let moe_q = a.f.q8
        && a.f.moe_q
        && k.has_q(mw.ge.ty)
        && k.x_fits(mw.ge.ty, 2048)
        && k.has_q(mw.de.ty)
        && k.x_fits(mw.de.ty, 512);
    let qn = if moe_q {
        let q = k.quantize_x(rec, a.l.xn.addr, 2048, 2048, n, a.q.qx.addr)?;
        rec.barrier();
        Some(q)
    } else {
        None
    };
    let m = &a.m;
    k.router(
        rec,
        &mw.r,
        a.l.xn.addr,
        2048,
        m.logits.addr,
        m.ids.addr,
        m.wts.addr,
        8,
        n,
        true,
    )?;
    let sh_q = moe_q
        && k.has_q(mw.sg.ty)
        && k.x_fits(mw.sg.ty, 2048)
        && k.has_q(mw.sd.ty)
        && k.x_fits(mw.sd.ty, 512);
    let (sg, su) = (&mw.sg, &mw.su);
    match &qn {
        Some(q) if sh_q => k.moe_gate_up_q(rec, sg, su, q, m.one.addr, 1, m.hs.addr)?,
        _ => k.moe_gate_up(rec, sg, su, a.l.xn.addr, 2048, m.one.addr, 1, m.hs.addr, n)?,
    }
    k.matvec(rec, &mw.sgi, a.l.xn.addr, m.gs.addr, n)?;
    rec.barrier();
    moe_experts(tb, rec, &mw, qn.as_ref(), sh_q)?;
    Ok(mw.bytes(n))
}

/// Experten-Teil von `moe` ab gate+up der Experten
fn moe_experts(
    tb: &Tb,
    rec: &mut Recorder,
    mw: &MoeW,
    qn: Option<&QAct>,
    sh_q: bool,
) -> VkResult<()> {
    let (k, a, n) = (tb.k, tb.a, tb.n);
    let (m, xn) = (&a.m, a.l.xn.addr);
    rec.mark("MoE gate+up (+ shexp down)");
    match qn {
        Some(q) => k.moe_gate_up_q(rec, &mw.ge, &mw.ue, q, m.ids.addr, 8, m.h.addr)?,
        None => k.moe_gate_up(rec, &mw.ge, &mw.ue, xn, 2048, m.ids.addr, 8, m.h.addr, n)?,
    }
    let qhs = if sh_q {
        Some(k.quantize_x(rec, m.hs.addr, 512, 512, n, a.q.qhs.addr)?)
    } else {
        k.matvec(rec, &mw.sd, m.hs.addr, m.ys.addr, n)?;
        None
    };
    rec.barrier();
    rec.mark("MoE down");
    if qn.is_some() {
        let qh = k.quantize_x(rec, m.h.addr, 512, 512, 8 * n, a.q.qh.addr)?;
        if let Some(q) = &qhs {
            k.matvec_q(rec, &mw.sd, mw.sd.rows(), q, m.ys.addr, 2048, false)?;
        }
        rec.barrier();
        k.moe_down_q(
            rec, &mw.de, &qh, m.ids.addr, m.wts.addr, 8, m.y.addr, 2048, n, false,
        )?;
    } else {
        k.moe_down(
            rec, &mw.de, m.h.addr, m.ids.addr, m.wts.addr, 8, m.y.addr, 2048, n, false,
        )?;
    }
    moe_sum(tb, rec)
}

/// sigmoid(gs)·ys, dann x += y + ys
fn moe_sum(tb: &Tb, rec: &mut Recorder) -> VkResult<()> {
    let (k, a, n) = (tb.k, tb.a, tb.n);
    let (m, x) = (&a.m, a.l.x.addr);
    let ys = m.ys.addr;
    k.eltwise(
        rec,
        EltOp::SigmoidGate,
        ys,
        2048,
        m.gs.addr,
        1,
        0,
        ys,
        2048,
        2048,
        n,
        0.0,
    )?;
    rec.barrier();
    rec.mark("Normen/Elementweise");
    k.elt(rec, EltOp::Add, m.y.addr, ys, m.y.addr, 2048 * n)?;
    rec.barrier();
    k.elt(rec, EltOp::Add, x, m.y.addr, x, 2048 * n)?;
    rec.barrier();
    Ok(())
}
