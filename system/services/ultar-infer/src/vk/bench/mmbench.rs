//! `ultar-infer mmbench`: Kerne für breite Prompt-Blöcke gegen die Kerne je Spalte (OFFEN-PLAN 5.1g d).
//! Ohne Modell: gleichförmige Gewichte in den Abmessungen von Qwen3.6-35B-A3B. Die Zeit hängt nicht von den
//! Werten ab, und zwölf Schichten sind zusammen größer als jeder Cache der Grafik.

use super::{time_us, Lcg};
use crate::quant::GgmlType;
use crate::vk::buffer::{Buffer, MemKind};
use crate::vk::ctx::{Ctx, VkResult};
use crate::vk::kernels::Kernels;
use crate::vk::kernels_seq::{MmRows, MmSrc, MmSum, SeqKernels};
use crate::vk::weights::WRef;

const LAYERS: u32 = 12;
const SLOTS: u32 = 8;
const N_EXP: u64 = 256;

/// Eine Matrix der Messung: Name, Format, Spalten·Zeilen·Experten
type Shape = (&'static str, GgmlType, [u64; 3]);

const DENSE: [Shape; 4] = [
    ("qkv Q8_0 2048→8192", GgmlType::Q8_0, [2048, 8192, 1]),
    ("ssm_out Q8_0 4096→2048", GgmlType::Q8_0, [4096, 2048, 1]),
    ("shexp Q8_0 2048→512", GgmlType::Q8_0, [2048, 512, 1]),
    ("Router F32 2048→256", GgmlType::F32, [2048, 256, 1]),
];
const EXPERTS: [Shape; 4] = [
    ("gate Q4_K 2048→512", GgmlType::Q4K, [2048, 512, N_EXP]),
    ("gate Q5_K 2048→512", GgmlType::Q5K, [2048, 512, N_EXP]),
    ("down Q5_K 512→2048", GgmlType::Q5K, [512, 2048, N_EXP]),
    ("down Q6_K 512→2048", GgmlType::Q6K, [512, 2048, N_EXP]),
];

struct Bench<'a> {
    ctx: &'a Ctx,
    k: Kernels,
    s: SeqKernels,
    w: Buffer,
    x: Buffer,
    xp: Buffer,
    y: Buffer,
}

/// Gewichte der Schicht i im gemeinsamen Puffer
fn wref(b: &Buffer, (_, ty, ne): &Shape, i: u32) -> WRef {
    let row_bytes = ty.row_bytes(ne[0] as usize) as u64;
    let n_bytes = row_bytes * ne[1] * ne[2];
    let fit = (b.size / n_bytes).max(1);
    WRef {
        addr: b.addr + (i as u64 % fit) * n_bytes,
        ty: *ty,
        ne: *ne,
        row_bytes,
        n_bytes,
    }
}

fn line(name: &str, n: u32, old: f64, new: f64, macs: f64) {
    println!(
        "{name:<26} {n:>4} {:>9.2} {:>9.2} {:>6.2} {:>8.0} {:>8.0}",
        old / n as f64,
        new / n as f64,
        old / new,
        macs / old / 1e3,
        macs / new / 1e3,
    );
}

/// Messung für die Blockbreiten `cols`; `ULTAR_MM` wählt Zeilen nach Namen
pub fn mmbench(ctx: &Ctx, cols: &[u32]) -> VkResult<()> {
    let most = cols.iter().copied().max().unwrap_or(128).clamp(8, 256);
    let dev = |bytes: u64| ctx.buffer(bytes, MemKind::Device);
    let b = Bench {
        ctx,
        k: Kernels::new(ctx)?,
        s: SeqKernels::new(ctx)?,
        w: dev(1600 << 20)?,
        x: dev(most as u64 * 8192 * 4)?,
        xp: dev((most * SLOTS) as u64 * 2048 * 4)?,
        y: dev((most * SLOTS) as u64 * 8192 * 4)?,
    };
    let mut rec = ctx.recorder()?;
    rec.begin()?;
    for z in [&b.w, &b.x, &b.xp, &b.y] {
        // als f16 rund 0,05, als f32 rund 1,5e-13: keine Sonderfälle in der Rechnung
        rec.fill(z, 0, z.size, 0x2A2A_2A2A);
    }
    rec.run()?;
    let want = std::env::var("ULTAR_MM").unwrap_or_default();
    println!(
        "{:<26} {:>4} {:>9} {:>9} {:>6} {:>8} {:>8}",
        "µs je Spalte", "N", "bisher", "breit", "×", "GMAC/s", "GMAC/s"
    );
    for &n in cols {
        for sh in DENSE.iter().filter(|s| s.0.contains(&want)) {
            b.dense(sh, n)?;
        }
        for sh in EXPERTS.iter().filter(|s| s.0.contains(&want)) {
            b.experts(sh, n)?;
        }
    }
    Ok(())
}

impl Bench<'_> {
    fn dense(&self, sh: &Shape, n: u32) -> VkResult<()> {
        let (k_in, m) = (sh.2[0] as u32, sh.2[1] as u32);
        let old = time_us(self.ctx, 2 * LAYERS, |rec, i| {
            let w = wref(&self.w, sh, i);
            let (x, y) = (self.x.addr, self.y.addr);
            if SeqKernels::has_f(&w) {
                self.s.matvec_f(rec, &w, m as u64, x, k_in, y, m, n, false)
            } else {
                self.k.matvec(rec, &w, x, y, n)
            }
        })?;
        let new = time_us(self.ctx, 2 * LAYERS, |rec, i| {
            let src = MmSrc {
                a: self.x.addr,
                b: None,
                stride: k_in,
            };
            self.s
                .mm_pack(rec, src, MmRows::Cols(n), k_in, self.xp.addr)?;
            rec.barrier();
            let w = wref(&self.w, sh, i);
            self.s
                .mm_dense(rec, &w, self.xp.addr, (self.y.addr, m), n, false)
        })?;
        let macs = k_in as u64 * m as u64 * n as u64;
        line(sh.0, n, old, new, macs as f64);
        Ok(())
    }

    /// Zufällige Experten (jeder gleich oft): für den breiten Weg der ungünstige Fall, der Router wählt einige oft
    fn choice(&self, n: u32) -> VkResult<Buffer> {
        let mut r = Lcg(5);
        let mut ids: Vec<u32> = vec![];
        while ids.len() < (n * SLOTS) as usize {
            let e = r.next_u32() % N_EXP as u32;
            let col = ids.len() / SLOTS as usize * SLOTS as usize;
            if !ids[col..].contains(&e) {
                ids.push(e);
            }
        }
        let b = self.ctx.buffer(ids.len() as u64 * 4, MemKind::Device)?;
        b.write(0, &ids)?;
        Ok(b)
    }

    /// Bisheriger Weg: jede Spalte liest ihre Experten selbst (gate+up bzw. down mit Summe)
    fn experts_old(&self, sh: &Shape, n: u32, ids: u64) -> VkResult<f64> {
        let (k_in, m) = (sh.2[0] as u32, sh.2[1] as u32);
        let (x, y) = (self.x.addr, self.y.addr);
        time_us(self.ctx, 2 * LAYERS, |rec, i| {
            let w = wref(&self.w, sh, i);
            if k_in == 512 {
                let h = self.xp.addr;
                self.k
                    .moe_down(rec, &w, h, ids, x, SLOTS, y, m, n, false)
            } else {
                self.k
                    .moe_gate_up(rec, &w, &w, x, k_in, ids, SLOTS, y, n)
            }
        })
    }

    /// Breiter Weg: ordnen, packen, Experten nach Gruppen; gate und up lesen dasselbe x, down mit Summe
    fn experts(&self, sh: &Shape, n: u32) -> VkResult<()> {
        let (k_in, m, pairs) = (sh.2[0] as u32, sh.2[1] as u32, n * SLOTS);
        let ids = self.choice(n)?;
        let tab = self
            .ctx
            .buffer(SeqKernels::mm_tab_bytes(), MemKind::Device)?;
        let (x, y, xp, t) = (self.x.addr, self.y.addr, self.xp.addr, tab.addr);
        let old = self.experts_old(sh, n, ids.addr)?;
        let new = time_us(self.ctx, 2 * LAYERS, |rec, i| {
            let w = wref(&self.w, sh, i);
            self.s.mm_group(rec, ids.addr, t, n, SLOTS)?;
            rec.barrier();
            let src = MmSrc {
                a: x,
                b: None,
                stride: k_in,
            };
            self.s
                .mm_pack(rec, src, MmRows::PairsOfCols(t, pairs), k_in, xp)?;
            rec.barrier();
            self.s.mm_experts(rec, &w, (t, pairs), xp, y)?;
            if k_in != 512 {
                return self.s.mm_experts(rec, &w, (t, pairs), xp, y);
            }
            rec.barrier();
            let sum = MmSum {
                d: y,
                tab: t,
                wts: x,
                sy: x,
                sw: x,
                x: y,
            };
            self.s.mm_combine(rec, &sum, m, n, SLOTS)
        })?;
        let mats = if k_in == 512 { 1 } else { 2 };
        let macs = k_in as u64 * m as u64 * pairs as u64 * mats;
        line(sh.0, n, old, new, macs as f64);
        Ok(())
    }
}
