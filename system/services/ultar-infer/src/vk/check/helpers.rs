//! Hilfskerne: RMSNorm, L2-Norm, Elementweise, Embedding, Argmax

use super::*;

/// Elementweise Operation mit ihrer CPU-Referenz f(a, b)
type EltRef = (EltOp, fn(f64, f64) -> f64);

/// Eingaben der Hilfskern-Pruefungen: zwei Zufallsmatrizen 3×2048, ein Gewicht (256) und der Ausgabepuffer
struct Inputs {
    n: usize,
    rows: usize,
    a: Vec<f32>,
    b: Vec<f32>,
    wv: Vec<f32>,
    ab: Buffer,
    bb: Buffer,
    wb: Buffer,
    yb: Buffer,
}

impl Inputs {
    /// Aufzeichnung ausfuehren und die ganze Ausgabe (n·rows) lesen
    fn run(
        &self,
        env: &Env,
        f: impl FnOnce(&Kernels, &mut Recorder) -> VkResult<()>,
    ) -> VkResult<Vec<f32>> {
        env.exec(f)?;
        self.yb.read(0, self.n * self.rows)
    }
}

pub(super) fn check_helpers(env: &mut Env) -> VkResult<()> {
    let (n, rows) = (2048usize, 3usize);
    let a = env.rand(n * rows);
    let b = env.rand(n * rows);
    let wv: Vec<f32> = (0..256).map(|i| 0.5 + i as f32 / 256.0).collect();
    let inp = Inputs {
        ab: env.buf_f32(&a)?,
        bb: env.buf_f32(&b)?,
        wb: env.buf_f32(&wv)?,
        yb: env.readback(n * rows * 4)?,
        n,
        rows,
        a,
        b,
        wv,
    };
    check_norms(env, &inp)?;
    check_eltwise(env, &inp)?;
    check_embed(env, &inp)?;
    check_argmax(env)
}

/// RMSNorm (3×2048 ohne Gewicht, je Kopf 24×256 mit Gewicht) und L2-Norm 48×128
fn check_norms(env: &mut Env, inp: &Inputs) -> VkResult<()> {
    let (n, rows, a) = (inp.n, inp.rows, &inp.a);
    let (ab, wb, yb) = (inp.ab.addr, inp.wb.addr, inp.yb.addr);
    let y = inp.run(env, |k, r| {
        k.rmsnorm(
            r,
            ab,
            n as u32,
            None,
            yb,
            n as u32,
            n as u32,
            rows as u32,
            1e-6,
        )
    })?;
    env.push(
        "RMSNorm 3×2048".into(),
        rel_err(&y, &rms_ref(a, n, rows, None)),
    );
    let y = inp.run(env, |k, r| {
        k.rmsnorm(r, ab, 256, Some((wb, 256)), yb, 256, 256, 24, 1e-6)
    })?;
    env.push(
        "RMSNorm je Kopf 24×256 mit Gewicht".into(),
        rel_err(&y[..6144], &rms_ref(a, 256, 24, Some(&inp.wv))),
    );
    let y = inp.run(env, |k, r| k.l2norm(r, ab, 128, yb, 128, 128, 48, 1e-6))?;
    let mut yr = vec![0f64; 6144];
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
    env.push("L2-Norm 48×128".into(), rel_err(&y[..6144], &yr));
    Ok(())
}

/// Elementweise Operationen 3×2048 und Sigmoid-Gate mit einem b-Wert je Zeile (geteilter Experte)
fn check_eltwise(env: &mut Env, inp: &Inputs) -> VkResult<()> {
    let (n, rows, a, b) = (inp.n, inp.rows, &inp.a, &inp.b);
    let (ab, bb, yb) = (inp.ab.addr, inp.bb.addr, inp.yb.addr);
    let ops: [EltRef; 9] = [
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
    let (nn, rr) = (n as u32, rows as u32);
    for (op, f) in ops {
        let y = inp.run(env, |k, r| {
            k.eltwise(r, op, ab, nn, bb, nn, 1, yb, nn, nn, rr, 0.75)
        })?;
        let yr: Vec<f64> = (0..n * rows).map(|i| f(a[i] as f64, b[i] as f64)).collect();
        env.push(format!("Elementweise {op:?} 3×2048"), rel_err(&y, &yr));
    }
    let y = inp.run(env, |k, r| {
        k.eltwise(r, EltOp::SigmoidGate, ab, nn, bb, 1, 0, yb, nn, nn, rr, 0.0)
    })?;
    let yr: Vec<f64> = (0..n * rows)
        .map(|i| a[i] as f64 / (1.0 + (-(b[i / n] as f64)).exp()))
        .collect();
    env.push("Sigmoid-Gate mit Zeilen-Skalar".into(), rel_err(&y, &yr));
    Ok(())
}

/// Embedding Q8_0 fuer drei Token (erstes, mittleres, letztes)
fn check_embed(env: &mut Env, inp: &Inputs) -> VkResult<()> {
    let Some(t) = env
        .g
        .tensor("token_embd.weight")
        .filter(|t| t.ty == GgmlType::Q8_0)
        .cloned()
    else {
        return Ok(());
    };
    let e = env.w.wref(&t)?;
    let toks = [0u32, 151_643, (t.dims[1] - 1) as u32];
    let ib = env.readback(16)?;
    ib.write(0, &toks)?;
    let kd = t.dims[0] as usize;
    let yb = inp.yb.addr;
    let y = inp.run(env, |k, r| {
        k.embed(r, &e, ib.addr, yb, kd as u32, toks.len() as u32)
    })?;
    let mut yr = vec![];
    for &tk in &toks {
        yr.extend(row_f32(env.g, &t, tk as usize).iter().map(|&v| v as f64));
    }
    env.push(
        "Embedding Q8_0 (3 Token)".into(),
        rel_err(&y[..kd * 3], &yr),
    );
    Ok(())
}

/// Argmax: 2 Spalten à 248320, bekannte Maxima (inkl. Gleichstand → kleinster Index)
fn check_argmax(env: &mut Env) -> VkResult<()> {
    let nv = 248_320usize;
    let mut v: Vec<f32> = (0..nv * 2).map(|_| env.rng.f()).collect();
    v[123_457] = 5.0;
    v[nv + 200_000] = 7.0;
    v[nv + 200_001] = 7.0;
    let vb = env.buf_f32(&v)?;
    let sb = env
        .ctx
        .buffer(Kernels::argmax_scratch_bytes(nv as u32, 2), MemKind::Device)?;
    let ob = env.readback(16)?;
    env.exec(|k, rec| k.argmax(rec, vb.addr, nv as u32, nv as u32, 2, sb.addr, ob.addr))?;
    let o: Vec<u32> = ob.read(0, 2)?;
    env.push(
        format!("Argmax 2×248320 → {o:?}"),
        if o == [123_457, 200_000] { 0.0 } else { 1.0 },
    );
    Ok(())
}
