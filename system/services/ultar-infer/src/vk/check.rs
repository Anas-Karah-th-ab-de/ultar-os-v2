//! Pruefung aller Kerne gegen die CPU-Referenz (`quant::dequant_row`, f64-Summen) mit echten Tensoren.
//! Fehlermass: max |gpu − ref| / max |ref| je Spalte (normweise relativ), Grenze 1e-3.
//!
//! Aufteilung: hier Umgebung, Matvec je Format und gemeinsame Referenzen; `fused` (matvec_multi,
//! verschmolzene Kerne), `moe` (MoE und Router), `helpers` (Normen, Elementweise, Embedding, Argmax).
//! Die Reihenfolge der Pruefungen und der Zufallszahlen ist fest (gleiche Ausgabe bei jedem Lauf).

use super::bench::Lcg;
use super::buffer::{Buffer, MemKind};
use super::cmd::Recorder;
use super::ctx::{Ctx, VkResult};
use super::kernels::{EltOp, Kernels, QAct};
use super::weights::{WRef, Weights};
use crate::gguf::{Gguf, TensorInfo};
use crate::quant::{dequant_row, GgmlType};

mod fused;
mod helpers;
mod moe;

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

fn silu(x: f64) -> f64 {
    x / (1.0 + (-x).exp())
}

/// RMSNorm-Referenz ueber `rows` Zeilen der Laenge n, optional mit Gewicht
fn rms_ref(x: &[f32], n: usize, rows: usize, w: Option<&[f32]>) -> Vec<f64> {
    let mut yr = vec![0f64; n * rows];
    for r in 0..rows {
        let s: f64 = x[r * n..(r + 1) * n]
            .iter()
            .map(|&v| v as f64 * v as f64)
            .sum::<f64>()
            / n as f64;
        let sc = 1.0 / (s + 1e-6).sqrt();
        for i in 0..n {
            yr[r * n + i] = match w {
                Some(w) => x[r * n + i] as f64 * sc * w[i] as f64,
                None => x[r * n + i] as f64 * sc,
            };
        }
    }
    yr
}

/// Spaltenweiser Fehler einer Matvec-Ausgabe `y` (m Zeilen je Spalte) gegen die CPU-Referenz mit `x` und,
/// falls gegeben, mit der 8-Bit-gerundeten `xq`. Zeilen in Schritten von `step`, Zeilenversatz `r0` (Experte).
struct ColCheck<'a> {
    g: &'a Gguf,
    t: &'a TensorInfo,
    r0: usize,
    m: usize,
    step: usize,
}

impl ColCheck<'_> {
    fn errs(&self, y: &[f32], x: &[f32], xq: Option<&[f32]>) -> (f64, f64) {
        let (m, kd) = (self.m, self.t.dims[0] as usize);
        let (mut err, mut errq) = (0f64, 0f64);
        for c in 0..y.len() / m {
            let (mut gv, mut rv, mut rq) = (vec![], vec![], vec![]);
            for r in (0..m).step_by(self.step) {
                let row = row_f32(self.g, self.t, self.r0 + r);
                rv.push(dot64(&row, &x[c * kd..(c + 1) * kd]));
                if let Some(xq) = xq {
                    rq.push(dot64(&row, &xq[c * kd..(c + 1) * kd]));
                }
                gv.push(y[c * m + r]);
            }
            err = err.max(rel_err(&gv, &rv));
            if xq.is_some() {
                errq = errq.max(rel_err(&gv, &rq));
            }
        }
        (err, errq)
    }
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
    /// Eine Aufzeichnung aufnehmen, abschicken und auf das Ende warten
    fn exec(&self, f: impl FnOnce(&Kernels, &mut Recorder) -> VkResult<()>) -> VkResult<()> {
        let mut rec = self.ctx.recorder()?;
        rec.begin()?;
        f(&self.k, &mut rec)?;
        rec.run()
    }
    fn readback(&self, bytes: usize) -> VkResult<Buffer> {
        self.ctx.buffer(bytes as u64, MemKind::Readback)
    }

    /// Gewicht eines Tensors; bei 3D nur Experte `e`
    fn expert(&self, t: &TensorInfo, e: u64) -> VkResult<WRef> {
        let mut wr: WRef = self.w.wref(t)?;
        if wr.ne[2] > 1 {
            wr.addr += e * wr.expert_stride();
            wr.ne[2] = 1;
        }
        Ok(wr)
    }

    /// Matvec eines Tensors (bei 3D: Experte `e`) mit `ncols` Spalten, CPU-Referenz auf ≤ max_rows Zeilen
    fn matvec(&mut self, t: &TensorInfo, e: u64, ncols: u32, max_rows: usize) -> VkResult<()> {
        let wr = self.expert(t, e)?;
        let (kdim, m) = (wr.ne[0] as usize, wr.ne[1] as usize);
        let x = self.rand(kdim * ncols as usize);
        let xb = self.buf_f32(&x)?;
        let yb = self.readback(m * ncols as usize * 4)?;
        self.exec(|k, rec| k.matvec(rec, &wr, xb.addr, yb.addr, ncols))?;
        let y: Vec<f32> = yb.read(0, m * ncols as usize)?;
        let step = m.div_ceil(max_rows).max(1);
        let cc = ColCheck {
            g: self.g,
            t,
            r0: e as usize * m,
            m,
            step,
        };
        let (err, _) = cc.errs(&y, &x, None);
        self.push(
            format!("matvec {} {:?} {}×{} N={ncols}", t.name, t.ty, kdim, m),
            err,
        );
        Ok(())
    }

    /// Wie `matvec`, aber ueber quantize_x + matvec_q (8-Bit-Aktivierungen)
    fn matvec_q(&mut self, t: &TensorInfo, e: u64, ncols: u32, max_rows: usize) -> VkResult<()> {
        let wr = self.expert(t, e)?;
        let (kdim, m) = (wr.ne[0] as usize, wr.ne[1] as usize);
        let x = self.rand(kdim * ncols as usize);
        let xb = self.buf_f32(&x)?;
        let qb = self
            .ctx
            .buffer(QAct::bytes(kdim as u32, ncols), MemKind::Device)?;
        let yb = self.readback(m * ncols as usize * 4)?;
        self.exec(|k, rec| {
            let qa = k.quantize_x(rec, xb.addr, kdim as u32, kdim as u32, ncols, qb.addr)?;
            rec.barrier();
            k.matvec_q(rec, &wr, m as u64, &qa, yb.addr, m as u32, false)
        })?;
        let y: Vec<f32> = yb.read(0, m * ncols as usize)?;
        let step = m.div_ceil(max_rows).max(1);
        let xq = quant_x_cpu(&x);
        let cc = ColCheck {
            g: self.g,
            t,
            r0: e as usize * m,
            m,
            step,
        };
        let (err, errq) = cc.errs(&y, &x, Some(&xq));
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
    check_matvecs(&mut env)?;
    fused::check_multi(&mut env)?;
    fused::check_fused(&mut env)?;
    moe::check_moe(&mut env)?;
    moe::check_router(&mut env)?;
    helpers::check_helpers(&mut env)?;
    Ok(env.out)
}

/// Matvec je Format (f32-Weg und 8-Bit-x-Weg), Ausgabekopf und Matrizen mit K = 4096
fn check_matvecs(env: &mut Env) -> VkResult<()> {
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
    if let Some(t) = env.g.tensor("output.weight").cloned() {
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
        if let Some(t) = env.g.tensor(name).cloned() {
            if env.k.has_q(t.ty) {
                env.matvec_q(&t, 0, 1, 997)?;
                env.matvec_q(&t, 0, 8, 211)?;
            }
        }
    }
    Ok(())
}

/// QAct (q, d) einer Spaltenmenge zurueck in f32 (q·d)
fn read_qact(qb: &Buffer, k: usize, ncols: usize) -> VkResult<Vec<f32>> {
    let q: Vec<i8> = qb.read(0, k * ncols)?;
    let d: Vec<f32> = qb.read(k * ncols, k / 32 * ncols)?;
    Ok(q.iter()
        .enumerate()
        .map(|(i, &v)| v as f32 * d[i / 32])
        .collect())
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
