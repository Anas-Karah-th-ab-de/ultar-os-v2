//! MoE (gate+up, down; f32- und 8-Bit-x-Weg) und Router gegen die CPU-Referenz

use super::*;

/// Gewichte einer MoE-Schicht (gate, up, down) als Tensoren
struct MoeT {
    l: String,
    gt: TensorInfo,
    ut: TensorInfo,
    dt: TensorInfo,
}

/// Experten-Auswahl, Gewichte und Eingabe eines MoE-Falls samt Puffern
struct MoeCase {
    ids: Vec<u32>,
    wts: Vec<f32>,
    x: Vec<f32>,
    xb: Buffer,
    idb: Buffer,
    wtb: Buffer,
    hb: Buffer,
    yb: Buffer,
    n_used: usize,
    ncols: usize,
}

impl MoeCase {
    /// Puffer fuer x, IDs, Gewichte, h (n_used·m je Spalte) und y (md je Spalte);
    /// `shape` = [n_used, ncols, m, md]
    fn new(
        env: &Env,
        ids: Vec<u32>,
        wts: Vec<f32>,
        x: Vec<f32>,
        shape: [usize; 4],
    ) -> VkResult<Self> {
        let [n_used, ncols, m, md] = shape;
        let xb = env.buf_f32(&x)?;
        let idb = env.readback(ids.len() * 4)?;
        idb.write(0, &ids)?;
        let wtb = env.buf_f32(&wts)?;
        let hb = env.readback(ncols * n_used * m * 4)?;
        let yb = env.readback(ncols * md * 4)?;
        Ok(MoeCase {
            ids,
            wts,
            x,
            xb,
            idb,
            wtb,
            hb,
            yb,
            n_used,
            ncols,
        })
    }

    /// CPU-Referenz h = silu(gate·x)·(up·x) je Spalte und Experte, mit x bzw. der Eingabe `x`
    fn h_ref(&self, g: &Gguf, mt: &MoeT, x: &[f32], kd: usize, m: usize) -> Vec<f64> {
        let mut href = vec![0f64; self.ncols * self.n_used * m];
        for c in 0..self.ncols {
            let xs = &x[c * kd..(c + 1) * kd];
            for s in 0..self.n_used {
                let e = self.ids[c * self.n_used + s] as usize;
                for r in 0..m {
                    let gr = row_f32(g, &mt.gt, e * m + r);
                    let ur = row_f32(g, &mt.ut, e * m + r);
                    href[(c * self.n_used + s) * m + r] = silu(dot64(&gr, xs)) * dot64(&ur, xs);
                }
            }
        }
        href
    }

    /// CPU-Referenz y = Σ w·(down·h) je Spalte, mit der Eingabe `h`
    fn y_ref(&self, g: &Gguf, dt: &TensorInfo, h: &[f32], m: usize, md: usize) -> Vec<f64> {
        let n_used = self.n_used;
        let mut yref = vec![0f64; self.ncols * md];
        for c in 0..self.ncols {
            for s in 0..n_used {
                let e = self.ids[c * n_used + s] as usize;
                let hs = &h[(c * n_used + s) * m..(c * n_used + s + 1) * m];
                for r in 0..md {
                    let dr = row_f32(g, dt, e * md + r);
                    yref[c * md + r] += self.wts[c * n_used + s] as f64 * dot64(&dr, hs);
                }
            }
        }
        yref
    }
}

/// Je Format der down-Experten eine Schicht: f32-Weg, danach 8-Bit-x-Weg
pub(super) fn check_moe(env: &mut Env) -> VkResult<()> {
    let mut layers = vec![];
    for ty in [GgmlType::Q5K, GgmlType::Q6K] {
        if let Some(t) = env.first(|t| t.name.ends_with("ffn_down_exps.weight") && t.ty == ty) {
            if let Some(layer) = t.name.split('.').nth(1) {
                layers.push(layer.to_string());
            }
        }
    }
    for l in layers {
        let tn = |s: &str| {
            env.g
                .tensor(&format!("blk.{l}.ffn_{s}_exps.weight"))
                .cloned()
        };
        let (Some(gt), Some(ut), Some(dt)) = (tn("gate"), tn("up"), tn("down")) else {
            continue;
        };
        let mt = MoeT { l, gt, ut, dt };
        check_moe_f32(env, &mt)?;
        check_moe_q(env, &mt)?;
    }
    Ok(())
}

/// f32-Weg: gate+up gegen die Referenz, dann down mit der CPU-h als Eingang (getrennte Pruefung)
fn check_moe_f32(env: &mut Env, mt: &MoeT) -> VkResult<()> {
    let (gw, uw, dw) = (
        env.w.wref(&mt.gt)?,
        env.w.wref(&mt.ut)?,
        env.w.wref(&mt.dt)?,
    );
    let (kd, m, ne) = (gw.ne[0] as usize, gw.ne[1] as usize, gw.ne[2] as u32);
    let md = dw.ne[1] as usize;
    let (n_used, ncols) = (8usize, 2usize);
    let x = env.rand(kd * ncols);
    let mut ids = vec![];
    let mut wts = vec![];
    for c in 0..ncols {
        for s in 0..n_used {
            ids.push(((c * 37 + s * 31 + 5) as u32 * 7) % ne);
            wts.push(0.05 + 0.1 * s as f32);
        }
    }
    let mc = MoeCase::new(env, ids, wts, x, [n_used, ncols, m, md])?;
    env.exec(|k, rec| {
        k.moe_gate_up(
            rec,
            &gw,
            &uw,
            mc.xb.addr,
            kd as u32,
            mc.idb.addr,
            n_used as u32,
            mc.hb.addr,
            ncols as u32,
        )
    })?;
    let h: Vec<f32> = mc.hb.read(0, ncols * n_used * m)?;
    let href = mc.h_ref(env.g, mt, &mc.x, kd, m);
    let (l, gty) = (&mt.l, mt.gt.ty);
    env.push(
        format!("MoE gate+up blk.{l} {gty:?} N={ncols}"),
        rel_err(&h, &href),
    );
    let hf: Vec<f32> = href.iter().map(|&v| v as f32).collect();
    check_moe_f32_down(env, mt, &mc, &dw, &hf, m)
}

/// down-Teil von `check_moe_f32` mit der CPU-h als Eingang (getrennte Pruefung)
fn check_moe_f32_down(
    env: &mut Env,
    mt: &MoeT,
    mc: &MoeCase,
    dw: &WRef,
    hf: &[f32],
    m: usize,
) -> VkResult<()> {
    let (n_used, ncols, md) = (mc.n_used, mc.ncols, dw.ne[1] as usize);
    let (l, dty) = (&mt.l, mt.dt.ty);
    mc.hb.write(0, hf)?;
    env.exec(|k, rec| {
        k.moe_down(
            rec,
            dw,
            mc.hb.addr,
            mc.idb.addr,
            mc.wtb.addr,
            n_used as u32,
            mc.yb.addr,
            md as u32,
            ncols as u32,
            false,
        )
    })?;
    let y: Vec<f32> = mc.yb.read(0, ncols * md)?;
    let yref = mc.y_ref(env.g, &mt.dt, hf, m, md);
    env.push(
        format!("MoE down blk.{l} {dty:?} N={ncols}"),
        rel_err(&y, &yref),
    );
    Ok(())
}

/// Experten fuer `check_moe_q`: Spalte 1 hat 4 Experten von Spalte 0 auf anderen Plaetzen,
/// Spalte 2 = Spalte 0 rueckwaerts
fn shared_ids(ne: u32) -> Vec<u32> {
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
    ids
}

/// MoE mit 8-Bit-x (`moe_gate_up_q`, `moe_down_q`): 3 Spalten, die sich Experten teilen
fn check_moe_q(env: &mut Env, mt: &MoeT) -> VkResult<()> {
    let (gw, uw, dw) = (
        env.w.wref(&mt.gt)?,
        env.w.wref(&mt.ut)?,
        env.w.wref(&mt.dt)?,
    );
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
    let wts: Vec<f32> = (0..ncols * n_used)
        .map(|i| 0.05 + 0.03 * i as f32)
        .collect();
    let x = env.rand(kd * ncols);
    let mc = MoeCase::new(env, shared_ids(ne), wts, x, [n_used, ncols, m, md])?;
    let qb = env
        .ctx
        .buffer(QAct::bytes(kd as u32, ncols as u32), MemKind::Device)?;
    env.exec(|k, rec| {
        let qa = k.quantize_x(rec, mc.xb.addr, kd as u32, kd as u32, ncols as u32, qb.addr)?;
        rec.barrier();
        k.moe_gate_up_q(rec, &gw, &uw, &qa, mc.idb.addr, n_used as u32, mc.hb.addr)
    })?;
    let h: Vec<f32> = mc.hb.read(0, ncols * n_used * m)?;
    let xq = quant_x_cpu(&mc.x);
    let href = mc.h_ref(env.g, mt, &mc.x, kd, m);
    let hrefq = mc.h_ref(env.g, mt, &xq, kd, m);
    // Kern genau (gegen Referenz mit derselben 8-Bit-Rundung von x) und Abweichung zu exakt:
    // h = silu(g)·u ist ein Produkt zweier gerundeter Skalarprodukte → Grenze 2·TOL_Q8
    let (l, gty) = (&mt.l, mt.gt.ty);
    env.push(
        format!(
            "MoE gate+up 8-Bit-x blk.{l} {gty:?} N={ncols} gegen 8-Bit-Referenz (geteilte Experten)"
        ),
        rel_err(&h, &hrefq),
    );
    env.push_tol(
        format!("MoE gate+up 8-Bit-x blk.{l} {gty:?} N={ncols} Abweichung zu exakt"),
        rel_err(&h, &href),
        2.0 * TOL_Q8,
    );
    let hf: Vec<f32> = href.iter().map(|&v| v as f32).collect();
    check_moe_q_down(env, mt, &mc, &dw, &hf, m)
}

/// down-Teil von `check_moe_q`: CPU-h als Eingang, 8-Bit-Rundung von h im Kern
fn check_moe_q_down(
    env: &mut Env,
    mt: &MoeT,
    mc: &MoeCase,
    dw: &WRef,
    hf: &[f32],
    m: usize,
) -> VkResult<()> {
    let (n_used, ncols, md) = (mc.n_used, mc.ncols, dw.ne[1] as usize);
    let qhb = env.ctx.buffer(
        QAct::bytes(m as u32, (ncols * n_used) as u32),
        MemKind::Device,
    )?;
    mc.hb.write(0, hf)?;
    env.exec(|k, rec| {
        let qh = k.quantize_x(
            rec,
            mc.hb.addr,
            m as u32,
            m as u32,
            (ncols * n_used) as u32,
            qhb.addr,
        )?;
        rec.barrier();
        k.moe_down_q(
            rec,
            dw,
            &qh,
            mc.idb.addr,
            mc.wtb.addr,
            n_used as u32,
            mc.yb.addr,
            md as u32,
            ncols as u32,
            false,
        )
    })?;
    let y: Vec<f32> = mc.yb.read(0, ncols * md)?;
    let hq = quant_x_cpu(hf);
    let yref = mc.y_ref(env.g, &mt.dt, hf, m, md);
    let yrefq = mc.y_ref(env.g, &mt.dt, &hq, m, md);
    let (l, dty) = (&mt.l, mt.dt.ty);
    env.push(
        format!(
            "MoE down 8-Bit-x blk.{l} {dty:?} N={ncols} gegen 8-Bit-Referenz (geteilte Experten)"
        ),
        rel_err(&y, &yrefq),
    );
    env.push_tol(
        format!("MoE down 8-Bit-x blk.{l} {dty:?} N={ncols} Abweichung zu exakt"),
        rel_err(&y, &yref),
        TOL_Q8,
    );
    Ok(())
}

/// Router (F32 bzw. BF16) mit Softmax, Top-8 und Normierung gegen die Referenz
pub(super) fn check_router(env: &mut Env) -> VkResult<()> {
    for ty in [GgmlType::F32, GgmlType::BF16] {
        let Some(t) = env
            .first(|t| t.name.ends_with("ffn_gate_inp.weight") && t.ty == ty)
            .cloned()
        else {
            continue;
        };
        let wr = env.w.wref(&t)?;
        let (kd, ne) = (wr.ne[0] as usize, wr.ne[1] as usize);
        let (ncols, k) = (3usize, 8usize);
        let x: Vec<f32> = (0..kd * ncols).map(|_| env.rng.f() * 2.0).collect();
        let xb = env.buf_f32(&x)?;
        let lb = env.readback(ne * ncols * 4)?;
        let idb = env.readback(k * ncols * 4)?;
        let wtb = env.readback(k * ncols * 4)?;
        env.exec(|kk, rec| {
            kk.router(
                rec,
                &wr,
                xb.addr,
                kd as u32,
                lb.addr,
                idb.addr,
                wtb.addr,
                k as u32,
                ncols as u32,
                true,
            )
        })?;
        let ids: Vec<u32> = idb.read(0, k * ncols)?;
        let wts: Vec<f32> = wtb.read(0, k * ncols)?;
        let (err, same) = router_err(env.g, &t, &x, &ids, &wts, k);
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

/// Referenz des Routers je Spalte: Softmax, Top-k (Gleichstand → kleinster Index), normierte Gewichte;
/// Fehler der Gewichte und ob die IDs gleich sind (sonst Fehler ≥ 1)
fn router_err(
    g: &Gguf,
    t: &TensorInfo,
    x: &[f32],
    ids: &[u32],
    wts: &[f32],
    k: usize,
) -> (f64, bool) {
    let (kd, ne) = (t.dims[0] as usize, t.dims[1] as usize);
    let ncols = ids.len() / k;
    let mut err = 0f64;
    let mut same = true;
    for c in 0..ncols {
        let logits: Vec<f64> = (0..ne)
            .map(|r| dot64(&row_f32(g, t, r), &x[c * kd..(c + 1) * kd]))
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
    (err, same)
}
