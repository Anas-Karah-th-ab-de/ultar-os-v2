//! Geruest-Token (`ultar-infer tokbench`): zeichnet fuer alle Schichten genau die Gewichtszugriffe und
//! Abhaengigkeiten eines Decode-Schritts von qwen35moe als **einen** Befehlspuffer auf und misst Token/s.
//! Die Rechnung ist absichtlich unvollstaendig (Attention-/DeltaNet-Kern, RoPE, Conv fehlen – das baut
//! Agent C), Gewichte, Router, Experten, Normen und Ausgabekopf sind echt. Ergebnis = Obergrenze der
//! Geschwindigkeit dieser Kerne und gleichzeitig Beispiel fuer die Nutzung der Laufzeit.
//!
//! Aufzeichnung: `plain` (f32- bzw. 8-Bit-Weg mit getrennten Kernen), `fused` (verschmolzene Kerne).

use std::time::{Duration, Instant};

use super::buffer::{Buffer, MemKind};
use super::cmd::{CopyRegion, Recorder};
use super::ctx::{Ctx, VkError, VkResult};
use super::kernels::{EltOp, Kernels, MvItem, QAct};
use super::weights::{WRef, Weights};
use crate::gguf::Gguf;

mod fused;
mod plain;

/// Puffer des Schicht-Teils (Norm, Projektionen, Attention-/DeltaNet-Ausgang)
struct LayerBufs {
    x: Buffer,
    xn: Buffer,
    big: Buffer,
    gate: Buffer,
    o: Buffer,
    t: Buffer,
    small: Buffer,
}

/// Puffer des MoE-Teils (Router, Experten, geteilter Experte)
struct MoeBufs {
    logits: Buffer,
    ids: Buffer,
    wts: Buffer,
    h: Buffer,
    y: Buffer,
    hs: Buffer,
    ys: Buffer,
    one: Buffer,
    gs: Buffer,
}

/// 8-Bit-Aktivierungen (ULTAR_TB_Q8)
struct QBufs {
    qx: Buffer,
    qo: Buffer,
    /// 8-Bit-h der Experten (8 Plaetze je Spalte)
    qh: Buffer,
    /// 8-Bit-h des geteilten Experten
    qhs: Buffer,
}

/// Schalter aus der Umgebung
struct Flags {
    q8: bool,
    /// MoE ebenfalls ueber 8-Bit-x (Standard mit ULTAR_TB_Q8; ULTAR_TB_MOE_F32 schaltet ab)
    moe_q: bool,
    /// Projektionen einer Schicht ueber `matvec_multi` (ULTAR_TB_MULTI, nur mit ULTAR_TB_Q8)
    multi: bool,
}

/// Arbeitspuffer eines Tokens (N Spalten)
struct Act {
    l: LayerBufs,
    m: MoeBufs,
    q: QBufs,
    f: Flags,
    scratch: Buffer,
    tok: Buffer,
}

impl Act {
    fn new(ctx: &Ctx, n: u64) -> VkResult<Act> {
        let f = |len: u64| ctx.buffer(len * 4 * n, MemKind::Device);
        let one = ctx.buffer(64, MemKind::Device)?;
        one.write(0, &[0u32; 16])?;
        let l = LayerBufs {
            x: f(2048)?,
            xn: f(2048)?,
            big: f(8192)?,
            gate: f(4096)?,
            o: f(4096)?,
            t: f(2048)?,
            small: f(64)?,
        };
        let m = MoeBufs {
            logits: f(256)?,
            ids: f(8)?,
            wts: f(8)?,
            h: f(8 * 512)?,
            y: f(2048)?,
            hs: f(512)?,
            ys: f(2048)?,
            one,
            gs: f(4)?,
        };
        let scratch = ctx.buffer(
            Kernels::argmax_scratch_bytes(248_320, n as u32),
            MemKind::Device,
        )?;
        let tok = ctx.buffer(64, MemKind::Device)?;
        let q = QBufs {
            qx: ctx.buffer(QAct::bytes(2048, n as u32), MemKind::Device)?,
            qo: ctx.buffer(QAct::bytes(4096, n as u32), MemKind::Device)?,
            qh: ctx.buffer(QAct::bytes(512, 8 * n as u32), MemKind::Device)?,
            qhs: ctx.buffer(QAct::bytes(512, n as u32), MemKind::Device)?,
        };
        let f = Flags {
            q8: std::env::var("ULTAR_TB_Q8").is_ok(),
            moe_q: std::env::var("ULTAR_TB_MOE_F32").is_err(),
            multi: std::env::var("ULTAR_TB_MULTI").is_ok(),
        };
        Ok(Act {
            l,
            m,
            q,
            f,
            scratch,
            tok,
        })
    }
}

/// Matvec ueber den f32-Weg oder (ULTAR_TB_Q8, Format vorhanden) mit vorher quantisiertem x
fn mv(
    k: &Kernels,
    rec: &mut Recorder,
    wt: &WRef,
    x: u64,
    q: Option<&QAct>,
    y: u64,
    n: u32,
) -> VkResult<()> {
    match q {
        Some(qa) if k.has_q(wt.ty) && qa.k as u64 == wt.ne[0] => {
            k.matvec_q(rec, wt, wt.rows(), qa, y, wt.rows() as u32, false)
        }
        _ => k.matvec(rec, wt, x, y, n),
    }
}

fn t(g: &Gguf, w: &Weights, name: &str) -> VkResult<WRef> {
    w.get(g, name)
        .ok_or_else(|| VkError(format!("Tensor {name} fehlt")))
}

/// Alles, was die Aufzeichnung eines Tokens braucht
struct Tb<'a> {
    k: &'a Kernels,
    g: &'a Gguf,
    w: &'a Weights,
    a: &'a Act,
    n: u32,
}

const EPS: f32 = 1e-6;

impl Tb<'_> {
    /// Tensor `blk.<il>.<s>`
    fn lt(&self, il: u32, s: &str) -> VkResult<WRef> {
        t(self.g, self.w, &format!("blk.{il}.{s}"))
    }
    /// RMSNorm ueber 2048 je Spalte mit Gewicht `nw`: x → y
    fn norm(&self, rec: &mut Recorder, x: u64, nw: &WRef, y: u64) -> VkResult<()> {
        let n = self.n;
        self.k
            .rmsnorm(rec, x, 2048, Some((nw.addr, 2048)), y, 2048, 2048, n, EPS)
    }
    /// Optional quantisieren (nur mit ULTAR_TB_Q8), danach Barriere
    fn quant_opt(&self, rec: &mut Recorder, x: u64, kd: u32, q: u64) -> VkResult<Option<QAct>> {
        if !self.a.f.q8 {
            return Ok(None);
        }
        let qa = self.k.quantize_x(rec, x, kd, kd, self.n, q)?;
        rec.barrier();
        Ok(Some(qa))
    }
}

/// Misst Token/s des Geruest-Tokens mit N Spalten (Ausgabekopf + Argmax + Embedding eingeschlossen)
pub fn tokbench(ctx: &Ctx, g: &Gguf, w: &Weights, n: u32, tokens: u32) -> VkResult<()> {
    let k = Kernels::new(ctx)?;
    let a = Act::new(ctx, n as u64)?;
    let logits = ctx.buffer(248_320 * 4 * n as u64, MemKind::Device)?;
    let x0 = vec![0.01f32; 2048 * n as usize];
    a.l.x.write(0, &x0)?;
    a.tok.write(0, &vec![1000u32; n as usize])?;
    let mut rec = ctx.recorder()?;
    rec.no_barriers = std::env::var("ULTAR_TB_NOBARRIER").is_ok();
    let prof = std::env::var("ULTAR_TB_PROFILE").is_ok();
    rec.profiling = prof;
    rec.begin()?;
    let tb = Tb {
        k: &k,
        g,
        w,
        a: &a,
        n,
    };
    let (ts0, ts1, bytes) = record_all(&tb, &mut rec, &logits)?;
    rec.end()?;
    let nd = rec.n_dispatch;
    // Vorlauf
    rec.submit()?;
    rec.wait(Duration::from_secs(30))?;
    let mut gpu = vec![];
    let t0 = Instant::now();
    for _ in 0..tokens {
        rec.submit()?;
        rec.wait(Duration::from_secs(30))?;
        let tt = rec.times_ns()?;
        gpu.push((tt[ts1 as usize] - tt[ts0 as usize]) / 1e6);
    }
    let wall = t0.elapsed().as_secs_f64() / tokens as f64 * 1e3;
    if prof {
        for (l, ms) in rec.profile()? {
            println!("  {l:<45} {ms:8.2} ms");
        }
    }
    gpu.sort_by(|a, b| a.total_cmp(b));
    let med = gpu[gpu.len() / 2];
    let best = gpu[0];
    println!(
        "Geruest-Token N={n}: {nd} Dispatches in einem Befehlspuffer, {:.2} GB Gewichte; Grafik Median {med:.2} ms (bestes {best:.2} ms) = {:.1} Schritte/s, {:.1} Token/s (×N), {:.1} GB/s; Wanduhr je Schritt {wall:.2} ms",
        bytes as f64 / 1e9,
        1e3 / med,
        1e3 / med * n as f64,
        bytes as f64 / med / 1e6
    );
    print_tokens(ctx, &a.tok, n)
}

/// Ganzer Token: Schichten, Ausgabekopf, Argmax. Rueckgabe: Zeitstempel davor/danach, Gewichtsbytes.
fn record_all(tb: &Tb, rec: &mut Recorder, logits: &Buffer) -> VkResult<(u32, u32, u64)> {
    let (k, a, n) = (tb.k, tb.a, tb.n);
    let out = t(tb.g, tb.w, "output.weight")?;
    let ts0 = rec.timestamp();
    let fused = a.f.q8 && std::env::var("ULTAR_TB_NOFUSE").is_err();
    let bytes = if fused {
        fused::record(tb, rec)?
    } else {
        plain::record(tb, rec)?
    };
    let qx = if fused {
        Some(QAct::at(a.q.qx.addr, 2048, n))
    } else {
        tb.quant_opt(rec, a.l.xn.addr, 2048, a.q.qx.addr)?
    };
    rec.mark("Ausgabekopf");
    mv(k, rec, &out, a.l.xn.addr, qx.as_ref(), logits.addr, n)?;
    rec.barrier();
    rec.mark("Argmax");
    k.argmax(
        rec,
        logits.addr,
        248_320,
        248_320,
        n,
        a.scratch.addr,
        a.tok.addr,
    )?;
    rec.mark("Ende");
    let ts1 = rec.timestamp();
    Ok((ts0, ts1, bytes))
}

/// Letzte Token-IDs zuruecklesen und ausgeben
fn print_tokens(ctx: &Ctx, tok: &Buffer, n: u32) -> VkResult<()> {
    let rb = ctx.buffer(64, MemKind::Readback)?;
    let mut r2 = ctx.recorder()?;
    r2.begin()?;
    let reg = [CopyRegion {
        src_offset: 0,
        dst_offset: 0,
        size: 4 * n as u64,
    }];
    r2.copy(tok, &rb, &reg)?;
    r2.run()?;
    let tok: Vec<u32> = rb.read(0, n as usize)?;
    println!("letzte Token-IDs (bedeutungslos, Geruest): {tok:?}");
    Ok(())
}
