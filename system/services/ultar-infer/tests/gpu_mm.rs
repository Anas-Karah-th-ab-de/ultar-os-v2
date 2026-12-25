//! Kerne für breite Prompt-Blöcke (OFFEN-PLAN 5.1g d) gegen eine f64-Rechnung auf dem Prozessor, Zufallsdaten.
//! Überspringt ohne Vulkan-Gerät.

use ultar_infer::quant::{dequant_row, GgmlType};
use ultar_infer::vk::kernels_seq::{MmRows, MmSrc, MmSum, SeqKernels};
use ultar_infer::vk::{Buffer, Ctx, MemKind, Recorder, VkResult, WRef};

struct Rng(u64);
impl Rng {
    fn u(&mut self) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 33) as u32
    }
    fn f(&mut self) -> f32 {
        (self.u() >> 7) as f32 / (1 << 24) as f32 * 2.0 - 1.0
    }
    fn v(&mut self, n: usize) -> Vec<f32> {
        (0..n).map(|_| self.f()).collect()
    }
}

fn ctx() -> Option<Ctx> {
    match ultar_infer::vk::open() {
        Ok(c) => Some(c),
        Err(e) => {
            eprintln!("kein Vulkan-Gerät ({e}) – Test übersprungen");
            None
        }
    }
}

fn max_rel(a: &[f32], b: &[f64]) -> f64 {
    let m = b.iter().fold(0f64, |x, y| x.max(y.abs())).max(1e-30);
    let d = a.iter().zip(b).map(|(&p, &q)| (p as f64 - q).abs());
    d.fold(0f64, f64::max) / m
}

fn buf<T: bytemuck::NoUninit>(ctx: &Ctx, v: &[T]) -> Buffer {
    let b = ctx
        .buffer(std::mem::size_of_val(v) as u64, MemKind::Device)
        .unwrap();
    b.write(0, v).unwrap();
    b
}

fn out(ctx: &Ctx, floats: usize) -> Buffer {
    buf(ctx, &vec![0f32; floats])
}

fn run(ctx: &Ctx, f: impl FnOnce(&mut Recorder) -> VkResult<()>) {
    let mut rec = ctx.recorder().unwrap();
    rec.begin().unwrap();
    f(&mut rec).unwrap();
    rec.run().unwrap();
}

/// Zufällige Matrix eines Formats: Datei-Bytes auf der Grafik und dieselben Gewichte in f32
struct Mat {
    _raw: Buffer,
    w: WRef,
    f: Vec<f32>,
}

/// (Bytes je Block, Werte je Block, Stellen der f16-Skalen)
fn layout(ty: GgmlType) -> (usize, usize, &'static [usize]) {
    match ty {
        GgmlType::Q8_0 => (34, 32, &[0]),
        GgmlType::Q4K => (144, 256, &[0, 2]),
        GgmlType::Q5K => (176, 256, &[0, 2]),
        GgmlType::Q6K => (210, 256, &[208]),
        _ => (256, 64, &[]),
    }
}

fn mat(ctx: &Ctx, r: &mut Rng, ty: GgmlType, ne: [usize; 3]) -> Mat {
    let (bytes, vals, scales) = layout(ty);
    let (k, rows) = (ne[0], ne[1] * ne[2]);
    let rb = k / vals * bytes;
    let mut raw = vec![0u8; rb * rows];
    if ty == GgmlType::F32 {
        raw.copy_from_slice(bytemuck::cast_slice(&r.v(k * rows)));
    } else {
        raw.iter_mut().for_each(|b| *b = r.u() as u8);
        for block in raw.chunks_exact_mut(bytes) {
            for &at in scales {
                let d = half::f16::from_f32(r.f().abs() * 0.01 + 1e-4);
                block[at..at + 2].copy_from_slice(&d.to_le_bytes());
            }
        }
    }
    let mut f = vec![0f32; k * rows];
    for (src, dst) in raw.chunks_exact(rb).zip(f.chunks_exact_mut(k)) {
        dequant_row(ty, src, dst);
    }
    let b = buf(ctx, &raw);
    let w = WRef {
        addr: b.addr,
        ty,
        ne: ne.map(|n| n as u64),
        row_bytes: rb as u64,
        n_bytes: raw.len() as u64,
    };
    Mat { _raw: b, w, f }
}

fn dot(w: &[f32], x: &[f32]) -> f64 {
    w.iter().zip(x).map(|(&a, &b)| a as f64 * b as f64).sum()
}

const TYPES: [GgmlType; 5] = [
    GgmlType::Q8_0,
    GgmlType::Q4K,
    GgmlType::Q5K,
    GgmlType::Q6K,
    GgmlType::F32,
];

/// Dichte Matrizen über 24 Spalten: gegen f64, auch mit `y +=` und einer Zeilenzahl, die nicht aufgeht
#[test]
fn viele_spalten_gegen_f64() {
    let Some(ctx) = ctx() else { return };
    let s = SeqKernels::new(&ctx).unwrap();
    let mut r = Rng(3);
    let nc = 24usize;
    for ty in TYPES {
        for (k, m, acc) in [(512usize, 77usize, false), (2048, 130, true)] {
            let a = mat(&ctx, &mut r, ty, [k, m, 1]);
            let (x, y0) = (r.v(k * nc), r.v(m * nc));
            let (bx, bp, by) = (buf(&ctx, &x), out(&ctx, k * nc), buf(&ctx, &y0));
            let src = MmSrc {
                a: bx.addr,
                b: None,
                stride: k as u32,
            };
            run(&ctx, |rec| {
                s.mm_pack(rec, src, MmRows::Cols(nc as u32), k as u32, bp.addr)?;
                rec.barrier();
                s.mm_dense(rec, &a.w, bp.addr, (by.addr, m as u32), nc as u32, acc)
            });
            let want: Vec<f64> = (0..nc * m)
                .map(|i| {
                    let (c, row) = (i / m, i % m);
                    let d = dot(&a.f[row * k..(row + 1) * k], &x[c * k..(c + 1) * k]);
                    d + if acc { y0[i] as f64 } else { 0.0 }
                })
                .collect();
            let e = max_rel(&by.read::<f32>(0, m * nc).unwrap(), &want);
            println!("mm {ty:?} K={k} M={m} N={nc}: max. rel. Fehler {e:.2e}");
            assert!(e < 1e-6, "{ty:?} K={k}: {e}");
        }
    }
}

const SLOTS: usize = 8;
const N_EXP: usize = 24;

/// Je Spalte 8 verschiedene Experten; Experte 5 steht in jeder Spalte, Experte 0 nie
fn choice(r: &mut Rng, nc: usize) -> Vec<u32> {
    let mut ids = vec![];
    for _ in 0..nc {
        let mut col = vec![5u32];
        while col.len() < SLOTS {
            let e = 1 + r.u() % (N_EXP as u32 - 1);
            if !col.contains(&e) {
                col.push(e);
            }
        }
        col.rotate_left((r.u() % SLOTS as u32) as usize);
        ids.extend(col);
    }
    ids
}

/// Router-Auswahl → Tabelle → Experten → Summe: jede Spalte bekommt genau ihre acht Experten, gleich wie viele
/// Spalten denselben wählen
#[test]
fn experten_nach_gruppen_gegen_f64() {
    let Some(ctx) = ctx() else { return };
    let s = SeqKernels::new(&ctx).unwrap();
    let mut r = Rng(11);
    let (k, m, nc) = (512usize, 128usize, 40usize);
    let pairs = nc * SLOTS;
    for ty in &TYPES[..4] {
        let a = mat(&ctx, &mut r, *ty, [k, m, N_EXP]);
        let ids = choice(&mut r, nc);
        let (x, wts) = (r.v(k * nc), r.v(pairs));
        let (sy, sw, x0) = (r.v(m * nc), r.v(nc), r.v(m * nc));
        let (bi, bx, bw) = (buf(&ctx, &ids), buf(&ctx, &x), buf(&ctx, &wts));
        let (bsy, bsw, by) = (buf(&ctx, &sy), buf(&ctx, &sw), buf(&ctx, &x0));
        let (bq, bd) = (out(&ctx, k * pairs), out(&ctx, m * pairs));
        let tab = ctx
            .buffer(SeqKernels::mm_tab_bytes(), MemKind::Device)
            .unwrap();
        let src = MmSrc {
            a: bx.addr,
            b: None,
            stride: k as u32,
        };
        let np = pairs as u32;
        let sum = MmSum {
            d: bd.addr,
            tab: tab.addr,
            wts: bw.addr,
            sy: bsy.addr,
            sw: bsw.addr,
            x: by.addr,
        };
        run(&ctx, |rec| {
            s.mm_group(rec, bi.addr, tab.addr, nc as u32, SLOTS as u32)?;
            rec.barrier();
            let rows = MmRows::PairsOfCols(tab.addr, np);
            s.mm_pack(rec, src, rows, k as u32, bq.addr)?;
            rec.barrier();
            s.mm_experts(rec, &a.w, (tab.addr, np), bq.addr, bd.addr)?;
            rec.barrier();
            s.mm_combine(rec, &sum, m as u32, nc as u32, SLOTS as u32)
        });
        let want: Vec<f64> = (0..nc * m)
            .map(|i| {
                let (c, row) = (i / m, i % m);
                let of = |p: usize| {
                    let at = (ids[p] as usize * m + row) * k;
                    wts[p] as f64 * dot(&a.f[at..at + k], &x[c * k..(c + 1) * k])
                };
                let experts: f64 = (c * SLOTS..(c + 1) * SLOTS).map(of).sum();
                x0[i] as f64 + experts + sw[c] as f64 * sy[i] as f64
            })
            .collect();
        let e = max_rel(&by.read::<f32>(0, m * nc).unwrap(), &want);
        println!("Experten {ty:?}: max. rel. Fehler {e:.2e}");
        assert!(e < 1e-6, "{ty:?}: {e}");
    }
}
