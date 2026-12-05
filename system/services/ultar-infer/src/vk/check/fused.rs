//! `matvec_multi` und verschmolzene Kerne (rmsnorm_q, quantize_x_op, matvec_q_gated)

use super::*;

/// `matvec_multi`: alle Projektionen einer DeltaNet-Schicht (qkv, gate, alpha, beta – gemischt Q/F32) und
/// einer Attention-Schicht (q, k, v) in einem Dispatch, gegen die 8-Bit-Referenz (TOL) und exakt (TOL_Q8)
pub(super) fn check_multi(env: &mut Env) -> VkResult<()> {
    let sets: [(&str, &[&str]); 2] = [
        ("blk.0", &["attn_qkv", "attn_gate", "ssm_alpha", "ssm_beta"]),
        ("blk.3", &["attn_q", "attn_k", "attn_v"]),
    ];
    for (blk, names) in sets {
        let ts: Vec<TensorInfo> = names
            .iter()
            .filter_map(|n| env.g.tensor(&format!("{blk}.{n}.weight")).cloned())
            .collect();
        if ts.len() != names.len() {
            continue;
        }
        for ncols in [1usize, 3, 8] {
            multi_case(env, &ts, ncols)?;
        }
    }
    Ok(())
}

/// Ein Fall von `check_multi`: alle Tensoren `ts` mit `ncols` Spalten
fn multi_case(env: &mut Env, ts: &[TensorInfo], ncols: usize) -> VkResult<()> {
    let kd = ts[0].dims[0] as usize;
    let x = env.rand(kd * ncols);
    let xb = env.buf_f32(&x)?;
    let qb = env
        .ctx
        .buffer(QAct::bytes(kd as u32, ncols as u32), MemKind::Device)?;
    let mut ybs = vec![];
    let mut items = vec![];
    for t in ts {
        let w = env.w.wref(t)?;
        let yb = env.readback(w.rows() as usize * ncols * 4)?;
        items.push(crate::vk::kernels::MvItem::new(&w, yb.addr));
        ybs.push(yb);
    }
    env.exec(|k, rec| {
        let qa = k.quantize_x(rec, xb.addr, kd as u32, kd as u32, ncols as u32, qb.addr)?;
        rec.barrier();
        k.matvec_multi(rec, &items, &qa)
    })?;
    let xq = quant_x_cpu(&x);
    for (t, yb) in ts.iter().zip(&ybs) {
        let m = t.dims[1] as usize;
        let y: Vec<f32> = yb.read(0, m * ncols)?;
        let cc = ColCheck {
            g: env.g,
            t,
            r0: 0,
            m,
            step: m.div_ceil(512).max(1),
        };
        let (err, errq) = cc.errs(&y, &x, Some(&xq));
        env.push(
            format!(
                "matvec_multi {} {:?} N={ncols} gegen 8-Bit-Referenz",
                t.name, t.ty
            ),
            errq,
        );
        env.push_tol(
            format!(
                "matvec_multi {} {:?} N={ncols} Abweichung zu exakt",
                t.name, t.ty
            ),
            err,
            TOL_Q8,
        );
    }
    Ok(())
}

/// Verschmolzene Kerne: rmsnorm_q, quantize_x_op (SiLU·Mul), matvec_q_gated (y += sigmoid(g)·W·x)
pub(super) fn check_fused(env: &mut Env) -> VkResult<()> {
    fused_rmsnorm_q(env)?;
    fused_silu_q(env)?;
    fused_gated(env)
}

/// rmsnorm_q: f32-Ausgabe mit Gewicht und QAct gegen die CPU-Quantisierung
fn fused_rmsnorm_q(env: &mut Env) -> VkResult<()> {
    let (n, rows) = (2048usize, 3usize);
    let x = env.rand(n * rows);
    let wv: Vec<f32> = (0..n).map(|i| 0.5 + (i % 97) as f32 / 97.0).collect();
    let xb = env.buf_f32(&x)?;
    let wb = env.buf_f32(&wv)?;
    let yb = env.readback(n * rows * 4)?;
    let qb = env
        .ctx
        .buffer(QAct::bytes(n as u32, rows as u32), MemKind::Readback)?;
    env.exec(|k, rec| {
        k.rmsnorm_q(
            rec,
            xb.addr,
            n as u32,
            Some((wb.addr, n as u32)),
            Some((yb.addr, n as u32)),
            n as u32,
            rows as u32,
            1e-6,
            qb.addr,
        )
        .map(|_| ())
    })?;
    let y: Vec<f32> = yb.read(0, n * rows)?;
    let yr = rms_ref(&x, n, rows, Some(&wv));
    env.push(
        "rmsnorm_q f32-Ausgabe 3×2048 mit Gewicht".into(),
        rel_err(&y, &yr),
    );
    let yq = quant_x_cpu(&y);
    let got = read_qact(&qb, n, rows)?;
    let yqr: Vec<f64> = yq.iter().map(|&v| v as f64).collect();
    env.push(
        "rmsnorm_q QAct gegen CPU-Quantisierung".into(),
        rel_err(&got, &yqr),
    );
    Ok(())
}

/// quantize_x_op SiLU·Mul gegen die CPU-Quantisierung
fn fused_silu_q(env: &mut Env) -> VkResult<()> {
    let k = 4096usize;
    let a = env.rand(k * 2);
    let b = env.rand(k * 2);
    let ab = env.buf_f32(&a)?;
    let bb = env.buf_f32(&b)?;
    let qb2 = env
        .ctx
        .buffer(QAct::bytes(k as u32, 2), MemKind::Readback)?;
    env.exec(|kk, rec| {
        kk.quantize_x_op(
            rec,
            EltOp::SiluMul,
            ab.addr,
            k as u32,
            bb.addr,
            k as u32,
            k as u32,
            2,
            qb2.addr,
        )
        .map(|_| ())
    })?;
    let pre: Vec<f32> = a
        .iter()
        .zip(&b)
        .map(|(&x, &y)| (silu(x as f64) * y as f64) as f32)
        .collect();
    let refq: Vec<f64> = quant_x_cpu(&pre).iter().map(|&v| v as f64).collect();
    // exp() der Grafik weicht minimal ab → einzelne Werte an der Rundungsgrenze springen um eine Stufe (≤ 1/127)
    env.push_tol(
        "quantize_x_op SiLU·Mul 2×4096 (± 1 Rundungsstufe)".into(),
        rel_err(&read_qact(&qb2, k, 2)?, &refq),
        TOL_Q8,
    );
    Ok(())
}

/// matvec_q_gated: y = y0 + sigmoid(g[c]) · W·x (W = attn_gate o. ae. mit K = 2048)
fn fused_gated(env: &mut Env) -> VkResult<()> {
    let Some(t) = env
        .first(|t| t.dims.len() == 2 && t.dims[0] == 2048 && t.dims[1] >= 512 && env.k.has_q(t.ty))
        .cloned()
    else {
        return Ok(());
    };
    let w = env.w.wref(&t)?;
    let m = t.dims[1] as usize;
    let ncols = 3usize;
    let xx = env.rand(2048 * ncols);
    let y0 = env.rand(m * ncols);
    let g = vec![0.7f32, -1.3, 2.1];
    let xb = env.buf_f32(&xx)?;
    let yb = env.buf_f32(&y0)?;
    let gb = env.buf_f32(&g)?;
    let qb = env
        .ctx
        .buffer(QAct::bytes(2048, ncols as u32), MemKind::Device)?;
    env.exec(|k, rec| {
        let qa = k.quantize_x(rec, xb.addr, 2048, 2048, ncols as u32, qb.addr)?;
        rec.barrier();
        k.matvec_q_gated(rec, &w, m as u64, &qa, yb.addr, m as u32, gb.addr)
    })?;
    let y: Vec<f32> = yb.read(0, m * ncols)?;
    let xq = quant_x_cpu(&xx);
    let mut err = 0f64;
    for c in 0..ncols {
        let sg = 1.0 / (1.0 + (-(g[c] as f64)).exp());
        let (mut gv, mut rv) = (vec![], vec![]);
        for r in (0..m).step_by(m.div_ceil(512)) {
            let dot = dot64(&row_f32(env.g, &t, r), &xq[c * 2048..(c + 1) * 2048]);
            rv.push(y0[c * m + r] as f64 + sg * dot);
            gv.push(y[c * m + r]);
        }
        err = err.max(rel_err(&gv, &rv));
    }
    env.push(
        format!(
            "matvec_q_gated {} {:?} N={ncols} gegen 8-Bit-Referenz",
            t.name, t.ty
        ),
        err,
    );
    Ok(())
}
