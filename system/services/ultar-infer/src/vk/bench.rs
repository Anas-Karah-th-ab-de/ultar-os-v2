//! Messungen: Bandbreite (R0, `ultar-infer bw`) und Mikro-Bench der Kerne (`ultar-infer kbench`).
//! Zeiten kommen aus Grafik-Zeitstempeln (vor/nach einer Folge von Dispatches mit Barrieren).

use std::time::Instant;

use super::buffer::MemKind;
use super::cmd::Recorder;
use super::ctx::{Ctx, VkResult};
use super::kernels::Kernels;
use super::weights::{WRef, Weights};
use crate::gguf::Gguf;

mod kbench;
mod mmbench;
pub use kbench::kbench;
pub use mmbench::mmbench;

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

/// Kosten je Rechenauftrag (`ultar-infer disp`, Grafik-Zeitstempel): kleine Auftraege (1 KiB lesen, eine Gruppe)
/// mit und ohne Barriere dazwischen, dazu Auftraege in der Groesse eines Matvec (4 MiB lesen) mit Barriere. Ein
/// Token rechnet rund 600 Auftraege; damit lassen sich Kerne (Ultar, Linux xe/i915) Auftrag fuer Auftrag vergleichen.
pub fn disp(ctx: &Ctx) -> VkResult<()> {
    let k = Kernels::new(ctx)?;
    let flag = ctx.buffer(16, MemKind::Readback)?;
    let sz = 64u64 << 20;
    let buf = ctx.buffer(sz, MemKind::Device)?;
    let mut rec = ctx.recorder()?;
    rec.begin()?;
    rec.fill(&buf, 0, sz, 1);
    rec.run()?;
    let small = |rec: &mut Recorder| k.bw_read(rec, buf.addr, 64, flag.addr, 1, 0, 64);
    let with = time_us(ctx, 4000, |rec, _| small(rec))?;
    let without = time_us(ctx, 400, |rec, _| (0..10).try_for_each(|_| small(rec)))? / 10.0;
    let mid = time_us(ctx, 2000, |rec, i| {
        let off = (i as u64 % 16) << 22;
        k.bw_read(rec, buf.addr + off, (4 << 20) / 16, flag.addr, 256, 0, 256)
    })?;
    println!(
        "Auftrag klein mit Barriere {with:.2} µs, ohne Barriere {without:.2} µs; 4 MiB lesen mit Barriere {mid:.2} µs ({:.1} GB/s)",
        (4u64 << 20) as f64 / mid / 1e3
    );
    drop(buf);
    disp_wide(ctx, &k, flag.addr)
}

/// Grosser Speicher wie ein Modell (24 GB in Puffern zu 2 GB; der Ultar-Kern nimmt Grafikpuffer bis 4 GiB): der Reihe nach lesen (GB/s) und verstreut je
/// 64 KiB aus immer anderen 2-MiB-Bereichen (µs je Lesen) – zeigt Kosten der Adressuebersetzung der Grafik.
fn disp_wide(ctx: &Ctx, k: &Kernels, flag: u64) -> VkResult<()> {
    let part = 2u64 << 30;
    let bufs: Vec<_> = (0..12)
        .map(|_| ctx.buffer(part, MemKind::Device))
        .collect::<VkResult<_>>()?;
    let mut rec = ctx.recorder()?;
    rec.begin()?;
    for b in &bufs {
        rec.fill(b, 0, part, 3);
    }
    rec.run()?;
    let ranges: Vec<(u64, u64)> = bufs.iter().map(|b| (b.addr, part)).collect();
    let seq = time_us(ctx, 2, |rec, _| {
        ranges
            .iter()
            .try_for_each(|&(a, n)| k.bw_read(rec, a, n / 16, flag, 16384, 1024, 64))
    })?;
    let regions = (12 * part) >> 21;
    let scat = time_us(ctx, 200, |rec, i| {
        (0..64u64).try_for_each(|j| {
            let r = (i as u64 * 64 + j).wrapping_mul(7919) % regions;
            let a = bufs[(r / (part >> 21)) as usize].addr + (r % (part >> 21)) * (2 << 20);
            k.bw_read(rec, a, 4096, flag, 16, 0, 64)
        })
    })? / 64.0;
    println!(
        "24 GB der Reihe nach: {:.1} GB/s; verstreut 64 KiB je 2-MiB-Bereich: {scat:.2} µs ({:.1} GB/s)",
        (12 * part) as f64 / seq / 1e3,
        65536.0 / scat / 1e3
    );
    Ok(())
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
        ceiling = bw_model(ctx, &k, g, w, flag.addr)?;
    }
    bw_cpu();
    Ok(ceiling)
}

/// Grafik liest die groessten Modelltensoren (bis ≥ 6 GB zusammen) → GB/s; dazu Prozessor auf der mmap
fn bw_model(ctx: &Ctx, k: &Kernels, g: &Gguf, w: &Weights, flag: u64) -> VkResult<f64> {
    {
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
            // Tensoren ausserhalb der Fenster (N-Gramm-Tabelle von Qwen4, eigene Puffer) auslassen
            let Ok(r) = w.wref(t) else { continue };
            ranges.push((r.addr.next_multiple_of(16), n - 16));
            tot += n - 16;
        }
        let (g_w, grp) = gpu_read_gbs(ctx, k, &ranges, flag)?;
        println!(
            "Grafik liest Modellgewichte ({:?}, {:.1} GB in {} Tensoren): {g_w:.1} GB/s ({grp})",
            w.mode,
            tot as f64 / 1e9,
            ranges.len()
        );
        let c1 = cpu_read_gbs(&g.map[..]);
        println!(
            "Prozessor liest Modell-mmap ({:.1} GB, 1 Thread): {c1:.1} GB/s",
            g.map.len() as f64 / 1e9
        );
        Ok(g_w)
    }
}

/// Prozessor: 4 GB anonymer Speicher, 1/8/16 Threads
fn bw_cpu() {
    let v = vec![1u8; 4 << 30];
    let c1 = cpu_read_gbs(&v);
    let c1b = cpu_read_gbs(&v);
    let cmt = cpu_read_gbs_mt(&v, 8);
    let cmt16 = cpu_read_gbs_mt(&v, 16);
    println!("Prozessor liest 4,3 GB: 1 Thread {:.1} GB/s, 8 Threads {cmt:.1} GB/s, 16 Threads {cmt16:.1} GB/s", c1.max(c1b));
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

/// Die Zeilen von [`peak`]: Modus des Kerns, Adressmaske, Schleifen, Operationen je Schleife und Faden, Einheit, Name
fn peak_rows() -> Vec<(u32, u32, u32, f64, &'static str, String)> {
    let mut rows = vec![
        (0, 0, 512, 64.0, "GFLOPS", "FP32 FMA".to_owned()),
        (1, 0, 512, 64.0, "GFLOPS", "FP16 FMA (f16vec4)".to_owned()),
        (
            2,
            0,
            512,
            64.0,
            "GOPS",
            "int8 dp4a (8 Ketten, 2 Op je Paar)".to_owned(),
        ),
        (
            3,
            0,
            256,
            32.0,
            "G Werte/s",
            "Nibble→f32 + dot (MoE-f32-x-Innenschleife)".to_owned(),
        ),
    ];
    for kb in [16u32, 256, 4096, 16384] {
        rows.push((
            4,
            kb * 1024 / 16 - 1,
            256,
            64.0,
            "GB/s",
            format!("Lesen aus Cache, Puffer {kb} KB"),
        ));
    }
    rows.push((
        5,
        0,
        256,
        64.0,
        "GB/s",
        "Lesen aus geteiltem Speicher (16 KB)".to_owned(),
    ));
    rows
}

/// Spitzenleistung der Grafik je Einheit (`ultar-infer peak`): FP32/FP16/int8 (dp4a), Nibble-Wandlung wie die
/// MoE-Kerne, Lesen aus dem Cache (16 KB … 16 MB) und aus dem geteilten Speicher. Jede Zeile: bestes aus
/// mehreren Rastern, Zeit aus Grafik-Zeitstempeln.
pub fn peak(ctx: &Ctx) -> VkResult<()> {
    let k = Kernels::new(ctx)?;
    let flag = ctx.buffer(16, MemKind::Readback)?;
    let buf = ctx.buffer(16 << 20, MemKind::Device)?;
    for (mode, mask, iters, per_iter, unit, label) in peak_rows() {
        let mut best = 0.0f64;
        let mut cfg = String::new();
        for (g, l) in [(512u32, 256u32), (2048, 256), (8192, 128), (4096, 64)] {
            let us = time_us(ctx, 3, |rec, _| {
                k.peak(rec, mode, buf.addr, mask, flag.addr, g, l, iters)
            })?;
            let v = g as f64 * l as f64 * iters as f64 * per_iter / us / 1e3;
            if v > best {
                best = v;
                cfg = format!("{g}×{l}");
            }
        }
        println!("{label:<44} {best:>9.1} {unit}  ({cfg})");
    }
    Ok(())
}
