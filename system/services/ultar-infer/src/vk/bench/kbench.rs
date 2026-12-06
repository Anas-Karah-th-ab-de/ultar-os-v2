//! Mikro-Bench aller Kerne mit echten Tensoren (`ultar-infer kbench`): Matvec-Familien (f32- und 8-Bit-x-Weg),
//! MoE (gate+up, down; zufaellige Experten) und Hilfskerne. Reihenfolge der Messungen wie in der Ausgabe.

use super::{layer_tensors, time_us, Lcg};
use crate::gguf::Gguf;
use crate::quant::GgmlType;
use crate::vk::buffer::{Buffer, MemKind};
use crate::vk::ctx::{Ctx, VkResult};
use crate::vk::kernels::{EltOp, Kernels, QAct};
use crate::vk::weights::{WRef, Weights};

struct Row {
    name: String,
    ncols: u32,
    us: f64,
    bytes: u64,
}

/// Gemeinsamer Zustand einer Messreihe: Kerne, Ein-/Ausgabepuffer, Spaltenzahlen und gesammelte Zeilen
struct Bench<'a> {
    ctx: &'a Ctx,
    k: Kernels,
    xb: Buffer,
    yb: Buffer,
    max_n: u64,
    iters: u32,
    cols: &'a [u32],
    f32_rows: bool,
    rows: Vec<Row>,
}

/// Zufaellige Experten-Auswahl fuer den MoE-Teil und die zugehoerigen Puffer
struct MoeSet {
    gates: Vec<WRef>,
    ups: Vec<WRef>,
    downs: Vec<WRef>,
    n_used: u32,
    ids: Vec<u32>,
    idb: Buffer,
    wtb: Buffer,
    hb: Buffer,
}

/// Mikro-Bench aller Kerne mit echten Tensoren. `ceiling` = gemessene Decke in GB/s.
pub fn kbench(ctx: &Ctx, g: &Gguf, w: &Weights, ceiling: f64, cols: &[u32]) -> VkResult<()> {
    let k = Kernels::new(ctx)?;
    println!("kbench: Subgruppe {}, {} Subgruppen je Gruppe, {} Zeilen je Subgruppe, Decke {ceiling:.1} GB/s", k.sg, k.nsg, k.rows);
    let max_n = 16u64;
    let xb = ctx.buffer(max_n * 8192 * 4, MemKind::Device)?;
    let yb = ctx.buffer(max_n * 524_288 * 4, MemKind::Device)?;
    let mut rng = Lcg(1);
    let xs: Vec<f32> = (0..max_n * 8192).map(|_| rng.f()).collect();
    xb.write(0, &xs)?;
    let mut b = Bench {
        ctx,
        k,
        xb,
        yb,
        max_n,
        iters: 20,
        cols,
        // ULTAR_KB_NOF32: nur den 8-Bit-x-Weg messen
        f32_rows: std::env::var("ULTAR_KB_NOF32").is_err(),
        rows: vec![],
    };
    let filt = std::env::var("ULTAR_KB").unwrap_or_default();
    let mut fams = families(g, w);
    fams.retain(|(n, _)| filt.is_empty() || filt.split(',').any(|f| n.contains(f)));
    b.matvec(&fams)?;
    b.matvec_q(&fams)?;
    if filt.is_empty() || filt.contains("MoE") {
        if let Some(m) = b.moe_set(g, w, &mut rng)? {
            b.moe_f32(&m)?;
            b.moe_q(&m)?;
        }
    }
    // Hilfskerne (N=1 bzw. wie angegeben)
    if filt.is_empty() || filt.contains("hilf") {
        b.helpers(g, w)?;
    }
    print_rows(&b.rows, ceiling)
}

/// Matvec-Familien: (Beschriftung, Tensoren je Schicht), nach Format getrennt
fn families(g: &Gguf, w: &Weights) -> Vec<(String, Vec<WRef>)> {
    let mut fams: Vec<(String, Vec<WRef>)> = vec![];
    if let Some(o) = w.get(g, "output.weight") {
        fams.push((
            format!("output {:?} {}×{}", o.ty, o.ne[1], o.ne[0]),
            vec![o],
        ));
    }
    for suf in [
        "attn_qkv.weight",
        "attn_gate.weight",
        "ssm_out.weight",
        "attn_q.weight",
        "attn_output.weight",
        "ffn_gate_inp.weight",
        "ffn_up_shexp.weight",
        "ffn_down_shexp.weight",
    ] {
        let v = layer_tensors(g, w, suf);
        if let Some(f) = v.first() {
            // nach Format trennen (z. B. Router F32 und BF16)
            for ty in [
                GgmlType::Q8_0,
                GgmlType::F32,
                GgmlType::BF16,
                GgmlType::Q4K,
                GgmlType::Q5K,
                GgmlType::Q6K,
            ] {
                let vv: Vec<WRef> = v.iter().copied().filter(|t| t.ty == ty).collect();
                if !vv.is_empty() {
                    fams.push((format!("{suf} {ty:?} {}→{}", f.ne[0], f.ne[1]), vv));
                }
            }
        }
    }
    for suf in ["ffn_gate_exps.weight", "ffn_down_exps.weight"] {
        let v = layer_tensors(g, w, suf);
        for ty in [GgmlType::Q4K, GgmlType::Q5K, GgmlType::Q6K, GgmlType::Q8_0] {
            let vv: Vec<WRef> = v.iter().copied().filter(|t| t.ty == ty).collect();
            if let Some(f) = vv.first() {
                fams.push((
                    format!(
                        "{suf} alle Experten {ty:?} {}→{}×{}",
                        f.ne[0], f.ne[1], f.ne[2]
                    ),
                    vv,
                ));
            }
        }
    }
    fams
}

/// Mittlere Groesse eines Tensors der Familie in Bytes
fn mean_bytes(ts: &[WRef]) -> u64 {
    ts.iter().map(|t| t.n_bytes).sum::<u64>() / ts.len() as u64
}

impl Bench<'_> {
    fn push(&mut self, name: String, ncols: u32, us: f64, bytes: u64) {
        self.rows.push(Row {
            name,
            ncols,
            us,
            bytes,
        });
    }

    /// f32-Weg aller Familien
    fn matvec(&mut self, fams: &[(String, Vec<WRef>)]) -> VkResult<()> {
        if !self.f32_rows {
            return Ok(());
        }
        for (name, ts) in fams {
            for &n in self.cols {
                let (k, xb, yb) = (&self.k, &self.xb, &self.yb);
                let us = time_us(self.ctx, self.iters, |rec, i| {
                    let t = &ts[i as usize % ts.len()];
                    k.matvec_ex(
                        rec,
                        t,
                        t.rows(),
                        xb.addr,
                        t.ne[0] as u32,
                        yb.addr,
                        t.rows() as u32,
                        n,
                        false,
                    )
                })?;
                self.push(name.clone(), n, us, mean_bytes(ts));
            }
        }
        Ok(())
    }

    /// Integer-Weg (8-Bit-Aktivierungen); Quantisierung einmal je Durchlauf mitgemessen
    fn matvec_q(&mut self, fams: &[(String, Vec<WRef>)]) -> VkResult<()> {
        let qb = self
            .ctx
            .buffer(QAct::bytes(8192, self.max_n as u32), MemKind::Device)?;
        for (name, ts) in fams {
            if !self.k.has_q(ts[0].ty) {
                continue;
            }
            for &n in self.cols {
                let (k, xb, yb) = (&self.k, &self.xb, &self.yb);
                let us = time_us(self.ctx, self.iters, |rec, i| {
                    let t = &ts[i as usize % ts.len()];
                    let qa =
                        k.quantize_x(rec, xb.addr, t.ne[0] as u32, t.ne[0] as u32, n, qb.addr)?;
                    rec.barrier();
                    k.matvec_q(rec, t, t.rows(), &qa, yb.addr, t.rows() as u32, false)
                })?;
                self.push(format!("{name} [8-Bit-x]"), n, us, mean_bytes(ts));
            }
        }
        Ok(())
    }

    /// MoE (je Schicht 8 Experten je Spalte, zufaellig); None ohne vollstaendige Experten-Tensoren
    fn moe_set(&self, g: &Gguf, w: &Weights, rng: &mut Lcg) -> VkResult<Option<MoeSet>> {
        let gates = layer_tensors(g, w, "ffn_gate_exps.weight");
        let ups = layer_tensors(g, w, "ffn_up_exps.weight");
        let downs = layer_tensors(g, w, "ffn_down_exps.weight");
        if gates.is_empty() || gates.len() != ups.len() || ups.len() != downs.len() {
            return Ok(None);
        }
        let (ctx, max_n) = (self.ctx, self.max_n);
        let n_exp = gates[0].ne[2] as u32;
        let n_used = 8u32;
        let idb = ctx.buffer(max_n * 8 * 4, MemKind::Device)?;
        let wtb = ctx.buffer(max_n * 8 * 4, MemKind::Device)?;
        let hb = ctx.buffer(max_n * 8 * 512 * 4, MemKind::Device)?;
        let mut ids = vec![];
        for _ in 0..max_n {
            let mut sel: Vec<u32> = vec![];
            while sel.len() < n_used as usize {
                let e = rng.next_u32() % n_exp;
                if !sel.contains(&e) {
                    sel.push(e);
                }
            }
            ids.extend(sel);
        }
        idb.write(0, &ids)?;
        wtb.write(0, &vec![1.0f32 / n_used as f32; (max_n * 8) as usize])?;
        Ok(Some(MoeSet {
            gates,
            ups,
            downs,
            n_used,
            ids,
            idb,
            wtb,
            hb,
        }))
    }

    /// MoE im f32-Weg: gate+up und down je Format
    fn moe_f32(&mut self, m: &MoeSet) -> VkResult<()> {
        if !self.f32_rows {
            return Ok(());
        }
        let n_used = m.n_used;
        for &n in self.cols {
            let (k, xb) = (&self.k, &self.xb);
            let bytes = 2 * n_used as u64 * m.gates[0].expert_stride() * n as u64;
            let us = time_us(self.ctx, self.iters, |rec, i| {
                let l = i as usize % m.gates.len();
                k.moe_gate_up(
                    rec,
                    &m.gates[l],
                    &m.ups[l],
                    xb.addr,
                    2048,
                    m.idb.addr,
                    n_used,
                    m.hb.addr,
                    n,
                )
            })?;
            let name = format!("MoE gate+up {:?} 8×(2048→512)·2", m.gates[0].ty);
            self.push(name, n, us, bytes);
            for ty in [GgmlType::Q5K, GgmlType::Q6K] {
                let dd: Vec<WRef> = m.downs.iter().copied().filter(|t| t.ty == ty).collect();
                if dd.is_empty() {
                    continue;
                }
                let bytes = n_used as u64 * dd[0].expert_stride() * n as u64;
                let (k, yb) = (&self.k, &self.yb);
                let us = time_us(self.ctx, self.iters, |rec, i| {
                    let t = &dd[i as usize % dd.len()];
                    k.moe_down(
                        rec, t, m.hb.addr, m.idb.addr, m.wtb.addr, n_used, yb.addr, 2048, n, false,
                    )
                })?;
                self.push(format!("MoE down {ty:?} 8×(512→2048)"), n, us, bytes);
            }
        }
        Ok(())
    }

    /// 8-Bit-x-Weg (Quantisierung von x bzw. h mitgemessen); Bytes = verschiedene Experten je Aufruf.
    /// "geteilt": Spalte c nimmt die Experten von Spalte c/2 (Haelfte der Experten doppelt, wie bei Entwuerfen)
    fn moe_q(&mut self, m: &MoeSet) -> VkResult<()> {
        let (ctx, max_n) = (self.ctx, self.max_n);
        let qxb = ctx.buffer(QAct::bytes(2048, max_n as u32), MemKind::Device)?;
        let qhb = ctx.buffer(QAct::bytes(512, max_n as u32 * 8), MemKind::Device)?;
        let ids_shared: Vec<u32> = (0..max_n as usize)
            .flat_map(|c| m.ids[(c / 2) * 8..(c / 2) * 8 + 8].to_vec())
            .collect();
        let idb2 = ctx.buffer(max_n * 8 * 4, MemKind::Device)?;
        idb2.write(0, &ids_shared)?;
        for (tag, idv, idbuf) in [("", &m.ids, &m.idb), (" geteilt", &ids_shared, &idb2)] {
            for &n in self.cols {
                let mut uniq: Vec<u32> = idv[..n as usize * 8].to_vec();
                uniq.sort();
                uniq.dedup();
                let ne = uniq.len() as u64;
                let (k, xb) = (&self.k, &self.xb);
                let bytes = 2 * ne * m.gates[0].expert_stride();
                let us = time_us(ctx, self.iters, |rec, i| {
                    let l = i as usize % m.gates.len();
                    let qa = k.quantize_x(rec, xb.addr, 2048, 2048, n, qxb.addr)?;
                    rec.barrier();
                    k.moe_gate_up_q(
                        rec,
                        &m.gates[l],
                        &m.ups[l],
                        &qa,
                        idbuf.addr,
                        m.n_used,
                        m.hb.addr,
                    )
                })?;
                let name = format!("MoE gate+up {:?} [8-Bit-x]{tag}", m.gates[0].ty);
                self.push(name, n, us, bytes);
                self.moe_down_q(m, n, ne, &qhb, idbuf, tag)?;
            }
        }
        Ok(())
    }

    /// MoE down im 8-Bit-x-Weg je Format (Teil von `moe_q`)
    fn moe_down_q(
        &mut self,
        m: &MoeSet,
        n: u32,
        ne: u64,
        qhb: &Buffer,
        idbuf: &Buffer,
        tag: &str,
    ) -> VkResult<()> {
        let n_used = m.n_used;
        for ty in [GgmlType::Q5K, GgmlType::Q6K] {
            let dd: Vec<WRef> = m.downs.iter().copied().filter(|t| t.ty == ty).collect();
            if dd.is_empty() {
                continue;
            }
            let (k, yb) = (&self.k, &self.yb);
            let bytes = ne * dd[0].expert_stride();
            let us = time_us(self.ctx, self.iters, |rec, i| {
                let t = &dd[i as usize % dd.len()];
                let qh = k.quantize_x(rec, m.hb.addr, 512, 512, n * n_used, qhb.addr)?;
                rec.barrier();
                k.moe_down_q(
                    rec, t, &qh, idbuf.addr, m.wtb.addr, n_used, yb.addr, 2048, n, false,
                )
            })?;
            self.push(format!("MoE down {ty:?} [8-Bit-x]{tag}"), n, us, bytes);
        }
        Ok(())
    }

    /// Hilfskerne: Router, RMSNorm, SiLU·Mul, Argmax, Embedding
    fn helpers(&mut self, g: &Gguf, w: &Weights) -> VkResult<()> {
        let (ctx, iters, max_n) = (self.ctx, self.iters, self.max_n);
        let rt = layer_tensors(g, w, "ffn_gate_inp.weight");
        if let Some(r) = rt.iter().find(|t| t.ty == GgmlType::F32) {
            let lb = ctx.buffer(max_n * 256 * 4, MemKind::Device)?;
            let idb = ctx.buffer(max_n * 8 * 4, MemKind::Device)?;
            let wtb = ctx.buffer(max_n * 8 * 4, MemKind::Device)?;
            let (k, xb) = (&self.k, &self.xb);
            let us = time_us(ctx, iters, |rec, _| {
                k.router(
                    rec, r, xb.addr, 2048, lb.addr, idb.addr, wtb.addr, 8, 1, true,
                )
            })?;
            self.push("Router F32 256×2048 + Top-8".into(), 1, us, r.n_bytes);
        }
        let (k, xb, yb) = (&self.k, &self.xb, &self.yb);
        let us = time_us(ctx, iters, |rec, _| {
            k.rmsnorm(rec, xb.addr, 2048, None, yb.addr, 2048, 2048, 1, 1e-6)
        })?;
        self.push("RMSNorm 2048".into(), 1, us, 16384);
        let (k, xb, yb) = (&self.k, &self.xb, &self.yb);
        let us = time_us(ctx, iters, |rec, _| {
            k.rmsnorm(rec, xb.addr, 256, None, yb.addr, 256, 256, 16, 1e-6)
        })?;
        self.push("RMSNorm je Kopf 16×256".into(), 1, us, 32768);
        let (k, xb, yb) = (&self.k, &self.xb, &self.yb);
        let us = time_us(ctx, iters, |rec, _| {
            k.elt(rec, EltOp::SiluMul, xb.addr, xb.addr + 16384, yb.addr, 2048)
        })?;
        self.push("SiLU·Mul 2048".into(), 1, us, 24576);
        self.helpers_out(g, w)
    }

    /// Hilfskerne am Ausgang: Argmax ueber das Vokabular, Embedding Q8_0
    fn helpers_out(&mut self, g: &Gguf, w: &Weights) -> VkResult<()> {
        let (ctx, iters, max_n) = (self.ctx, self.iters, self.max_n);
        let sb = ctx.buffer(
            Kernels::argmax_scratch_bytes(248_320, max_n as u32),
            MemKind::Device,
        )?;
        let ob = ctx.buffer(64, MemKind::Device)?;
        let (k, yb) = (&self.k, &self.yb);
        let us = time_us(ctx, iters, |rec, _| {
            k.argmax(rec, yb.addr, 248_320, 248_320, 1, sb.addr, ob.addr)
        })?;
        self.push("Argmax 248320".into(), 1, us, 248_320 * 4);
        if let Some(e) = w
            .get(g, "token_embd.weight")
            .filter(|e| e.ty == GgmlType::Q8_0)
        {
            ob.write(0, &[1000u32])?;
            let (k, xb) = (&self.k, &self.xb);
            let us = time_us(ctx, iters, |rec, _| {
                k.embed(rec, &e, ob.addr, xb.addr, 2048, 1)
            })?;
            self.push("Embedding Q8_0".into(), 1, us, e.row_bytes);
        }
        Ok(())
    }
}

fn print_rows(rows: &[Row], ceiling: f64) -> VkResult<()> {
    println!(
        "{:<52} {:>3} {:>10} {:>9} {:>7}",
        "Kern", "N", "µs", "GB/s", "%Decke"
    );
    for r in rows {
        let gbs = r.bytes as f64 / r.us / 1e3;
        println!(
            "{:<52} {:>3} {:>10.1} {:>9.1} {:>6.0}%",
            r.name,
            r.ncols,
            r.us,
            gbs,
            gbs / ceiling * 100.0
        );
    }
    Ok(())
}
