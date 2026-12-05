//! Grundoperationen der CPU-Referenz (f32). Ergebnisse haengen nicht von der Threadzahl ab:
//! jede Ausgabezeile wird immer gleich gerechnet, Threads teilen nur die Zeilen auf.

use crate::gguf::Gguf;
use crate::model::TensorRef;
use crate::quant::{dequant_row, GgmlType};

/// Gewichtsmatrix als Ausschnitt der eingeblendeten Datei (Zeilen hintereinander)
#[derive(Clone, Copy)]
pub struct Mat<'a> {
    pub data: &'a [u8],
    pub ty: GgmlType,
    pub n_in: usize,
    pub n_out: usize,
}

impl<'a> Mat<'a> {
    pub fn new(g: &'a Gguf, t: &TensorRef) -> Self {
        Mat {
            data: t.bytes(g),
            ty: t.ty,
            n_in: t.n_in(),
            n_out: t.n_out(),
        }
    }
    /// Matrix des Experten `e` aus einem 3D-Experten-Tensor
    pub fn expert(g: &'a Gguf, t: &TensorRef, e: usize) -> Self {
        let mb = t.matrix_bytes();
        let all = t.bytes(g);
        Mat {
            data: &all[e * mb..(e + 1) * mb],
            ty: t.ty,
            n_in: t.n_in(),
            n_out: t.n_out(),
        }
    }
    fn row(&self, r: usize) -> &'a [u8] {
        let rb = self.ty.row_bytes(self.n_in);
        &self.data[r * rb..(r + 1) * rb]
    }
}

/// Ganzen (kleinen) Tensor als f32 lesen
pub fn load_f32(g: &Gguf, t: &TensorRef) -> Vec<f32> {
    let n: usize = t.dims.iter().product::<u64>() as usize;
    let mut v = vec![0.0f32; n];
    let rb = t.row_bytes();
    let data = t.bytes(g);
    for (r, out) in v.chunks_mut(t.n_in()).enumerate() {
        dequant_row(t.ty, &data[r * rb..(r + 1) * rb], out);
    }
    v
}

/// Skalarprodukt mit fester Summationsreihenfolge (8 Teilsummen, dann paarweise)
#[inline]
pub fn dot(a: &[f32], b: &[f32]) -> f32 {
    let mut acc = [0.0f32; 8];
    let n8 = a.len() / 8 * 8;
    for (ca, cb) in a[..n8].chunks_exact(8).zip(b[..n8].chunks_exact(8)) {
        for k in 0..8 {
            acc[k] += ca[k] * cb[k];
        }
    }
    let mut s = ((acc[0] + acc[4]) + (acc[1] + acc[5])) + ((acc[2] + acc[6]) + (acc[3] + acc[7]));
    for k in n8..a.len() {
        s += a[k] * b[k];
    }
    s
}

/// Ein Matrix-Vektor-Auftrag: out = W · x
pub struct Job<'a, 'b> {
    pub w: Mat<'a>,
    pub x: &'b [f32],
    pub out: &'b mut [f32],
}

const CHUNK_ROWS: usize = 32;

struct Item<'a, 'b> {
    w: Mat<'a>,
    x: &'b [f32],
    row0: usize,
    out: &'b mut [f32],
}

/// Q8_0-Zeile · x ohne Zwischenpuffer: Summe ueber Bloecke d_b * (q_b · x_b), q_b · x_b exakt in f32
fn dot_q8_0(row: &[u8], x: &[f32]) -> f32 {
    let mut s = 0.0f32;
    for (b, xb) in row.chunks_exact(34).zip(x.chunks_exact(32)) {
        let d = half::f16::from_le_bytes([b[0], b[1]]).to_f32();
        let mut acc = [0.0f32; 8];
        for (qc, xc) in b[2..].chunks_exact(8).zip(xb.chunks_exact(8)) {
            for k in 0..8 {
                acc[k] += (qc[k] as i8) as f32 * xc[k];
            }
        }
        s +=
            d * (((acc[0] + acc[4]) + (acc[1] + acc[5])) + ((acc[2] + acc[6]) + (acc[3] + acc[7])));
    }
    s
}

fn run_items(items: Vec<Item>) {
    let mut scratch: Vec<f32> = Vec::new();
    for it in items {
        if it.w.ty == GgmlType::Q8_0 {
            for (k, o) in it.out.iter_mut().enumerate() {
                *o = dot_q8_0(it.w.row(it.row0 + k), it.x);
            }
            continue;
        }
        scratch.resize(it.w.n_in, 0.0);
        for (k, o) in it.out.iter_mut().enumerate() {
            dequant_row(it.w.ty, it.w.row(it.row0 + k), &mut scratch);
            *o = dot(&scratch, it.x);
        }
    }
}

/// Fuehrt mehrere Matrix-Vektor-Auftraege aus, verteilt auf `threads` Threads (1 = ohne Threads).
pub fn matvec_batch(jobs: Vec<Job>, threads: usize) {
    let mut items = Vec::new();
    for j in jobs {
        assert_eq!(j.x.len(), j.w.n_in, "Eingangslaenge");
        assert_eq!(j.out.len(), j.w.n_out, "Ausgangslaenge");
        for (c, out) in j.out.chunks_mut(CHUNK_ROWS).enumerate() {
            items.push(Item {
                w: j.w,
                x: j.x,
                row0: c * CHUNK_ROWS,
                out,
            });
        }
    }
    let total_work: usize = items.iter().map(|i| i.out.len() * i.w.n_in).sum();
    let threads = if total_work < (1 << 18) {
        1
    } else {
        threads.max(1).min(items.len())
    };
    if threads <= 1 {
        run_items(items);
        return;
    }
    let mut buckets: Vec<Vec<Item>> = (0..threads).map(|_| Vec::new()).collect();
    for (k, it) in items.into_iter().enumerate() {
        buckets[k % threads].push(it);
    }
    std::thread::scope(|s| {
        for b in buckets {
            s.spawn(move || run_items(b));
        }
    });
}

pub fn matvec(w: Mat, x: &[f32], out: &mut [f32], threads: usize) {
    matvec_batch(vec![Job { w, x, out }], threads);
}

/// RMSNorm mit Gewicht: y = x / sqrt(mean(x^2) + eps) * w (Summe in f64 wie ggml)
pub fn rms_norm(x: &[f32], w: &[f32], eps: f32, y: &mut [f32]) {
    let ss: f64 = x.iter().map(|&v| (v as f64) * (v as f64)).sum();
    let mean = (ss / x.len() as f64) as f32;
    let scale = 1.0 / (mean + eps).sqrt();
    for ((o, &v), &g) in y.iter_mut().zip(x).zip(w) {
        *o = v * scale * g;
    }
}

pub fn rms_norm_inplace(x: &mut [f32], w: &[f32], eps: f32) {
    let ss: f64 = x.iter().map(|&v| (v as f64) * (v as f64)).sum();
    let mean = (ss / x.len() as f64) as f32;
    let scale = 1.0 / (mean + eps).sqrt();
    for (v, &g) in x.iter_mut().zip(w) {
        *v = *v * scale * g;
    }
}

/// L2-Normierung: x / max(||x||, eps)
pub fn l2_norm_inplace(x: &mut [f32], eps: f32) {
    let ss: f64 = x.iter().map(|&v| (v as f64) * (v as f64)).sum();
    let scale = 1.0 / (ss.sqrt() as f32).max(eps);
    for v in x.iter_mut() {
        *v *= scale;
    }
}

#[inline]
pub fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + (-x).exp())
}

#[inline]
pub fn silu(x: f32) -> f32 {
    x / (1.0 + (-x).exp())
}

/// softplus mit Schwelle 20 (darueber linear, wie ggml)
#[inline]
pub fn softplus(x: f32) -> f32 {
    if x > 20.0 {
        x
    } else {
        (1.0 + x.exp()).ln()
    }
}

/// Softmax in place (Maximum abziehen, Summe in f64)
pub fn softmax_inplace(x: &mut [f32]) {
    let m = x.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let mut s = 0.0f64;
    for v in x.iter_mut() {
        *v = (*v - m).exp();
        s += *v as f64;
    }
    let inv = (1.0 / s) as f32;
    for v in x.iter_mut() {
        *v *= inv;
    }
}

/// NEOX-RoPE auf die ersten `n_rot` Dimensionen eines Kopfs: Paare (i, i + n_rot/2),
/// Winkel theta_i = pos * base^(-2i/n_rot) (iterativ multipliziert wie ggml).
pub fn rope_neox(x: &mut [f32], pos: usize, n_rot: usize, freq_base: f32, freq_scale: f32) {
    let half = n_rot / 2;
    let theta_scale = freq_base.powf(-2.0 / n_rot as f32);
    let mut theta = pos as f32;
    for i in 0..half {
        let t = theta * freq_scale;
        let (s, c) = (t.sin(), t.cos());
        let x0 = x[i];
        let x1 = x[i + half];
        x[i] = x0 * c - x1 * s;
        x[i + half] = x0 * s + x1 * c;
        theta *= theta_scale;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn softmax_sums_to_one() {
        let mut v = vec![1.0, 2.0, 3.0, -1.0];
        softmax_inplace(&mut v);
        let s: f32 = v.iter().sum();
        assert!((s - 1.0).abs() < 1e-6);
        assert!(v[2] > v[1] && v[1] > v[0]);
    }

    #[test]
    fn rope_pos0_identity() {
        let mut v: Vec<f32> = (0..8).map(|i| i as f32).collect();
        let w = v.clone();
        rope_neox(&mut v, 0, 4, 10000.0, 1.0);
        assert_eq!(v, w);
    }

    #[test]
    fn dot_matches_naive() {
        let a: Vec<f32> = (0..37).map(|i| i as f32 * 0.5).collect();
        let b: Vec<f32> = (0..37).map(|i| 1.0 - i as f32 * 0.01).collect();
        let n: f32 = a.iter().zip(&b).map(|(x, y)| x * y).sum();
        assert!((dot(&a, &b) - n).abs() < 1e-3);
    }
}
