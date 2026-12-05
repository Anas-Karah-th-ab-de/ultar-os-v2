//! Messungen: Bandbreite (R0, `ultar-infer bw`) und Mikro-Bench der Kerne (`ultar-infer kbench`).
//! Zeiten kommen aus Grafik-Zeitstempeln (vor/nach einer Folge von Dispatches mit Barrieren).

use std::time::Instant;

use super::buffer::MemKind;
use super::cmd::Recorder;
use super::ctx::{Ctx, VkResult};
use super::kernels::{EltOp, Kernels};
use super::weights::{WRef, Weights};
use crate::gguf::Gguf;
use crate::quant::GgmlType;

/// Liest `data` einmal komplett (ein Thread, nur SSE2-faehige Schleife) → GB/s
pub fn cpu_read_gbs(data: &[u8]) -> f64 {
    let t0 = Instant::now();
    let mut acc = [0u64; 8];
    let (pre, mid, post) = bytemuck::pod_align_to::<u8, [u64; 8]>(data);
    for c in mid {
        for i in 0..8 {
            acc[i] = acc[i].wrapping_add(c[i]);
        }
    }
    let tail: u64 = pre.iter().chain(post).map(|&b| b as u64).sum();
    let s = acc.iter().fold(tail, |a, &b| a.wrapping_add(b));
    std::hint::black_box(s);
    data.len() as f64 / t0.elapsed().as_secs_f64() / 1e9
}

/// Wie `cpu_read_gbs`, aber mit `threads` Threads (nur zur Einordnung; der Rechenweg haengt nicht davon ab)
pub fn cpu_read_gbs_mt(data: &[u8], threads: usize) -> f64 {
    let t0 = Instant::now();
    let chunk = data.len().div_ceil(threads);
    std::thread::scope(|s| {
        for c in data.chunks(chunk) {
            s.spawn(move || {
                let (_, mid, _) = bytemuck::pod_align_to::<u8, [u64; 8]>(c);
                let mut acc = [0u64; 8];
                for v in mid {
                    for i in 0..8 {
                        acc[i] = acc[i].wrapping_add(v[i]);
                    }
                }
                std::hint::black_box(acc);
            });
        }
    });
    data.len() as f64 / t0.elapsed().as_secs_f64() / 1e9
}

/// Zeit je Durchlauf (µs): `f(rec, i)` wird `iters`-mal mit Barriere aufgezeichnet, ein Vorlauf vorweg.
/// Lange Folgen werden auf mehrere Befehlspuffer (je ≤ ~150 ms) verteilt, damit der Treiber
/// keine Zeitueberschreitung meldet; gemessen wird nur zwischen den Zeitstempeln.
pub fn time_us<F>(ctx: &Ctx, iters: u32, mut f: F) -> VkResult<f64>
where
    F: FnMut(&mut Recorder, u32) -> VkResult<()>,
{
    let mut rec = ctx.recorder()?;
    // Vorlauf (Pipelines bauen, Seiten anfassen) und Schaetzung der Dauer
    rec.begin()?;
    f(&mut rec, 0)?;
    rec.run()?;
    rec.begin()?;
    let a = rec.timestamp();
    f(&mut rec, 0)?;
    let b = rec.timestamp();
    rec.run()?;
    let t = rec.times_ns()?;
    let one = (t[b as usize] - t[a as usize]).max(1.0);
    let per_batch = ((150e6 / one) as u32).clamp(1, iters);
    let mut total = 0.0;
    let mut i = 0;
    while i < iters {
        let n = per_batch.min(iters - i);
        rec.begin()?;
        let a = rec.timestamp();
        for j in 0..n {
            f(&mut rec, i + j)?;
            rec.barrier();
        }
        let b = rec.timestamp();
        rec.run()?;
        let t = rec.times_ns()?;
        total += t[b as usize] - t[a as usize];
        i += n;
    }
    Ok(total / iters as f64 / 1e3)
}

/// GB/s des reinen Lesekerns ueber die Bereiche (bestes aus mehreren Rastern/Mustern) + Beschreibung
pub fn gpu_read_gbs(
    ctx: &Ctx,
    k: &Kernels,
    ranges: &[(u64, u64)],
    flag: u64,
) -> VkResult<(f64, String)> {
    let total: u64 = ranges.iter().map(|r| r.1).sum();
    let mut best = (0.0, String::new());
    let mut cfgs: Vec<(u32, u32, u32)> = vec![];
    for g in [256u32, 1024, 4096] {
        cfgs.push((g, 0, 256));
    }
    for ch in [64u32, 256, 1024] {
        for g in [1024u32, 4096, 16384] {
            for l in [64u32, 128] {
                cfgs.push((g, ch, l));
            }
        }
    }
    for (groups, ch, local) in cfgs {
        let us = time_us(ctx, 2, |rec, _| {
            for &(a, n) in ranges {
                k.bw_read(rec, a, n / 16, flag, groups, ch, local)?;
            }
            Ok(())
        })?;
        let gbs = total as f64 / us / 1e3;
        if gbs > best.0 {
            best = (
                gbs,
                format!(
                    "{groups} Gruppen × {local} Threads, Abschnitt {} B",
                    ch * 16
                ),
            );
        }
    }
    Ok(best)
}

/// Erster Zugriff der Grafik auf alle Gewichte (Seiten anheften/anlegen): Sekunden (Wanduhr)
pub fn touch_weights(ctx: &Ctx, w: &Weights) -> VkResult<f64> {
    let k = Kernels::new(ctx)?;
    let flag = ctx.buffer(16, MemKind::Readback)?;
    let t0 = Instant::now();
    let mut rec = ctx.recorder()?;
    rec.begin()?;
    for (a, n) in w.ranges() {
        k.bw_read(&mut rec, a, n / 16, flag.addr, 1024, 256, 128)?;
    }
    rec.submit()?;
    rec.wait(std::time::Duration::from_secs(600))?;
    Ok(t0.elapsed().as_secs_f64())
}

/// R0: Bandbreitentest. Gibt die gemessene Decke (GB/s, Grafik auf Gewichten bzw. Geraetespeicher) zurueck.
pub fn bw(ctx: &Ctx, model: Option<(&Gguf, &Weights)>) -> VkResult<f64> {
    let k = Kernels::new(ctx)?;
    let flag = ctx.buffer(16, MemKind::Readback)?;
    println!(
        "Geraet: {} (Subgruppe {}..{})",
        ctx.info().name,
        ctx.info().subgroup_min,
        ctx.info().subgroup_max
    );

    // Geraetespeicher 2 × 3 GiB
    let sz = 3u64 << 30;
    let bufs = [
        ctx.buffer(sz, MemKind::Device)?,
        ctx.buffer(sz, MemKind::Device)?,
    ];
    let mut rec = ctx.recorder()?;
    rec.begin()?;
    for b in &bufs {
        rec.fill(b, 0, sz, 0x01020304);
    }
    rec.run()?;
    let ranges: Vec<(u64, u64)> = bufs.iter().map(|b| (b.addr, sz)).collect();
    let (g_dev, grp) = gpu_read_gbs(ctx, &k, &ranges, flag.addr)?;
    println!("Grafik liest Geraetespeicher (6,4 GB): {g_dev:.1} GB/s ({grp})");
    drop(bufs);

    let rb = ctx.buffer(2u64 << 30, MemKind::Readback)?;
    let mut rec = ctx.recorder()?;
    rec.begin()?;
    rec.fill(&rb, 0, 2u64 << 30, 7);
    rec.run()?;
    let (g_rb, _) = gpu_read_gbs(ctx, &k, &[(rb.addr, 2u64 << 30)], flag.addr)?;
    println!("Grafik liest Prozessor-gecachten Speicher (2,1 GB): {g_rb:.1} GB/s");
    drop(rb);

    let mut ceiling = g_dev;
    if let Some((g, w)) = model {
        // groesste Tensoren bis ≥ 6 GB zusammen
        let mut ts: Vec<_> = g.tensors.iter().collect();
        ts.sort_by_key(|t| std::cmp::Reverse(t.n_bytes));
        let mut ranges = vec![];
        let mut tot = 0u64;
        for t in ts {
            if tot >= 6_000_000_000 {
                break;
            }
            let n = (t.n_bytes as u64) / 16 * 16;
            ranges.push((w.wref(t)?.addr.next_multiple_of(16), n - 16));
            tot += n - 16;
        }
        let (g_w, grp) = gpu_read_gbs(ctx, &k, &ranges, flag.addr)?;
        println!(
            "Grafik liest Modellgewichte ({:?}, {:.1} GB in {} Tensoren): {g_w:.1} GB/s ({grp})",
            w.mode,
            tot as f64 / 1e9,
            ranges.len()
        );
        ceiling = g_w;
        let c1 = cpu_read_gbs(&g.map[..]);
        println!(
            "Prozessor liest Modell-mmap ({:.1} GB, 1 Thread): {c1:.1} GB/s",
            g.map.len() as f64 / 1e9
        );
    }

    // Prozessor: 4 GB anonymer Speicher
    let v = vec![1u8; 4 << 30];
    let c1 = cpu_read_gbs(&v);
    let c1b = cpu_read_gbs(&v);
    let cmt = cpu_read_gbs_mt(&v, 8);
    let cmt16 = cpu_read_gbs_mt(&v, 16);
    println!("Prozessor liest 4,3 GB: 1 Thread {:.1} GB/s, 8 Threads {cmt:.1} GB/s, 16 Threads {cmt16:.1} GB/s", c1.max(c1b));
    Ok(ceiling)
}

/// Einfacher Zufallsgenerator (fest, reproduzierbar)
pub struct Lcg(pub u64);
impl Lcg {
    pub fn next_u32(&mut self) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 33) as u32
    }
    /// gleichverteilt in [-1, 1)
    pub fn f(&mut self) -> f32 {
        (self.next_u32() as f32 / (1u64 << 31) as f32) - 1.0
    }
}

/// Alle Tensoren `blk.<i>.<suffix>` in Schichtreihenfolge
pub fn layer_tensors(g: &Gguf, w: &Weights, suffix: &str) -> Vec<WRef> {
    (0..64)
        .filter_map(|i| w.get(g, &format!("blk.{i}.{suffix}")))
        .collect()
}

struct Row {
    name: String,
    ncols: u32,
    us: f64,
    bytes: u64,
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
    let mut rows: Vec<Row> = vec![];
    let iters = 20u32;

    // Matvec-Familien: (Beschriftung, Tensoren je Schicht)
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
    let filt = std::env::var("ULTAR_KB").unwrap_or_default();
    fams.retain(|(n, _)| filt.is_empty() || filt.split(',').any(|f| n.contains(f)));
    // ULTAR_KB_NOF32: nur den 8-Bit-x-Weg messen
    let f32_rows = std::env::var("ULTAR_KB_NOF32").is_err();
    for (name, ts) in fams.iter().filter(|_| f32_rows) {
        for &n in cols {
            let bytes = ts.iter().map(|t| t.n_bytes).sum::<u64>() / ts.len() as u64;
            let us = time_us(ctx, iters, |rec, i| {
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
            rows.push(Row {
                name: name.clone(),
                ncols: n,
                us,
                bytes,
            });
        }
    }

    // Integer-Weg (8-Bit-Aktivierungen); Quantisierung einmal je Durchlauf mitgemessen
    let qb = ctx.buffer(
        super::kernels::QAct::bytes(8192, max_n as u32),
        MemKind::Device,
    )?;
    for (name, ts) in &fams {
        if !k.has_q(ts[0].ty) {
            continue;
        }
        for &n in cols {
            let bytes = ts.iter().map(|t| t.n_bytes).sum::<u64>() / ts.len() as u64;
            let us = time_us(ctx, iters, |rec, i| {
                let t = &ts[i as usize % ts.len()];
                let qa = k.quantize_x(rec, xb.addr, t.ne[0] as u32, t.ne[0] as u32, n, qb.addr)?;
                rec.barrier();
                k.matvec_q(rec, t, t.rows(), &qa, yb.addr, t.rows() as u32, false)
            })?;
            rows.push(Row {
                name: format!("{name} [8-Bit-x]"),
                ncols: n,
                us,
                bytes,
            });
        }
    }

    // MoE (je Schicht 8 Experten je Spalte, zufaellig)
    let gates = layer_tensors(g, w, "ffn_gate_exps.weight");
    let ups = layer_tensors(g, w, "ffn_up_exps.weight");
    let downs = layer_tensors(g, w, "ffn_down_exps.weight");
    if !gates.is_empty()
        && gates.len() == ups.len()
        && ups.len() == downs.len()
        && (filt.is_empty() || filt.contains("MoE"))
    {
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
        let qxb = ctx.buffer(
            super::kernels::QAct::bytes(2048, max_n as u32),
            MemKind::Device,
        )?;
        let qhb = ctx.buffer(
            super::kernels::QAct::bytes(512, max_n as u32 * 8),
            MemKind::Device,
        )?;
        for &n in cols.iter().filter(|_| f32_rows) {
            let bytes = 2 * n_used as u64 * gates[0].expert_stride() * n as u64;
            let us = time_us(ctx, iters, |rec, i| {
                let l = i as usize % gates.len();
                k.moe_gate_up(
                    rec, &gates[l], &ups[l], xb.addr, 2048, idb.addr, n_used, hb.addr, n,
                )
            })?;
            rows.push(Row {
                name: format!("MoE gate+up {:?} 8×(2048→512)·2", gates[0].ty),
                ncols: n,
                us,
                bytes,
            });
            for ty in [GgmlType::Q5K, GgmlType::Q6K] {
                let dd: Vec<WRef> = downs.iter().copied().filter(|t| t.ty == ty).collect();
                if dd.is_empty() {
                    continue;
                }
                let bytes = n_used as u64 * dd[0].expert_stride() * n as u64;
                let us = time_us(ctx, iters, |rec, i| {
                    let t = &dd[i as usize % dd.len()];
                    k.moe_down(
                        rec, t, hb.addr, idb.addr, wtb.addr, n_used, yb.addr, 2048, n, false,
                    )
                })?;
                rows.push(Row {
                    name: format!("MoE down {ty:?} 8×(512→2048)"),
                    ncols: n,
                    us,
                    bytes,
                });
            }
        }
        // 8-Bit-x-Weg (Quantisierung von x bzw. h mitgemessen); Bytes = verschiedene Experten je Aufruf.
        // "geteilt": Spalte c nimmt die Experten von Spalte c/2 (Haelfte der Experten doppelt, wie bei Entwuerfen)
        let ids_shared: Vec<u32> = (0..max_n as usize)
            .flat_map(|c| ids[(c / 2) * 8..(c / 2) * 8 + 8].to_vec())
            .collect();
        let idb2 = ctx.buffer(max_n * 8 * 4, MemKind::Device)?;
        idb2.write(0, &ids_shared)?;
        for (tag, idv, idbuf) in [("", &ids, &idb), (" geteilt", &ids_shared, &idb2)] {
            for &n in cols {
                let mut uniq: Vec<u32> = idv[..n as usize * 8].to_vec();
                uniq.sort();
                uniq.dedup();
                let ne = uniq.len() as u64;
                let bytes = 2 * ne * gates[0].expert_stride();
                let us = time_us(ctx, iters, |rec, i| {
                    let l = i as usize % gates.len();
                    let qa = k.quantize_x(rec, xb.addr, 2048, 2048, n, qxb.addr)?;
                    rec.barrier();
                    k.moe_gate_up_q(rec, &gates[l], &ups[l], &qa, idbuf.addr, n_used, hb.addr)
                })?;
                rows.push(Row {
                    name: format!("MoE gate+up {:?} [8-Bit-x]{tag}", gates[0].ty),
                    ncols: n,
                    us,
                    bytes,
                });
                for ty in [GgmlType::Q5K, GgmlType::Q6K] {
                    let dd: Vec<WRef> = downs.iter().copied().filter(|t| t.ty == ty).collect();
                    if dd.is_empty() {
                        continue;
                    }
                    let bytes = ne * dd[0].expert_stride();
                    let us = time_us(ctx, iters, |rec, i| {
                        let t = &dd[i as usize % dd.len()];
                        let qh = k.quantize_x(rec, hb.addr, 512, 512, n * n_used, qhb.addr)?;
                        rec.barrier();
                        k.moe_down_q(
                            rec, t, &qh, idbuf.addr, wtb.addr, n_used, yb.addr, 2048, n, false,
                        )
                    })?;
                    rows.push(Row {
                        name: format!("MoE down {ty:?} [8-Bit-x]{tag}"),
                        ncols: n,
                        us,
                        bytes,
                    });
                }
            }
        }
    }

    // Hilfskerne (N=1 bzw. wie angegeben)
    if !filt.is_empty() && !filt.contains("hilf") {
        return print_rows(&rows, ceiling);
    }
    let rt = layer_tensors(g, w, "ffn_gate_inp.weight");
    if let Some(r) = rt.iter().find(|t| t.ty == GgmlType::F32) {
        let lb = ctx.buffer(max_n * 256 * 4, MemKind::Device)?;
        let idb = ctx.buffer(max_n * 8 * 4, MemKind::Device)?;
        let wtb = ctx.buffer(max_n * 8 * 4, MemKind::Device)?;
        let us = time_us(ctx, iters, |rec, _| {
            k.router(
                rec, r, xb.addr, 2048, lb.addr, idb.addr, wtb.addr, 8, 1, true,
            )
        })?;
        rows.push(Row {
            name: "Router F32 256×2048 + Top-8".into(),
            ncols: 1,
            us,
            bytes: r.n_bytes,
        });
    }
    let us = time_us(ctx, iters, |rec, _| {
        k.rmsnorm(rec, xb.addr, 2048, None, yb.addr, 2048, 2048, 1, 1e-6)
    })?;
    rows.push(Row {
        name: "RMSNorm 2048".into(),
        ncols: 1,
        us,
        bytes: 16384,
    });
    let us = time_us(ctx, iters, |rec, _| {
        k.rmsnorm(rec, xb.addr, 256, None, yb.addr, 256, 256, 16, 1e-6)
    })?;
    rows.push(Row {
        name: "RMSNorm je Kopf 16×256".into(),
        ncols: 1,
        us,
        bytes: 32768,
    });
    let us = time_us(ctx, iters, |rec, _| {
        k.elt(rec, EltOp::SiluMul, xb.addr, xb.addr + 16384, yb.addr, 2048)
    })?;
    rows.push(Row {
        name: "SiLU·Mul 2048".into(),
        ncols: 1,
        us,
        bytes: 24576,
    });
    let sb = ctx.buffer(
        Kernels::argmax_scratch_bytes(248_320, max_n as u32),
        MemKind::Device,
    )?;
    let ob = ctx.buffer(64, MemKind::Device)?;
    let us = time_us(ctx, iters, |rec, _| {
        k.argmax(rec, yb.addr, 248_320, 248_320, 1, sb.addr, ob.addr)
    })?;
    rows.push(Row {
        name: "Argmax 248320".into(),
        ncols: 1,
        us,
        bytes: 248_320 * 4,
    });
    if let Some(e) = w
        .get(g, "token_embd.weight")
        .filter(|e| e.ty == GgmlType::Q8_0)
    {
        ob.write(0, &[1000u32])?;
        let us = time_us(ctx, iters, |rec, _| {
            k.embed(rec, &e, ob.addr, xb.addr, 2048, 1)
        })?;
        rows.push(Row {
            name: "Embedding Q8_0".into(),
            ncols: 1,
            us,
            bytes: e.row_bytes,
        });
    }

    print_rows(&rows, ceiling)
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
