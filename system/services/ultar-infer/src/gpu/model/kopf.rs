//! Ausgabekopf in zwei Stufen: das exakte Argmax, ohne alle Q8_0-Gewichte zu lesen.
//!
//! Für die Prüfung der Entwürfe zählt nur das Argmax je Spalte, nicht jeder Logit. Jedes Gewicht q (8 Bit) wird in
//! seine oberen 4 Bit (Näherung n = Mitte des Intervalls) und den Rest r = q − n zerlegt. Für jede Zeile gilt nach
//! Cauchy-Schwarz `w·x ≤ n·x + |r|·|x|`; |r| je Zeile steht fest und wird beim Laden gerechnet.
//!
//! 1. `n·x` für alle Zeilen (1152 statt 2176 Byte je Zeile).
//! 2. Die Zeile mit dem größten `n·x` exakt rechnen → untere Grenze T für das Maximum.
//! 3. Alle Zeilen mit `n·x + |r|·|x| ≥ T` exakt rechnen; das Maximum ist sicher darunter. Gemessen an 200 arabischen
//!    Zuständen (Qwen3.6-35B): im Median 10, höchstens rund 560 von 248 320 Zeilen.
//!
//! Passt die Liste nicht in [`CAP`] Plätze, meldet die Grafik [`VOLL`], und der Prozessor lässt den vollen Kopf rechnen
//! ([`GpuModel::full_head`]) – ebenso, wenn jemand alle Logits braucht (Wächter).

use super::{GpuModel, ModelDesc, Opts, D, MAXN};
use crate::gguf::Gguf;
use crate::quant::GgmlType;
use crate::vk::kernels_seq::KopfAddr;
use crate::vk::{Buffer, CopyRegion, Ctx, MemKind, Recorder, VkError, VkResult, WRef};

/// Plätze je Spalte für exakt zu rechnende Zeilen
pub const CAP: u32 = 2048;
/// Argmax nicht bestimmt (Liste übergelaufen)
pub const VOLL: u32 = u32::MAX;
/// Bytes je Zeile: Q8_0 (64 Blöcke zu 34) und Vorstufe (32 Einheiten zu 36)
const ROW_Q8: usize = 64 * 34;
const ROW_4: usize = 32 * 36;

/// Vorstufe und Arbeitspuffer
pub struct Kopf {
    w4: Buffer,
    rn: Buffer,
    /// [nx | T | cnt | Bezugszeile] je Spalte, danach Listen
    aux: Buffer,
    keys: Buffer,
}

/// Eine Q8_0-Zeile → obere 4 Bit gepackt nach `out`; liefert |r| (leicht aufgerundet)
fn split_row(row: &[u8], out: &mut [u8]) -> f32 {
    let mut sum = 0f64;
    for (u, (pair, o)) in row
        .chunks_exact(68)
        .zip(out.chunks_exact_mut(36))
        .enumerate()
    {
        debug_assert!(u < 32);
        for b in 0..2 {
            let blk = &pair[b * 34..(b + 1) * 34];
            o[32 + 2 * b..34 + 2 * b].copy_from_slice(&blk[..2]);
            let sc = half::f16::from_le_bytes([blk[0], blk[1]]).to_f64();
            let q = &blk[2..];
            let mut e = 0f64;
            for i in 0..16 {
                let n = |v: u8| (((v as i8) >> 4) + 8) as u8;
                let (lo, hi) = (n(q[i]), n(q[i + 16]));
                o[16 * b + i] = lo | (hi << 4);
                for (v, k) in [(q[i], lo), (q[i + 16], hi)] {
                    let r = (v as i8) as f64 - (16.0 * k as f64 - 120.5);
                    e += r * r;
                }
            }
            sum += e * sc * sc;
        }
    }
    (sum.sqrt() * 1.0001) as f32
}

/// Vorstufe für alle Zeilen auf mehreren Fäden
fn split(data: &[u8], rows: usize) -> (Vec<u8>, Vec<f32>) {
    let (mut w4, mut rn) = (vec![0u8; rows * ROW_4], vec![0f32; rows]);
    let nt = std::thread::available_parallelism().map_or(1, |n| n.get().min(8));
    let per = rows.div_ceil(nt).max(1);
    std::thread::scope(|s| {
        for ((d, o), r) in data
            .chunks(per * ROW_Q8)
            .zip(w4.chunks_mut(per * ROW_4))
            .zip(rn.chunks_mut(per))
        {
            s.spawn(move || {
                for ((d, o), r) in d.chunks_exact(ROW_Q8).zip(o.chunks_exact_mut(ROW_4)).zip(r) {
                    *r = split_row(d, o);
                }
            });
        }
    });
    (w4, rn)
}

impl Kopf {
    /// Nur fuer die Pruefung von Entwuerfen (dort zaehlt allein das Argmax), sonst keiner
    pub(super) fn for_model(
        ctx: &Ctx,
        g: &Gguf,
        output: &WRef,
        desc: &ModelDesc,
        opts: &Opts,
    ) -> VkResult<Option<Kopf>> {
        if opts.snapshots && desc.q4.is_none() && !opts.q8 {
            Kopf::new(ctx, g, output)
        } else {
            Ok(None)
        }
    }

    /// Vorstufe zu `output` anlegen; `None`, wenn das Format nicht passt oder `ULTAR_KOPF=voll` gesetzt ist
    pub fn new(ctx: &Ctx, g: &Gguf, output: &WRef) -> VkResult<Option<Kopf>> {
        let fits = output.ty == GgmlType::Q8_0
            && output.ne[0] == D as u64
            && output.row_bytes as usize == ROW_Q8;
        if !fits || std::env::var("ULTAR_KOPF").is_ok_and(|v| v == "voll") {
            return Ok(None);
        }
        let t = g
            .tensor("output.weight")
            .ok_or_else(|| VkError("output.weight fehlt".into()))?;
        let rows = output.ne[1] as usize;
        let (w4, rn) = split(&g.data(t)[..rows * ROW_Q8], rows);
        let put = |b: &[u8]| -> VkResult<Buffer> {
            let d = ctx.buffer(b.len() as u64, MemKind::Device)?;
            d.write(0, b)?;
            Ok(d)
        };
        let rnb = ctx.buffer(rn.len() as u64 * 4, MemKind::Device)?;
        rnb.write(0, &rn)?;
        let n = MAXN as u64;
        Ok(Some(Kopf {
            w4: put(&w4)?,
            rn: rnb,
            aux: ctx.buffer(n * 4 * (4 + CAP as u64), MemKind::Device)?,
            keys: ctx.buffer(n * 8 * CAP as u64, MemKind::Device)?,
        }))
    }

    fn addr(&self) -> KopfAddr {
        let (a, n) = (self.aux.addr, MAXN as u64 * 4);
        KopfAddr {
            w4: self.w4.addr,
            rn: self.rn.addr,
            nx: a,
            t: a + n,
            cnt: a + 2 * n,
            bezug: a + 3 * n,
            list: a + 4 * n,
            keys: self.keys.addr,
            cap: CAP,
        }
    }
}

impl GpuModel<'_> {
    /// Argmax der Spalten 0..nc über den zweistufigen Kopf → `dst` ([`VOLL`], wenn die Liste nicht reicht).
    /// In `logits` stehen danach nur Näherungen.
    pub(super) fn rec_kopf(
        &self,
        rec: &mut Recorder,
        kp: &Kopf,
        nc: u32,
        dst: u64,
    ) -> VkResult<()> {
        let (k, io, eps) = (&self.k, &self.b.io, self.eps);
        rec.mark("Ausgabekopf + Argmax");
        let (x, xn) = (self.b.act.x.addr, self.b.act.xn.addr);
        let norm = Some((self.io.out_norm.addr, D));
        k.rmsnorm(rec, x, D, norm, xn, D, D, nc, eps)?;
        rec.barrier();
        let (a, m) = (kp.addr(), self.n_vocab);
        self.s.kopf_vor(rec, &a, xn, io.logits.addr, m, nc)?;
        rec.barrier();
        k.argmax(rec, io.logits.addr, m, m, nc, io.scratch.addr, a.bezug)?;
        rec.barrier();
        self.s.kopf_bezug(rec, &a, self.output.addr, xn, nc)?;
        rec.barrier();
        self.s.kopf_wahl(rec, &a, io.logits.addr, m, nc)?;
        rec.barrier();
        self.s.kopf_exakt(rec, &a, self.output.addr, xn, nc)?;
        rec.barrier();
        k.argmax_keys(rec, a.keys, a.cap, nc, dst)?;
        rec.barrier();
        Ok(())
    }

    /// Voller Kopf für die n Spalten des letzten Prüfblocks (aus den Endzuständen in `hm`): alle Logits und das
    /// Argmax nach `vout`. Ohne zweistufigen Kopf liegen sie schon vor.
    pub fn full_head(&mut self, n: u32) -> VkResult<()> {
        if self.io.kopf.is_none() {
            return Ok(());
        }
        let mut r = self.ctx.recorder()?;
        r.begin()?;
        let size = (n * D) as u64 * 4;
        let reg = [CopyRegion {
            src_offset: 0,
            dst_offset: 0,
            size,
        }];
        r.copy(&self.b.act.hm, &self.b.act.xn, &reg)?;
        r.barrier();
        self.head_matvec(&mut r, &self.output, None, n, self.n_vocab)?;
        r.barrier();
        let (io, m) = (&self.b.io, self.n_vocab);
        let (sc, dst) = (io.scratch.addr, io.vout.addr);
        self.k.argmax(&mut r, io.logits.addr, m, m, n, sc, dst)?;
        r.barrier();
        r.run()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Näherung + |r|·|x| liegt nie unter dem exakten Wert
    #[test]
    fn schranke_haelt() {
        let mut s = 1u64;
        let mut rnd = || {
            s = s
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (s >> 33) as u32
        };
        for _ in 0..50 {
            let mut row = vec![0u8; ROW_Q8];
            for b in row.chunks_exact_mut(34) {
                let sc = half::f16::from_f32(1e-4 + (rnd() % 1000) as f32 * 1e-6);
                b[..2].copy_from_slice(&sc.to_le_bytes());
                b[2..].iter_mut().for_each(|v| *v = rnd() as u8);
            }
            let x: Vec<f64> = (0..2048)
                .map(|_| (rnd() % 2001) as f64 / 1000.0 - 1.0)
                .collect();
            let mut o = vec![0u8; ROW_4];
            let rn = split_row(&row, &mut o) as f64;
            let nx = x.iter().map(|v| v * v).sum::<f64>().sqrt();
            let (mut ex, mut ap) = (0f64, 0f64);
            for (i, xv) in x.iter().enumerate() {
                let (bl, j) = (i / 32, i % 32);
                let p = &row[bl * 34..];
                let sc = half::f16::from_le_bytes([p[0], p[1]]).to_f64();
                ex += sc * (p[2 + j] as i8) as f64 * xv;
                let u = &o[(bl / 2) * 36 + (bl % 2) * 16..];
                let n = if j < 16 { u[j] & 15 } else { u[j - 16] >> 4 };
                ap += sc * (16.0 * n as f64 - 120.5) * xv;
            }
            assert!((ex - ap).abs() <= rn * nx, "{ex} {ap} {}", rn * nx);
        }
    }
}
