//! Referenz-Vorwaertsrechnung `qwen4exp` (Qwen4) Token fuer Token, nach llama.cpp (`models/qwen4exp.cpp`):
//! Hyper-Connections (hc parallele Residualstroeme, je Schicht ein Mischer vor dem Mischer und vor dem
//! MoE), N-Gramm-Einbettung (PLE) vor ihrer Schicht, Sparse-Attention mit Indexer (QSA) in den vollen
//! Schichten. Mischer und MoE sind die von Qwen3.5 (`blocks.rs`); das DeltaNet-Gate ist sigmoid.

use super::blocks::{full_attn, linear_attn, moe_ffn};
use super::{top_k, CpuModel, LayerSmall, LayerState, PleSmall};
use crate::cpu::ops::{self, Job, Mat};
use crate::gguf::Gguf;
use crate::model::{HcMix, Indexer, Mixer, ModelDesc, PleLayer, Qwen4Desc};
use crate::quant::dequant_row;

impl CpuModel<'_> {
    /// Ein Token an Position `n_past`, liefert die Logits (NaN, wenn Teile der Beschreibung fehlen)
    pub(super) fn forward_hc(&mut self, token: u32) -> Vec<f32> {
        let g = self.g;
        let d = &self.desc;
        let Some(q) = d.q4.as_deref() else {
            return vec![f32::NAN; d.n_vocab];
        };
        let (ne, hc, pos, threads) = (d.n_embd, q.hc, self.n_past, self.threads);
        let x = embed(g, d, token);
        // der breite Residualstrom beginnt als hc gleiche Kopien der Einbettung
        let mut res: Vec<f32> = (0..hc).flat_map(|_| x.iter().copied()).collect();
        self.tokens.push(token);
        let ple_emb = q.ple_table.as_ref().map(|_| ple_embed(g, q, &self.tokens));
        for (il, layer) in d.layers.iter().enumerate() {
            let small = &self.small[il];
            let Some(hcl) = layer.hc.as_ref() else {
                return vec![f32::NAN; d.n_vocab];
            };
            if let (Some(pl), Some(ps), Some(e)) = (&layer.ple, &small.ple, &ple_emb) {
                let ple = Ple { pl, ps, q };
                ple.step(g, d, e, &mut res, &mut self.ple_hist, threads);
            }
            let (mixed, inject) = hc_mix(g, d, hc, &hcl.attn, &small.attn_norm, &res, threads);
            let a = match (&layer.mixer, &mut self.state[il]) {
                (Mixer::Full(fa), LayerState::Full { k, v, ik, pk }) => {
                    let sel = fa.indexer.as_ref().and_then(|ix| {
                        let st = QsaState { ik, pk };
                        qsa_select(g, d, q, ix, small, &mixed, pos, st, threads)
                    });
                    let sel = sel.as_deref();
                    full_attn(
                        g,
                        d,
                        fa,
                        small,
                        &mixed,
                        pos,
                        k,
                        v,
                        threads,
                        self.variant,
                        sel,
                    )
                }
                (Mixer::Linear(la), LayerState::Linear { conv, ssm }) => {
                    linear_attn(g, d, la, small, &mixed, conv, ssm, threads, self.variant)
                }
                _ => unreachable!("Schichttyp und Zustand passen nicht"),
            };
            combine(&mut res, &a, &inject, ne);
            let (mixed, inject) = hc_mix(g, d, hc, &hcl.ffn, &small.post_norm, &res, threads);
            let f = moe_ffn(g, d, &layer.ffn, &mixed, threads);
            combine(&mut res, &f, &inject, ne);
        }
        // der letzte Mischer ist die Ausgangsnorm
        let (mixed, _) = hc_mix(g, d, hc, &q.head, &self.output_norm, &res, threads);
        let mut logits = vec![0.0f32; d.n_vocab];
        ops::matvec(Mat::new(g, &d.output), &mixed, &mut logits, threads);
        self.n_past += 1;
        logits
    }
}

fn embed(g: &Gguf, d: &ModelDesc, token: u32) -> Vec<f32> {
    let emb = Mat::new(g, &d.tok_embd);
    let rb = emb.ty.row_bytes(d.n_embd);
    let t = token as usize;
    let mut x = vec![0.0f32; d.n_embd];
    dequant_row(emb.ty, &emb.data[t * rb..(t + 1) * rb], &mut x);
    x
}

/// RMSNorm je Strom (Gewicht je Strom) von `x` nach `y`
fn norm_streams(x: &[f32], w: &[f32], eps: f32, ne: usize, y: &mut [f32]) {
    for ((xs, ws), ys) in x.chunks(ne).zip(w.chunks(ne)).zip(y.chunks_mut(ne)) {
        ops::rms_norm(xs, ws, eps, ys);
    }
}

/// HC-Mischer: RMSNorm je Strom mal Gewicht, Rang-Projektion (1/hc) mit SiLU, Gate je Element
/// (sigmoid), Mittel ueber die Stroeme. Liefert den gemischten Strom und die Einspeisung (1/hc) je Strom.
fn hc_mix(
    g: &Gguf,
    d: &ModelDesc,
    hc: usize,
    m: &HcMix,
    norm: &[f32],
    x: &[f32],
    threads: usize,
) -> (Vec<f32>, Vec<f32>) {
    let ne = d.n_embd;
    let mut xn = vec![0.0f32; hc * ne];
    norm_streams(x, norm, d.rms_eps, ne, &mut xn);
    let mut lo = vec![0.0f32; m.down.n_out()];
    let mut inject = vec![0.0f32; m.inject.as_ref().map_or(0, |t| t.n_out())];
    let mut jobs = vec![Job {
        w: Mat::new(g, &m.down),
        x: &xn,
        out: &mut lo,
    }];
    if let Some(t) = &m.inject {
        jobs.push(Job {
            w: Mat::new(g, t),
            x: &xn,
            out: &mut inject,
        });
    }
    ops::matvec_batch(jobs, threads);
    let sc = 1.0 / hc as f32;
    for v in lo.iter_mut() {
        *v = ops::silu(*v * sc);
    }
    for v in inject.iter_mut() {
        *v *= sc;
    }
    let mut gate = vec![0.0f32; hc * ne];
    ops::matvec(Mat::new(g, &m.up), &lo, &mut gate, threads);
    let mut mixed = vec![0.0f32; ne];
    for s in 0..hc {
        for (i, o) in mixed.iter_mut().enumerate() {
            *o += xn[s * ne + i] * ops::sigmoid(gate[s * ne + i]);
        }
    }
    for v in mixed.iter_mut() {
        *v *= sc;
    }
    (mixed, inject)
}

/// Strom s bekommt den Blockausgang mal 2*sigmoid(Einspeisung s) dazu
fn combine(res: &mut [f32], block: &[f32], inject: &[f32], ne: usize) {
    for (s, &inj) in inject.iter().enumerate() {
        let w = 2.0 * ops::sigmoid(inj);
        for (r, &b) in res[s * ne..(s + 1) * ne].iter_mut().zip(block) {
            *r += b * w;
        }
    }
}

/// N-Gramm-Einbettung der letzten Position: je N-Gramm (2..=n) ein Hash aus den Token, je Kopf eine Zeile
/// der Tabelle; ein EOS (oder der Sequenzanfang) schneidet alles davor ab
fn ple_embed(g: &Gguf, q: &Qwen4Desc, tokens: &[u32]) -> Vec<f32> {
    let Some(table) = q.ple_table.as_ref() else {
        return Vec::new();
    };
    let (hd, n, per) = (table.n_in(), q.ple_ngram, q.ple_heads_per_ngram);
    let eos = q.ple_eos as u64;
    let p = tokens.len() - 1;
    let mut ctx = vec![tokens[p] as u64; n];
    let mut cut = false;
    for (s, c) in ctx.iter_mut().enumerate().skip(1) {
        let t = if cut || s > p {
            None
        } else {
            Some(tokens[p - s] as u64)
        };
        cut = cut || t.is_none_or(|t| t == eos);
        *c = if cut { eos } else { t.unwrap_or(eos) };
    }
    let data = table.bytes(g);
    let rb = table.row_bytes();
    let mut out = vec![0.0f32; (n - 1) * per * hd];
    for k in 2..=n {
        let mut mixed = ctx[0].wrapping_mul(q.ple_multipliers[0]);
        for (c, m) in ctx.iter().zip(&q.ple_multipliers).take(k).skip(1) {
            mixed ^= c.wrapping_mul(*m);
        }
        for gi in 0..per {
            let h = (k - 2) * per + gi;
            let row = (mixed % q.ple_vocab[h] + q.ple_offsets[h]) as usize;
            dequant_row(
                table.ty,
                &data[row * rb..(row + 1) * rb],
                &mut out[h * hd..(h + 1) * hd],
            );
        }
    }
    out
}

/// PLE-Schritt einer Schicht
struct Ple<'a> {
    pl: &'a PleLayer,
    ps: &'a PleSmall,
    q: &'a Qwen4Desc,
}

impl Ple<'_> {
    /// Gate je Strom, kausale Conv (Abstand n) mit SiLU; beides kommt auf den Residualstrom
    fn step(
        &self,
        g: &Gguf,
        d: &ModelDesc,
        e: &[f32],
        res: &mut [f32],
        hist: &mut Vec<f32>,
        threads: usize,
    ) {
        let gated = self.gated(g, d, e, res, threads);
        let mut normd = vec![0.0f32; gated.len()];
        norm_streams(&gated, &self.ps.norm_conv, d.rms_eps, d.n_embd, &mut normd);
        self.conv(&gated, &normd, res, hist);
    }

    /// Wert mal Gate je Strom: Gate aus Schluessel und Strom (vorzeichenbehaftete Wurzel, sigmoid)
    fn gated(&self, g: &Gguf, d: &ModelDesc, e: &[f32], res: &[f32], threads: usize) -> Vec<f32> {
        let (ne, eps, hc) = (d.n_embd, d.rms_eps, self.q.hc);
        let (pl, ps) = (self.pl, self.ps);
        let mut key = vec![0.0f32; hc * ne];
        let mut value = vec![0.0f32; ne];
        let jobs = vec![
            Job {
                w: Mat::new(g, &pl.key),
                x: e,
                out: &mut key,
            },
            Job {
                w: Mat::new(g, &pl.value),
                x: e,
                out: &mut value,
            },
        ];
        ops::matvec_batch(jobs, threads);
        let mut kn = vec![0.0f32; hc * ne];
        let mut qn = vec![0.0f32; hc * ne];
        norm_streams(&key, &ps.norm_key, eps, ne, &mut kn);
        norm_streams(res, &ps.norm_query, eps, ne, &mut qn);
        let mut gated = vec![0.0f32; hc * ne];
        for ((ks, qs), gs) in kn.chunks(ne).zip(qn.chunks(ne)).zip(gated.chunks_mut(ne)) {
            let sc = ops::dot(ks, qs) / (ne as f32).sqrt();
            let sgn = if sc > 0.0 {
                1.0
            } else if sc < 0.0 {
                -1.0
            } else {
                0.0
            };
            let gate = ops::sigmoid(sgn * sc.abs().max(1e-6).sqrt());
            for (o, &v) in gs.iter_mut().zip(&value) {
                *o = v * gate;
            }
        }
        gated
    }

    /// Conv je Kanal ueber [Verlauf | aktuell], Residuum += Gate-Ausgang + silu(Conv); Verlauf fortschreiben
    fn conv(&self, gated: &[f32], normd: &[f32], res: &mut [f32], hist: &mut Vec<f32>) {
        let hd = gated.len();
        let (kern, dil) = (self.q.ple_conv_kernel, self.q.ple_ngram);
        let nh = (kern - 1) * dil;
        for c in 0..hd {
            let w = &self.ps.conv1d[c * kern..(c + 1) * kern];
            let mut acc = 0.0f32;
            for (k, &wk) in w.iter().enumerate() {
                let back = (kern - 1 - k) * dil;
                let v = if back == 0 {
                    normd[c]
                } else {
                    hist[(nh - back) * hd + c]
                };
                acc += wk * v;
            }
            res[c] += gated[c] + ops::silu(acc);
        }
        hist.drain(..hd);
        hist.extend_from_slice(normd);
    }
}

/// Indexer-Zustand einer vollen Schicht
struct QsaState<'a> {
    /// rohe Schluessel je Position
    ik: &'a mut Vec<f32>,
    /// gepoolte, normierte, gedrehte Schluessel je vollstaendigem Block
    pk: &'a mut Vec<f32>,
}

/// Block b ist vollstaendig: Mittel der rohen Schluessel, Norm, Drehung auf sein erstes Element
fn pool_block(d: &ModelDesc, q: &Qwen4Desc, s: &LayerSmall, st: &mut QsaState, b: usize) {
    let (dim, kp) = (q.idx_dim, q.kpool);
    let mut pooled = vec![0.0f32; dim];
    for m in 0..kp {
        let src = &st.ik[(b * kp + m) * dim..(b * kp + m + 1) * dim];
        for (a, &v) in pooled.iter_mut().zip(src) {
            *a += v;
        }
    }
    for a in pooled.iter_mut() {
        *a *= 1.0 / kp as f32;
    }
    ops::rms_norm_inplace(&mut pooled, &s.ik_norm, d.rms_eps);
    let r = &d.rope;
    ops::rope_neox(&mut pooled, b * kp, r.n_rot, r.freq_base, r.freq_scale);
    st.pk.extend_from_slice(&pooled);
}

/// Auswahl der Sparse-Attention fuer Position `pos`: alle Bloecke, solange sie ins Budget passen (dann
/// `None` = dicht), sonst die besten Bloecke nach Indexer-Wertung und der unvollstaendige Rest.
/// Versuch: `ULTAR_QSA=off` rechnet immer dicht.
#[allow(clippy::too_many_arguments)]
fn qsa_select(
    g: &Gguf,
    d: &ModelDesc,
    q: &Qwen4Desc,
    ix: &Indexer,
    s: &LayerSmall,
    xn: &[f32],
    pos: usize,
    mut st: QsaState,
    threads: usize,
) -> Option<Vec<usize>> {
    let (dim, kp) = (q.idx_dim, q.kpool);
    if kp == 0 || std::env::var("ULTAR_QSA").is_ok_and(|v| v == "off") {
        return None;
    }
    let mut kr = vec![0.0f32; dim];
    ops::matvec(Mat::new(g, &ix.k_proj), xn, &mut kr, threads);
    st.ik.extend_from_slice(&kr);
    let n = pos + 1;
    if n.is_multiple_of(kp) {
        pool_block(d, q, s, &mut st, n / kp - 1);
    }
    let (nv, budget) = (n / kp, q.idx_top_k / kp);
    if nv <= budget {
        return None;
    }
    let mut qv = vec![0.0f32; q.idx_heads * dim];
    ops::matvec(Mat::new(g, &ix.q_proj), xn, &mut qv, threads);
    let r = &d.rope;
    for qh in qv.chunks_mut(dim) {
        ops::rms_norm_inplace(qh, &s.iq_norm, d.rms_eps);
        ops::rope_neox(qh, pos, r.n_rot, r.freq_base, r.freq_scale);
    }
    // Wertung: Summe der gleichgerichteten Kopf-Skalarprodukte, je Kopf mal 1/sqrt(dim)
    let w = 1.0 / (dim as f32).sqrt();
    let score: Vec<f32> = st.pk[..nv * dim]
        .chunks(dim)
        .map(|kb| qv.chunks(dim).map(|qh| ops::dot(qh, kb).max(0.0) * w).sum())
        .collect();
    let mut cells: Vec<usize> = top_k(&score, budget)
        .into_iter()
        .flat_map(|b| b * kp..(b + 1) * kp)
        .collect();
    cells.extend((0..n % kp).map(|k| pos - k));
    cells.sort_unstable();
    Some(cells)
}
