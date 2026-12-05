//! Pruefung aller Kerne gegen die CPU-Referenz (`quant::dequant_row`, f64-Summen) mit echten Tensoren.
//! Fehlermass: max |gpu − ref| / max |ref| je Spalte (normweise relativ), Grenze 1e-3.

use super::bench::Lcg;
use super::buffer::{Buffer, MemKind};
use super::ctx::{Ctx, VkResult};
use super::kernels::{EltOp, Kernels, QAct};
use super::weights::{WRef, Weights};
use crate::gguf::{Gguf, TensorInfo};
use crate::quant::{dequant_row, GgmlType};

pub const TOL: f64 = 1e-3;
/// Grenze fuer den Weg mit 8-Bit-Aktivierungen (Rundung der Aktivierungen, wie llama.cpp auf dem Prozessor)
pub const TOL_Q8: f64 = 1e-2;

#[derive(Debug, Clone)]
pub struct CheckResult {
    pub name: String,
    pub err: f64,
    pub ok: bool,
}

fn rel_err(gpu: &[f32], refv: &[f64]) -> f64 {
    let mx = refv.iter().fold(0f64, |a, &b| a.max(b.abs())).max(1e-30);
    gpu.iter()
        .zip(refv)
        .fold(0f64, |a, (&g, &r)| a.max((g as f64 - r).abs()))
        / mx
}

/// Zeile `r` eines Tensors (bei Experten: r = e·ne1 + Zeile) dequantisiert
fn row_f32(g: &Gguf, t: &TensorInfo, r: usize) -> Vec<f32> {
    let k = t.dims[0] as usize;
    let rb = t.row_bytes();
    let src = &g.map[t.offset + r * rb..t.offset + (r + 1) * rb];
    let mut out = vec![0f32; k];
    dequant_row(t.ty, src, &mut out);
    out
}

fn dot64(a: &[f32], b: &[f32]) -> f64 {
    a.iter().zip(b).map(|(&x, &y)| x as f64 * y as f64).sum()
}

struct Env<'a> {
    ctx: &'a Ctx,
    g: &'a Gguf,
    w: &'a Weights,
    k: Kernels,
    rng: Lcg,
    out: Vec<CheckResult>,
}

impl Env<'_> {
    fn push(&mut self, name: String, err: f64) {
        self.push_tol(name, err, TOL)
    }
    fn push_tol(&mut self, name: String, err: f64, tol: f64) {
        let ok = err < tol && err.is_finite();
        println!(
            "{:<60} Fehler {:.2e} {}",
            name,
            err,
            if ok { "ok" } else { "FEHLER" }
        );
        self.out.push(CheckResult { name, err, ok });
    }
    fn buf_f32(&self, v: &[f32]) -> VkResult<Buffer> {
        let b = self.ctx.buffer((v.len() * 4) as u64, MemKind::Readback)?;
        b.write(0, v)?;
        Ok(b)
    }
    fn rand(&mut self, n: usize) -> Vec<f32> {
        (0..n).map(|_| self.rng.f()).collect()
    }
    fn first(&self, f: impl Fn(&TensorInfo) -> bool) -> Option<&'_ TensorInfo> {
        self.g.tensors.iter().find(|t| f(t))
    }

    /// Matvec eines Tensors (bei 3D: Experte `e`) mit `ncols` Spalten, CPU-Referenz auf ≤ max_rows Zeilen
    fn matvec(&mut self, t: &TensorInfo, e: u64, ncols: u32, max_rows: usize) -> VkResult<()> {
        let mut wr: WRef = self.w.wref(t)?;
        let kdim = wr.ne[0] as usize;
        let m = wr.ne[1] as usize;
        if wr.ne[2] > 1 {
            wr.addr += e * wr.expert_stride();
            wr.ne[2] = 1;
        }
        let x = self.rand(kdim * ncols as usize);
        let xb = self.buf_f32(&x)?;
        let yb = self
            .ctx
            .buffer((m * ncols as usize * 4) as u64, MemKind::Readback)?;
        let mut rec = self.ctx.recorder()?;
        rec.begin()?;
        self.k.matvec(&mut rec, &wr, xb.addr, yb.addr, ncols)?;
        rec.run()?;
        let y: Vec<f32> = yb.read(0, m * ncols as usize)?;
        let step = m.div_ceil(max_rows).max(1);
        let mut err = 0f64;
        for c in 0..ncols as usize {
            let (mut gv, mut rv) = (vec![], vec![]);
            for r in (0..m).step_by(step) {
                let row = row_f32(self.g, t, e as usize * m + r);
                rv.push(dot64(&row, &x[c * kdim..(c + 1) * kdim]));
                gv.push(y[c * m + r]);
            }
            err = err.max(rel_err(&gv, &rv));
        }
        self.push(
            format!("matvec {} {:?} {}×{} N={ncols}", t.name, t.ty, kdim, m),
            err,
        );
        Ok(())
    }

    /// Wie `matvec`, aber ueber quantize_x + matvec_q (8-Bit-Aktivierungen)
    fn matvec_q(&mut self, t: &TensorInfo, e: u64, ncols: u32, max_rows: usize) -> VkResult<()> {
        let mut wr: WRef = self.w.wref(t)?;
        let kdim = wr.ne[0] as usize;
        let m = wr.ne[1] as usize;
        if wr.ne[2] > 1 {
            wr.addr += e * wr.expert_stride();
            wr.ne[2] = 1;
        }
        let x = self.rand(kdim * ncols as usize);
        let xb = self.buf_f32(&x)?;
        let qb = self.ctx.buffer(
            super::kernels::QAct::bytes(kdim as u32, ncols),
            MemKind::Device,
        )?;
        let yb = self
            .ctx
            .buffer((m * ncols as usize * 4) as u64, MemKind::Readback)?;
        let mut rec = self.ctx.recorder()?;
        rec.begin()?;
        let qa = self
            .k
            .quantize_x(&mut rec, xb.addr, kdim as u32, kdim as u32, ncols, qb.addr)?;
        rec.barrier();
        self.k
            .matvec_q(&mut rec, &wr, m as u64, &qa, yb.addr, m as u32, false)?;
        rec.run()?;
        let y: Vec<f32> = yb.read(0, m * ncols as usize)?;
        let step = m.div_ceil(max_rows).max(1);
        let xq = quant_x_cpu(&x);
        let (mut err, mut errq) = (0f64, 0f64);
        for c in 0..ncols as usize {
            let (mut gv, mut rv, mut rq) = (vec![], vec![], vec![]);
            for r in (0..m).step_by(step) {
                let row = row_f32(self.g, t, e as usize * m + r);
                rv.push(dot64(&row, &x[c * kdim..(c + 1) * kdim]));
                rq.push(dot64(&row, &xq[c * kdim..(c + 1) * kdim]));
                gv.push(y[c * m + r]);
            }
            err = err.max(rel_err(&gv, &rv));
            errq = errq.max(rel_err(&gv, &rq));
        }
        self.push_tol(
            format!(
                "matvec_q (8-Bit-x) {} {:?} {}×{} N={ncols}",
                t.name, t.ty, kdim, m
            ),
            err,
            TOL_Q8,
        );
        self.push(
            format!(
                "matvec_q (8-Bit-x) {} N={ncols} gegen 8-Bit-Referenz",
                t.name
            ),
            errq,
        );
        Ok(())
    }
}

/// Fuehrt alle Pruefungen aus und gibt die Ergebnisse zurueck
pub fn run_all(ctx: &Ctx, g: &Gguf, w: &Weights) -> VkResult<Vec<CheckResult>> {
    let mut env = Env {
        ctx,
        g,
        w,
        k: Kernels::new(ctx)?,
        rng: Lcg(42),
        out: vec![],
    };
    println!(
        "Pruefung: Subgruppe {}, {} Zeilen je Gruppe, Gewichte {:?}",
        env.k.sg, env.k.nsg, w.mode
    );

    // Matvec je Format
    let mut cases: Vec<(TensorInfo, u64)> = vec![];
    for ty in [
        GgmlType::Q8_0,
        GgmlType::Q4K,
        GgmlType::Q5K,
        GgmlType::Q6K,
        GgmlType::F32,
        GgmlType::BF16,
    ] {
        if let Some(t) = env.first(|t| t.ty == ty && t.dims.len() >= 2 && t.dims[1] >= 64) {
            let e = if t.dims.len() > 2 { t.dims[2] - 1 } else { 0 };
            cases.push((t.clone(), e));
        }
    }
    for (t, e) in &cases {
        for n in [1u32, 3, 16] {
            env.matvec(t, *e, n, 2048)?;
        }
    }
    if let Some(t) = g.tensor("output.weight").cloned() {
        env.matvec(&t, 0, 1, 997)?;
        env.matvec(&t, 0, 4, 211)?;
    }
    for (t, e) in &cases {
        if env.k.has_q(t.ty) {
            for n in [1u32, 2, 4, 5, 8, 16] {
                env.matvec_q(t, *e, n, 2048)?;
            }
        }
    }
    // Ausgabekopf und Matrizen mit K = 4096 auf dem 8-Bit-x-Weg
    for name in [
        "output.weight",
        "blk.0.ssm_out.weight",
        "blk.3.attn_k.weight",
    ] {
        if let Some(t) = g.tensor(name).cloned() {
            if env.k.has_q(t.ty) {
                env.matvec_q(&t, 0, 1, 997)?;
                env.matvec_q(&t, 0, 8, 211)?;
            }
        }
    }

    check_multi(&mut env)?;
    check_fused(&mut env)?;
    check_moe(&mut env)?;
    check_router(&mut env)?;
    check_helpers(&mut env)?;
    Ok(env.out)
}

/// `matvec_multi`: alle Projektionen einer DeltaNet-Schicht (qkv, gate, alpha, beta – gemischt Q/F32) und
/// einer Attention-Schicht (q, k, v) in einem Dispatch, gegen die 8-Bit-Referenz (TOL) und exakt (TOL_Q8)
fn check_multi(env: &mut Env) -> VkResult<()> {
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
        let kd = ts[0].dims[0] as usize;
        for ncols in [1usize, 3, 8] {
            let x = env.rand(kd * ncols);
            let xb = env.buf_f32(&x)?;
            let qb = env
                .ctx
                .buffer(QAct::bytes(kd as u32, ncols as u32), MemKind::Device)?;
            let mut ybs = vec![];
            let mut items = vec![];
            for t in &ts {
                let w = env.w.wref(t)?;
                let yb = env
                    .ctx
                    .buffer(w.rows() * ncols as u64 * 4, MemKind::Readback)?;
                items.push(super::kernels::MvItem::new(&w, yb.addr));
                ybs.push(yb);
            }
            let mut rec = env.ctx.recorder()?;
            rec.begin()?;
            let qa = env.k.quantize_x(
                &mut rec,
                xb.addr,
                kd as u32,
                kd as u32,
                ncols as u32,
                qb.addr,
            )?;
            rec.barrier();
            env.k.matvec_multi(&mut rec, &items, &qa)?;
            rec.run()?;
            let xq = quant_x_cpu(&x);
            for (t, yb) in ts.iter().zip(&ybs) {
                let m = t.dims[1] as usize;
                let y: Vec<f32> = yb.read(0, m * ncols)?;
                let step = m.div_ceil(512).max(1);
                let (mut err, mut errq) = (0f64, 0f64);
                for c in 0..ncols {
                    let (mut gv, mut rv, mut rq) = (vec![], vec![], vec![]);
                    for r in (0..m).step_by(step) {
                        let row = row_f32(env.g, t, r);
                        rv.push(dot64(&row, &x[c * kd..(c + 1) * kd]));
                        rq.push(dot64(&row, &xq[c * kd..(c + 1) * kd]));
                        gv.push(y[c * m + r]);
                    }
                    err = err.max(rel_err(&gv, &rv));
                    errq = errq.max(rel_err(&gv, &rq));
                }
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
        }
    }
    Ok(())
}

/// QAct (q, d) einer Spaltenmenge zurueck in f32 (q·d)
fn read_qact(env: &Env, qb: &Buffer, k: usize, ncols: usize) -> VkResult<Vec<f32>> {
    let q: Vec<i8> = qb.read(0, k * ncols)?;
    let d: Vec<f32> = qb.read(k * ncols, k / 32 * ncols)?;
    let _ = env;
    Ok(q.iter()
        .enumerate()
        .map(|(i, &v)| v as f32 * d[i / 32])
        .collect())
}

/// Verschmolzene Kerne: rmsnorm_q, quantize_x_op (SiLU·Mul), matvec_q_gated (y += sigmoid(g)·W·x)
fn check_fused(env: &mut Env) -> VkResult<()> {
    let (n, rows) = (2048usize, 3usize);
    let x = env.rand(n * rows);
    let wv: Vec<f32> = (0..n).map(|i| 0.5 + (i % 97) as f32 / 97.0).collect();
    let xb = env.buf_f32(&x)?;
    let wb = env.buf_f32(&wv)?;
    let yb = env.ctx.buffer((n * rows * 4) as u64, MemKind::Readback)?;
    let qb = env
        .ctx
        .buffer(QAct::bytes(n as u32, rows as u32), MemKind::Readback)?;
    let mut rec = env.ctx.recorder()?;
    rec.begin()?;
    env.k.rmsnorm_q(
        &mut rec,
        xb.addr,
        n as u32,
        Some((wb.addr, n as u32)),
        Some((yb.addr, n as u32)),
        n as u32,
        rows as u32,
        1e-6,
        qb.addr,
    )?;
    rec.run()?;
    let y: Vec<f32> = yb.read(0, n * rows)?;
    let mut yr = vec![0f64; n * rows];
    for r in 0..rows {
        let s: f64 = x[r * n..(r + 1) * n]
            .iter()
            .map(|&v| v as f64 * v as f64)
            .sum::<f64>()
            / n as f64;
        let sc = 1.0 / (s + 1e-6).sqrt();
        for i in 0..n {
            yr[r * n + i] = x[r * n + i] as f64 * sc * wv[i] as f64;
        }
    }
    env.push(
        "rmsnorm_q f32-Ausgabe 3×2048 mit Gewicht".into(),
        rel_err(&y, &yr),
    );
    let yq = quant_x_cpu(&y);
    let got = read_qact(env, &qb, n, rows)?;
    let yqr: Vec<f64> = yq.iter().map(|&v| v as f64).collect();
    env.push(
        "rmsnorm_q QAct gegen CPU-Quantisierung".into(),
        rel_err(&got, &yqr),
    );

    // quantize_x_op SiLU·Mul
    let k = 4096usize;
    let a = env.rand(k * 2);
    let b = env.rand(k * 2);
    let ab = env.buf_f32(&a)?;
    let bb = env.buf_f32(&b)?;
    let qb2 = env
        .ctx
        .buffer(QAct::bytes(k as u32, 2), MemKind::Readback)?;
    let mut rec = env.ctx.recorder()?;
    rec.begin()?;
    env.k.quantize_x_op(
        &mut rec,
        EltOp::SiluMul,
        ab.addr,
        k as u32,
        bb.addr,
        k as u32,
        k as u32,
        2,
        qb2.addr,
    )?;
    rec.run()?;
    let pre: Vec<f32> = a
        .iter()
        .zip(&b)
        .map(|(&x, &y)| (silu(x as f64) * y as f64) as f32)
        .collect();
    let refq: Vec<f64> = quant_x_cpu(&pre).iter().map(|&v| v as f64).collect();
    // exp() der Grafik weicht minimal ab → einzelne Werte an der Rundungsgrenze springen um eine Stufe (≤ 1/127)
    env.push_tol(
        "quantize_x_op SiLU·Mul 2×4096 (± 1 Rundungsstufe)".into(),
        rel_err(&read_qact(env, &qb2, k, 2)?, &refq),
        TOL_Q8,
    );

    // matvec_q_gated: y = y0 + sigmoid(g[c]) · W·x (W = attn_gate o. ae. mit K = 2048)
    if let Some(t) = env
        .first(|t| t.dims.len() == 2 && t.dims[0] == 2048 && t.dims[1] >= 512 && env.k.has_q(t.ty))
        .cloned()
    {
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
        let mut rec = env.ctx.recorder()?;
        rec.begin()?;
        let qa = env
            .k
            .quantize_x(&mut rec, xb.addr, 2048, 2048, ncols as u32, qb.addr)?;
        rec.barrier();
        env.k
            .matvec_q_gated(&mut rec, &w, m as u64, &qa, yb.addr, m as u32, gb.addr)?;
        rec.run()?;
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
    }
    Ok(())
}

fn silu(x: f64) -> f64 {
    x / (1.0 + (-x).exp())
}

fn check_moe(env: &mut Env) -> VkResult<()> {
    // je Format der down-Experten eine Schicht
    let mut layers = vec![];
    for ty in [GgmlType::Q5K, GgmlType::Q6K] {
        if let Some(t) = env.first(|t| t.name.ends_with("ffn_down_exps.weight") && t.ty == ty) {
            if let Some(layer) = t.name.split('.').nth(1) {
                layers.push(layer.to_string());
            }
        }
    }
    for l in layers {
        let (Some(gt), Some(ut), Some(dt)) = (
            env.g
                .tensor(&format!("blk.{l}.ffn_gate_exps.weight"))
                .cloned(),
            env.g
                .tensor(&format!("blk.{l}.ffn_up_exps.weight"))
                .cloned(),
            env.g
                .tensor(&format!("blk.{l}.ffn_down_exps.weight"))
                .cloned(),
        ) else {
            continue;
        };
        let (gw, uw, dw) = (env.w.wref(&gt)?, env.w.wref(&ut)?, env.w.wref(&dt)?);
        let (kd, m, ne) = (gw.ne[0] as usize, gw.ne[1] as usize, gw.ne[2] as u32);
        let n_used = 8usize;
        let ncols = 2usize;
        let x = env.rand(kd * ncols);
        let mut ids = vec![];
        let mut wts = vec![];
        for c in 0..ncols {
            for s in 0..n_used {
                ids.push(((c * 37 + s * 31 + 5) as u32 * 7) % ne);
                wts.push(0.05 + 0.1 * s as f32);
            }
        }
        let xb = env.buf_f32(&x)?;
        let idb = env.ctx.buffer((ids.len() * 4) as u64, MemKind::Readback)?;
        idb.write(0, &ids)?;
        let wtb = env.buf_f32(&wts)?;
        let hb = env
            .ctx
            .buffer((ncols * n_used * m * 4) as u64, MemKind::Readback)?;
        let yb = env
            .ctx
            .buffer((ncols * dw.ne[1] as usize * 4) as u64, MemKind::Readback)?;
        let mut rec = env.ctx.recorder()?;
        rec.begin()?;
        env.k.moe_gate_up(
            &mut rec,
            &gw,
            &uw,
            xb.addr,
            kd as u32,
            idb.addr,
            n_used as u32,
            hb.addr,
            ncols as u32,
        )?;
        rec.run()?;
        let h: Vec<f32> = hb.read(0, ncols * n_used * m)?;
        let mut href = vec![0f64; h.len()];
        for c in 0..ncols {
            for s in 0..n_used {
                let e = ids[c * n_used + s] as usize;
                for r in 0..m {
                    let gr = row_f32(env.g, &gt, e * m + r);
                    let ur = row_f32(env.g, &ut, e * m + r);
                    let xs = &x[c * kd..(c + 1) * kd];
                    href[(c * n_used + s) * m + r] = silu(dot64(&gr, xs)) * dot64(&ur, xs);
                }
            }
        }
        env.push(
            format!("MoE gate+up blk.{l} {:?} N={ncols}", gt.ty),
            rel_err(&h, &href),
        );

        // down mit CPU-h als Eingang (getrennte Pruefung)
        let hf: Vec<f32> = href.iter().map(|&v| v as f32).collect();
        hb.write(0, &hf)?;
        let md = dw.ne[1] as usize;
        let mut rec = env.ctx.recorder()?;
        rec.begin()?;
        env.k.moe_down(
            &mut rec,
            &dw,
            hb.addr,
            idb.addr,
            wtb.addr,
            n_used as u32,
            yb.addr,
            md as u32,
            ncols as u32,
            false,
        )?;
        rec.run()?;
        let y: Vec<f32> = yb.read(0, ncols * md)?;
        let mut yref = vec![0f64; ncols * md];
        for c in 0..ncols {
            for s in 0..n_used {
                let e = ids[c * n_used + s] as usize;
                let hs = &hf[(c * n_used + s) * m..(c * n_used + s + 1) * m];
                for r in 0..md {
                    let dr = row_f32(env.g, &dt, e * md + r);
                    yref[c * md + r] += wts[c * n_used + s] as f64 * dot64(&dr, hs);
                }
            }
        }
        env.push(
            format!("MoE down blk.{l} {:?} N={ncols}", dt.ty),
            rel_err(&y, &yref),
        );
        check_moe_q(env, &l, &gt, &ut, &dt)?;
    }
    Ok(())
}

/// MoE mit 8-Bit-x (`moe_gate_up_q`, `moe_down_q`): 3 Spalten, die sich Experten teilen
/// (Spalte 1 hat 4 Experten von Spalte 0 auf anderen Plaetzen, Spalte 2 = Spalte 0 rueckwaerts).
fn check_moe_q(
    env: &mut Env,
    l: &str,
    gt: &TensorInfo,
    ut: &TensorInfo,
    dt: &TensorInfo,
) -> VkResult<()> {
    let (gw, uw, dw) = (env.w.wref(gt)?, env.w.wref(ut)?, env.w.wref(dt)?);
    let (kd, m, ne) = (gw.ne[0] as usize, gw.ne[1] as usize, gw.ne[2] as u32);
    let md = dw.ne[1] as usize;
    if !(env.k.has_q(gw.ty)
        && env.k.x_fits(gw.ty, kd as u64)
        && env.k.has_q(dw.ty)
        && env.k.x_fits(dw.ty, m as u64))
    {
        return Ok(());
    }
    let (n_used, ncols) = (8usize, 3usize);
    let c0: Vec<u32> = (0..8u32).map(|s| (s * 29 + 3) % ne).collect();
    let mut ids = c0.clone();
    ids.extend([
        c0[5],
        (c0[0] + 1) % ne,
        c0[2],
        (c0[1] + 2) % ne,
        c0[7],
        (c0[3] + 5) % ne,
        c0[0],
        (c0[4] + 7) % ne,
    ]);
    ids.extend(c0.iter().rev());
    let wts: Vec<f32> = (0..ncols * n_used)
        .map(|i| 0.05 + 0.03 * i as f32)
        .collect();
    let x = env.rand(kd * ncols);
    let xb = env.buf_f32(&x)?;
    let idb = env.ctx.buffer((ids.len() * 4) as u64, MemKind::Readback)?;
    idb.write(0, &ids)?;
    let wtb = env.buf_f32(&wts)?;
    let hb = env
        .ctx
        .buffer((ncols * n_used * m * 4) as u64, MemKind::Readback)?;
    let yb = env.ctx.buffer((ncols * md * 4) as u64, MemKind::Readback)?;
    let qb = env
        .ctx
        .buffer(QAct::bytes(kd as u32, ncols as u32), MemKind::Device)?;
    let qhb = env.ctx.buffer(
        QAct::bytes(m as u32, (ncols * n_used) as u32),
        MemKind::Device,
    )?;

    let mut rec = env.ctx.recorder()?;
    rec.begin()?;
    let qa = env.k.quantize_x(
        &mut rec,
        xb.addr,
        kd as u32,
        kd as u32,
        ncols as u32,
        qb.addr,
    )?;
    rec.barrier();
    env.k
        .moe_gate_up_q(&mut rec, &gw, &uw, &qa, idb.addr, n_used as u32, hb.addr)?;
    rec.run()?;
    let h: Vec<f32> = hb.read(0, ncols * n_used * m)?;
    let xq = quant_x_cpu(&x);
    let mut href = vec![0f64; h.len()];
    let mut hrefq = vec![0f64; h.len()];
    for c in 0..ncols {
        let xs = &x[c * kd..(c + 1) * kd];
        let xqs = &xq[c * kd..(c + 1) * kd];
        for s in 0..n_used {
            let e = ids[c * n_used + s] as usize;
            for r in 0..m {
                let (gr, ur) = (row_f32(env.g, gt, e * m + r), row_f32(env.g, ut, e * m + r));
                href[(c * n_used + s) * m + r] = silu(dot64(&gr, xs)) * dot64(&ur, xs);
                hrefq[(c * n_used + s) * m + r] = silu(dot64(&gr, xqs)) * dot64(&ur, xqs);
            }
        }
    }
    // Kern genau (gegen Referenz mit derselben 8-Bit-Rundung von x) und Abweichung zu exakt:
    // h = silu(g)·u ist ein Produkt zweier gerundeter Skalarprodukte → Grenze 2·TOL_Q8
    env.push(
        format!(
            "MoE gate+up 8-Bit-x blk.{l} {:?} N={ncols} gegen 8-Bit-Referenz (geteilte Experten)",
            gt.ty
        ),
        rel_err(&h, &hrefq),
    );
    env.push_tol(
        format!(
            "MoE gate+up 8-Bit-x blk.{l} {:?} N={ncols} Abweichung zu exakt",
            gt.ty
        ),
        rel_err(&h, &href),
        2.0 * TOL_Q8,
    );

    let hf: Vec<f32> = href.iter().map(|&v| v as f32).collect();
    hb.write(0, &hf)?;
    let mut rec = env.ctx.recorder()?;
    rec.begin()?;
    let qh = env.k.quantize_x(
        &mut rec,
        hb.addr,
        m as u32,
        m as u32,
        (ncols * n_used) as u32,
        qhb.addr,
    )?;
    rec.barrier();
    env.k.moe_down_q(
        &mut rec,
        &dw,
        &qh,
        idb.addr,
        wtb.addr,
        n_used as u32,
        yb.addr,
        md as u32,
        ncols as u32,
        false,
    )?;
    rec.run()?;
    let y: Vec<f32> = yb.read(0, ncols * md)?;
    let hq = quant_x_cpu(&hf);
    let mut yref = vec![0f64; ncols * md];
    let mut yrefq = vec![0f64; ncols * md];
    for c in 0..ncols {
        for s in 0..n_used {
            let e = ids[c * n_used + s] as usize;
            let rng = (c * n_used + s) * m..(c * n_used + s + 1) * m;
            for r in 0..md {
                let dr = row_f32(env.g, dt, e * md + r);
                let wt = wts[c * n_used + s] as f64;
                yref[c * md + r] += wt * dot64(&dr, &hf[rng.clone()]);
                yrefq[c * md + r] += wt * dot64(&dr, &hq[rng.clone()]);
            }
        }
    }
    env.push(
        format!(
            "MoE down 8-Bit-x blk.{l} {:?} N={ncols} gegen 8-Bit-Referenz (geteilte Experten)",
            dt.ty
        ),
        rel_err(&y, &yrefq),
    );
    env.push_tol(
        format!(
            "MoE down 8-Bit-x blk.{l} {:?} N={ncols} Abweichung zu exakt",
            dt.ty
        ),
        rel_err(&y, &yref),
        TOL_Q8,
    );
    Ok(())
}

/// Nachbildung von `quant_x` auf dem Prozessor: je 32er-Block d = max|x|/127, q = round(x/d);
/// Rueckgabe der gerundeten Werte q·d (zum Pruefen der Kerne ohne Rundungsanteil)
fn quant_x_cpu(x: &[f32]) -> Vec<f32> {
    let mut out = vec![0f32; x.len()];
    for (b, o) in x.chunks(32).zip(out.chunks_mut(32)) {
        let amax = b.iter().fold(0f32, |a, &v| a.max(v.abs()));
        let d = amax / 127.0;
        let inv = if d > 0.0 { 1.0 / d } else { 0.0 };
        for (v, w) in b.iter().zip(o.iter_mut()) {
            *w = (v * inv).round().clamp(-127.0, 127.0) * d;
        }
    }
    out
}

fn check_router(env: &mut Env) -> VkResult<()> {
    for ty in [GgmlType::F32, GgmlType::BF16] {
        let Some(t) = env
            .first(|t| t.name.ends_with("ffn_gate_inp.weight") && t.ty == ty)
            .cloned()
        else {
            continue;
        };
        let wr = env.w.wref(&t)?;
        let (kd, ne) = (wr.ne[0] as usize, wr.ne[1] as usize);
        let ncols = 3usize;
        let k = 8usize;
        let x: Vec<f32> = (0..kd * ncols).map(|_| env.rng.f() * 2.0).collect();
        let xb = env.buf_f32(&x)?;
        let lb = env.ctx.buffer((ne * ncols * 4) as u64, MemKind::Readback)?;
        let idb = env.ctx.buffer((k * ncols * 4) as u64, MemKind::Readback)?;
        let wtb = env.ctx.buffer((k * ncols * 4) as u64, MemKind::Readback)?;
        let mut rec = env.ctx.recorder()?;
        rec.begin()?;
        env.k.router(
            &mut rec,
            &wr,
            xb.addr,
            kd as u32,
            lb.addr,
            idb.addr,
            wtb.addr,
            k as u32,
            ncols as u32,
            true,
        )?;
        rec.run()?;
        let ids: Vec<u32> = idb.read(0, k * ncols)?;
        let wts: Vec<f32> = wtb.read(0, k * ncols)?;
        let mut err = 0f64;
        let mut same = true;
        for c in 0..ncols {
            let logits: Vec<f64> = (0..ne)
                .map(|r| dot64(&row_f32(env.g, &t, r), &x[c * kd..(c + 1) * kd]))
                .collect();
            let mx = logits.iter().cloned().fold(f64::MIN, f64::max);
            let p: Vec<f64> = logits.iter().map(|l| (l - mx).exp()).collect();
            let mut idx: Vec<usize> = (0..ne).collect();
            idx.sort_by(|&a, &b| p[b].total_cmp(&p[a]).then(a.cmp(&b)));
            let sel = &idx[..k];
            let s: f64 = sel.iter().map(|&i| p[i]).sum();
            for (j, &i) in sel.iter().enumerate() {
                same &= ids[c * k + j] == i as u32;
                err = err.max((wts[c * k + j] as f64 - p[i] / s).abs());
            }
        }
        if !same {
            err = err.max(1.0);
        }
        env.push(
            format!(
                "Router {} {ty:?} + Softmax/Top-8/Norm N={ncols} (IDs gleich: {same})",
                t.name
            ),
            err,
        );
    }
    Ok(())
}

fn check_helpers(env: &mut Env) -> VkResult<()> {
    let n = 2048usize;
    let rows = 3usize;
    let a = env.rand(n * rows);
    let b = env.rand(n * rows);
    let wv: Vec<f32> = (0..256).map(|i| 0.5 + i as f32 / 256.0).collect();
    let ab = env.buf_f32(&a)?;
    let bb = env.buf_f32(&b)?;
    let wb = env.buf_f32(&wv)?;
    let yb = env.ctx.buffer((n * rows * 4) as u64, MemKind::Readback)?;
    let run = |env: &mut Env,
               f: &dyn Fn(&Kernels, &mut super::cmd::Recorder) -> VkResult<()>|
     -> VkResult<Vec<f32>> {
        let mut rec = env.ctx.recorder()?;
        rec.begin()?;
        f(&env.k, &mut rec)?;
        rec.run()?;
        yb.read(0, n * rows)
    };
    // RMSNorm ohne Gewicht, 3 Zeilen à 2048
    let y = run(env, &|k, r| {
        k.rmsnorm(
            r,
            ab.addr,
            n as u32,
            None,
            yb.addr,
            n as u32,
            n as u32,
            rows as u32,
            1e-6,
        )
    })?;
    let mut yr = vec![0f64; n * rows];
    for r in 0..rows {
        let s: f64 = a[r * n..(r + 1) * n]
            .iter()
            .map(|&v| v as f64 * v as f64)
            .sum::<f64>()
            / n as f64;
        let sc = 1.0 / (s + 1e-6).sqrt();
        for i in 0..n {
            yr[r * n + i] = a[r * n + i] as f64 * sc;
        }
    }
    env.push("RMSNorm 3×2048".into(), rel_err(&y, &yr));
    // RMSNorm je Kopf (24 Koepfe à 256) mit Gewicht
    let y = run(env, &|k, r| {
        k.rmsnorm(
            r,
            ab.addr,
            256,
            Some((wb.addr, 256)),
            yb.addr,
            256,
            256,
            24,
            1e-6,
        )
    })?;
    for h in 0..24 {
        let s: f64 = a[h * 256..(h + 1) * 256]
            .iter()
            .map(|&v| v as f64 * v as f64)
            .sum::<f64>()
            / 256.0;
        let sc = 1.0 / (s + 1e-6).sqrt();
        for i in 0..256 {
            yr[h * 256 + i] = a[h * 256 + i] as f64 * sc * wv[i] as f64;
        }
    }
    env.push(
        "RMSNorm je Kopf 24×256 mit Gewicht".into(),
        rel_err(&y[..6144], &yr[..6144]),
    );
    // L2-Norm
    let y = run(env, &|k, r| {
        k.l2norm(r, ab.addr, 128, yb.addr, 128, 128, 48, 1e-6)
    })?;
    for h in 0..48 {
        let s: f64 = a[h * 128..(h + 1) * 128]
            .iter()
            .map(|&v| v as f64 * v as f64)
            .sum::<f64>()
            .sqrt();
        for i in 0..128 {
            yr[h * 128 + i] = a[h * 128 + i] as f64 / s.max(1e-6);
        }
    }
    env.push("L2-Norm 48×128".into(), rel_err(&y[..6144], &yr[..6144]));
    // Elementweise
    let ops: [(EltOp, fn(f64, f64) -> f64); 9] = [
        (EltOp::Add, |a, b| a + b),
        (EltOp::Mul, |a, b| a * b),
        (EltOp::SiluMul, |a, b| silu(a) * b),
        (EltOp::SigmoidGate, |a, b| a / (1.0 + (-b).exp())),
        (EltOp::Copy, |a, _| a),
        (EltOp::Scale, |a, _| a * 0.75),
        (EltOp::Axpy, |a, b| a + 0.75 * b),
        (EltOp::Silu, |a, _| silu(a)),
        (EltOp::Sigmoid, |a, _| 1.0 / (1.0 + (-a).exp())),
    ];
    for (op, f) in ops {
        let y = run(env, &|k, r| {
            k.eltwise(
                r,
                op,
                ab.addr,
                n as u32,
                bb.addr,
                n as u32,
                1,
                yb.addr,
                n as u32,
                n as u32,
                rows as u32,
                0.75,
            )
        })?;
        let yr: Vec<f64> = (0..n * rows).map(|i| f(a[i] as f64, b[i] as f64)).collect();
        env.push(format!("Elementweise {op:?} 3×2048"), rel_err(&y, &yr));
    }
    // Sigmoid-Gate mit einem b-Wert je Zeile (geteilter Experte)
    let y = run(env, &|k, r| {
        k.eltwise(
            r,
            EltOp::SigmoidGate,
            ab.addr,
            n as u32,
            bb.addr,
            1,
            0,
            yb.addr,
            n as u32,
            n as u32,
            rows as u32,
            0.0,
        )
    })?;
    let yr: Vec<f64> = (0..n * rows)
        .map(|i| a[i] as f64 / (1.0 + (-(b[i / n] as f64)).exp()))
        .collect();
    env.push("Sigmoid-Gate mit Zeilen-Skalar".into(), rel_err(&y, &yr));

    // Embedding
    if let Some(t) = env
        .g
        .tensor("token_embd.weight")
        .filter(|t| t.ty == GgmlType::Q8_0)
        .cloned()
    {
        let e = env.w.wref(&t)?;
        let toks = [0u32, 151_643, (t.dims[1] - 1) as u32];
        let ib = env.ctx.buffer(16, MemKind::Readback)?;
        ib.write(0, &toks)?;
        let kd = t.dims[0] as usize;
        let y = run(env, &|k, r| {
            k.embed(r, &e, ib.addr, yb.addr, kd as u32, toks.len() as u32)
        })?;
        let mut yr = vec![];
        for &tk in &toks {
            yr.extend(row_f32(env.g, &t, tk as usize).iter().map(|&v| v as f64));
        }
        env.push(
            "Embedding Q8_0 (3 Token)".into(),
            rel_err(&y[..kd * 3], &yr),
        );
    }

    // Argmax: 2 Spalten à 248320, bekannte Maxima (inkl. Gleichstand → kleinster Index)
    let nv = 248_320usize;
    let mut v: Vec<f32> = (0..nv * 2).map(|_| env.rng.f()).collect();
    v[123_457] = 5.0;
    v[nv + 200_000] = 7.0;
    v[nv + 200_001] = 7.0;
    let vb = env.buf_f32(&v)?;
    let sb = env
        .ctx
        .buffer(Kernels::argmax_scratch_bytes(nv as u32, 2), MemKind::Device)?;
    let ob = env.ctx.buffer(16, MemKind::Readback)?;
    let mut rec = env.ctx.recorder()?;
    rec.begin()?;
    env.k
        .argmax(&mut rec, vb.addr, nv as u32, nv as u32, 2, sb.addr, ob.addr)?;
    rec.run()?;
    let o: Vec<u32> = ob.read(0, 2)?;
    env.push(
        format!("Argmax 2×248320 → {o:?}"),
        if o == [123_457, 200_000] { 0.0 } else { 1.0 },
    );
    Ok(())
}
