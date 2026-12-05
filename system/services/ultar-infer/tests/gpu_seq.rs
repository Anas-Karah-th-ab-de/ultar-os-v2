//! Pruefung der Sequenz-Kerne (Agent C) gegen eine einfache f64-Rechnung auf dem Prozessor, Zufallsdaten.
//! Ueberspringt ohne Vulkan-Geraet.

use ultar_infer::vk::kernels_seq::SeqKernels;
use ultar_infer::vk::{Ctx, MemKind};

struct Rng(u64);
impl Rng {
    fn f(&mut self) -> f32 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 40) as f32 / (1u64 << 24) as f32) * 2.0 - 1.0
    }
    fn v(&mut self, n: usize, s: f32) -> Vec<f32> {
        (0..n).map(|_| self.f() * s).collect()
    }
}

fn ctx() -> Option<Ctx> {
    match ultar_infer::vk::open() {
        Ok(c) => Some(c),
        Err(e) => {
            eprintln!("kein Vulkan-Geraet ({e}) – Test uebersprungen");
            None
        }
    }
}

fn max_rel(a: &[f32], b: &[f64]) -> f64 {
    let m = b.iter().fold(0f64, |x, y| x.max(y.abs())).max(1e-30);
    a.iter()
        .zip(b)
        .fold(0f64, |x, (&p, &q)| x.max((p as f64 - q).abs()))
        / m
}

fn silu(x: f64) -> f64 {
    x / (1.0 + (-x).exp())
}

#[test]
fn conv_and_deltanet() {
    let Some(ctx) = ctx() else { return };
    let s = SeqKernels::new(&ctx).unwrap();
    let mut r = Rng(7);
    let (ch, nc) = (8192usize, 3usize);
    let x = r.v(ch * nc, 1.0);
    let w = r.v(ch * 4, 0.5);
    let st0 = r.v(ch * 3, 1.0);
    let buf = |v: &[f32]| {
        let b = ctx.buffer((v.len() * 4) as u64, MemKind::Device).unwrap();
        b.write(0, v).unwrap();
        b
    };
    let (bx, bw, bs) = (buf(&x), buf(&w), buf(&st0));
    let by = ctx.buffer((x.len() * 4) as u64, MemKind::Device).unwrap();
    // DeltaNet-Eingaben
    let u = r.v(ch * nc, 1.0);
    let a = r.v(32 * nc, 2.0);
    let b = r.v(32 * nc, 2.0);
    let dt = r.v(32, 1.0);
    let am: Vec<f32> = r.v(32, 1.0).iter().map(|v| -(v.abs() + 0.1)).collect();
    let s0 = r.v(32 * 128 * 128, 0.1);
    let (bu, ba, bb, bdt, bam, bss) = (buf(&u), buf(&a), buf(&b), buf(&dt), buf(&am), buf(&s0));
    let bo = ctx.buffer((4096 * nc * 4) as u64, MemKind::Device).unwrap();
    let mut rec = ctx.recorder().unwrap();
    rec.begin().unwrap();
    s.conv_step(
        &mut rec, bx.addr, ch as u32, bw.addr, bs.addr, by.addr, ch as u32, 0, ch as u32, nc as u32,
    )
    .unwrap();
    s.dn_step(
        &mut rec, bu.addr, ch as u32, ba.addr, bb.addr, 32, bdt.addr, bam.addr, bss.addr, bo.addr,
        4096, 0, nc as u32, 1e-6,
    )
    .unwrap();
    rec.run().unwrap();

    // Conv-Referenz
    let mut yr = vec![0f64; ch * nc];
    let mut sr: Vec<f64> = st0.iter().map(|&v| v as f64).collect();
    for c in 0..ch {
        for col in 0..nc {
            let v = x[col * ch + c] as f64;
            let acc = sr[c * 3] * w[c * 4] as f64
                + sr[c * 3 + 1] * w[c * 4 + 1] as f64
                + sr[c * 3 + 2] * w[c * 4 + 2] as f64
                + v * w[c * 4 + 3] as f64;
            yr[col * ch + c] = silu(acc);
            sr[c * 3] = sr[c * 3 + 1];
            sr[c * 3 + 1] = sr[c * 3 + 2];
            sr[c * 3 + 2] = v;
        }
    }
    let e1 = max_rel(&by.read::<f32>(0, ch * nc).unwrap(), &yr);
    let e2 = max_rel(&bs.read::<f32>(0, ch * 3).unwrap(), &sr);
    // DeltaNet-Referenz
    let mut sd: Vec<f64> = s0.iter().map(|&v| v as f64).collect();
    let mut orf = vec![0f64; 4096 * nc];
    for col in 0..nc {
        let uc = &u[col * ch..(col + 1) * ch];
        for h in 0..32 {
            let kh = h % 16;
            let l2 = |o: usize| {
                let v: Vec<f64> = uc[o..o + 128].iter().map(|&x| x as f64).collect();
                let n = v.iter().map(|x| x * x).sum::<f64>().sqrt().max(1e-6);
                v.iter().map(|x| x / n).collect::<Vec<f64>>()
            };
            let q = l2(kh * 128);
            let k = l2(2048 + kh * 128);
            let av = a[col * 32 + h] as f64 + dt[h] as f64;
            let sp = if av > 20.0 { av } else { (1.0 + av.exp()).ln() };
            let decay = (sp * am[h] as f64).exp();
            let beta = 1.0 / (1.0 + (-(b[col * 32 + h] as f64)).exp());
            for j in 0..128 {
                let row = &mut sd[(h * 128 + j) * 128..(h * 128 + j + 1) * 128];
                row.iter_mut().for_each(|v| *v *= decay);
                let sk: f64 = row.iter().zip(&k).map(|(s, k)| s * k).sum();
                let d = beta * (uc[4096 + h * 128 + j] as f64 - sk);
                row.iter_mut().zip(&k).for_each(|(s, k)| *s += k * d);
                orf[col * 4096 + h * 128 + j] =
                    row.iter().zip(&q).map(|(s, q)| s * q).sum::<f64>() / (128f64).sqrt();
            }
        }
    }
    let e3 = max_rel(&bo.read::<f32>(0, 4096 * nc).unwrap(), &orf);
    let e4 = max_rel(&bss.read::<f32>(0, s0.len()).unwrap(), &sd);
    println!("conv y {e1:.2e} Zustand {e2:.2e}, DeltaNet o {e3:.2e} Zustand {e4:.2e}");
    assert!(e1 < 1e-5 && e2 < 1e-6 && e3 < 1e-4 && e4 < 1e-5);
}

/// Attention-Vorbereitung + geteilte Softmax ueber 3 Abschnitte (L bis 300), KV f32 und f16
#[test]
fn attention() {
    let Some(ctx) = ctx() else { return };
    for kv32 in [true, false] {
        let mut s = SeqKernels::new(&ctx).unwrap();
        s.kv32 = kv32;
        let mut r = Rng(11);
        let (nh, nkv, hd, ctxn, nc) = (16usize, 2usize, 256usize, 512usize, 16usize);
        let qn = r.v(hd, 1.0);
        let kn = r.v(hd, 1.0);
        let mut rope = vec![];
        for p in 0..ctxn {
            let mut th = p as f32;
            for _ in 0..32 {
                rope.push(th.cos());
                rope.push(th.sin());
                th *= 1e7f32.powf(-2.0 / 64.0);
            }
        }
        let eb = if kv32 { 4 } else { 2 };
        let dev = |bytes: usize| ctx.buffer(bytes as u64, MemKind::Device).unwrap();
        let (kc, vc) = (dev(ctxn * nkv * hd * eb), dev(ctxn * nkv * hd * eb));
        let (bqn, bkn, brope, pos) = (dev(hd * 4), dev(hd * 4), dev(rope.len() * 4), dev(16));
        let (qg, bk, bv, qo) = (
            dev(nc * nh * hd * 8),
            dev(nc * nkv * hd * 4),
            dev(nc * nkv * hd * 4),
            dev(nc * nh * hd * 4),
        );
        let maxc = (ctxn as u32).div_ceil(128);
        let part = ctx
            .buffer(
                SeqKernels::attn_part_bytes(nh as u32, maxc, nc as u32),
                MemKind::Device,
            )
            .unwrap();
        let out = dev(nc * nh * hd * 4);
        bqn.write(0, &qn).unwrap();
        bkn.write(0, &kn).unwrap();
        brope.write(0, &rope).unwrap();
        let norm_rope = |x: &[f32], w: &[f32], p: usize| -> Vec<f64> {
            let ms = x.iter().map(|&v| (v as f64) * (v as f64)).sum::<f64>() / hd as f64;
            let sc = 1.0 / (ms + 1e-6).sqrt();
            let y: Vec<f64> = x
                .iter()
                .zip(w)
                .map(|(&v, &w)| v as f64 * sc * w as f64)
                .collect();
            let mut o = y.clone();
            for i in 0..32 {
                let (c, s) = (
                    rope[(p * 32 + i) * 2] as f64,
                    rope[(p * 32 + i) * 2 + 1] as f64,
                );
                o[i] = y[i] * c - y[i + 32] * s;
                o[i + 32] = y[i] * s + y[i + 32] * c;
            }
            o
        };
        let rnd = |v: f64| {
            if kv32 {
                v
            } else {
                half::f16::from_f64(v).to_f64()
            }
        };
        let mut kref: Vec<Vec<f64>> = vec![vec![]; ctxn * nkv];
        let mut vref: Vec<Vec<f64>> = vec![vec![]; ctxn * nkv];
        let total = 300usize;
        let mut p0 = 0;
        while p0 < total {
            let n = nc.min(total - p0);
            let qgv = r.v(n * nh * hd * 2, 1.0);
            let kv = r.v(n * nkv * hd, 1.0);
            let vv = r.v(n * nkv * hd, 1.0);
            qg.write(0, &qgv).unwrap();
            bk.write(0, &kv).unwrap();
            bv.write(0, &vv).unwrap();
            pos.write(0, &[p0 as u32]).unwrap();
            let mut rec = ctx.recorder().unwrap();
            rec.begin().unwrap();
            s.attn_prep(
                &mut rec,
                qg.addr,
                (nh * hd * 2) as u32,
                bk.addr,
                bv.addr,
                (nkv * hd) as u32,
                bqn.addr,
                bkn.addr,
                brope.addr,
                pos.addr,
                qo.addr,
                kc.addr,
                vc.addr,
                nh as u32,
                nkv as u32,
                64,
                n as u32,
                1e-6,
            )
            .unwrap();
            rec.barrier();
            s.attn(
                &mut rec,
                qo.addr,
                kc.addr,
                vc.addr,
                pos.addr,
                part.addr,
                qg.addr,
                (nh * hd * 2) as u32,
                out.addr,
                (nh * hd) as u32,
                nh as u32,
                nkv as u32,
                maxc,
                n as u32,
            )
            .unwrap();
            rec.run().unwrap();
            for c in 0..n {
                for h in 0..nkv {
                    let ks = &kv[(c * nkv + h) * hd..(c * nkv + h + 1) * hd];
                    kref[(p0 + c) * nkv + h] =
                        norm_rope(ks, &kn, p0 + c).into_iter().map(rnd).collect();
                    vref[(p0 + c) * nkv + h] = vv[(c * nkv + h) * hd..(c * nkv + h + 1) * hd]
                        .iter()
                        .map(|&v| rnd(v as f64))
                        .collect();
                }
            }
            if p0 + n >= total {
                let got: Vec<f32> = out.read(0, n * nh * hd).unwrap();
                let mut want = vec![0f64; n * nh * hd];
                for c in 0..n {
                    let l = p0 + c + 1;
                    for h in 0..nh {
                        let kvh = h / (nh / nkv);
                        let q = norm_rope(
                            &qgv[(c * nh + h) * 2 * hd..(c * nh + h) * 2 * hd + hd],
                            &qn,
                            p0 + c,
                        );
                        let sc: Vec<f64> = (0..l)
                            .map(|t| {
                                q.iter()
                                    .zip(&kref[t * nkv + kvh])
                                    .map(|(a, b)| a * b)
                                    .sum::<f64>()
                                    / 16.0
                            })
                            .collect();
                        let m = sc.iter().cloned().fold(f64::MIN, f64::max);
                        let e: Vec<f64> = sc.iter().map(|s| (s - m).exp()).collect();
                        let z: f64 = e.iter().sum();
                        for d in 0..hd {
                            let o: f64 =
                                (0..l).map(|t| e[t] * vref[t * nkv + kvh][d]).sum::<f64>() / z;
                            let g = qgv[(c * nh + h) * 2 * hd + hd + d] as f64;
                            want[(c * nh + h) * hd + d] = o / (1.0 + (-g).exp());
                        }
                    }
                }
                let e = max_rel(&got, &want);
                println!("Attention kv32={kv32}: L bis {total}, max. rel. Fehler {e:.2e}");
                // f16: Rundung von K/V kann in Grenzfaellen um 1 ulp von der f64-Referenz abweichen
                assert!(
                    e < if kv32 { 1e-4 } else { 2e-3 },
                    "Attention kv32={kv32}: {e}"
                );
            }
            p0 += n;
        }
    }
}

/// Matvec Q8_0 × f32-x (mvf) gegen f64, K = 512/2048/4096, N = 1/3/8/11
#[test]
fn matvec_f_q8_0() {
    use ultar_infer::quant::GgmlType;
    use ultar_infer::vk::WRef;
    let Some(ctx) = ctx() else { return };
    let s = SeqKernels::new(&ctx).unwrap();
    let mut r = Rng(5);
    for &(k, m) in &[(512usize, 300usize), (2048, 1000), (4096, 77)] {
        let rb = k / 32 * 34;
        let mut raw = vec![0u8; rb * m];
        let mut wf = vec![0f64; k * m];
        for row in 0..m {
            for b in 0..k / 32 {
                let d = half::f16::from_f32(r.f().abs() * 0.01 + 1e-4);
                let o = row * rb + b * 34;
                raw[o..o + 2].copy_from_slice(&d.to_le_bytes());
                for i in 0..32 {
                    let q = (r.f() * 127.0) as i8;
                    raw[o + 2 + i] = q as u8;
                    wf[row * k + b * 32 + i] = d.to_f64() * q as f64;
                }
            }
        }
        let bw = ctx.buffer(raw.len() as u64, MemKind::Device).unwrap();
        bw.write(0, &raw).unwrap();
        let w = WRef {
            addr: bw.addr,
            ty: GgmlType::Q8_0,
            ne: [k as u64, m as u64, 1],
            row_bytes: rb as u64,
            n_bytes: raw.len() as u64,
        };
        for &n in &[1usize, 3, 8, 11] {
            let x = r.v(k * n, 1.0);
            let bx = ctx.buffer((x.len() * 4) as u64, MemKind::Device).unwrap();
            bx.write(0, &x).unwrap();
            let by = ctx.buffer((m * n * 4) as u64, MemKind::Device).unwrap();
            let mut rec = ctx.recorder().unwrap();
            rec.begin().unwrap();
            s.matvec_f(
                &mut rec, &w, m as u64, bx.addr, k as u32, by.addr, m as u32, n as u32, false,
            )
            .unwrap();
            rec.run().unwrap();
            let want: Vec<f64> = (0..n)
                .flat_map(|c| (0..m).map(move |row| (c, row)))
                .map(|(c, row)| (0..k).map(|i| wf[row * k + i] * x[c * k + i] as f64).sum())
                .collect();
            let e = max_rel(&by.read::<f32>(0, m * n).unwrap(), &want);
            println!("mvf q8_0 K={k} M={m} N={n}: max. rel. Fehler {e:.2e}");
            assert!(e < 1e-5, "mvf K={k} N={n}: {e}");
        }
    }
}
