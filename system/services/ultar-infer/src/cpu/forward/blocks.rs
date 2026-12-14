//! Bausteine einer Schicht der CPU-Referenz: volle Attention, Gated DeltaNet, MoE.
//! Jeder Baustein ist in benannte Schritte zerlegt; Rechnung und Reihenfolge sind die der Referenz.

use super::{top_k, LayerSmall, Variant};
use crate::cpu::ops::{self, Job, Mat};
use crate::gguf::Gguf;
use crate::model::{FullAttn, LinearAttn, ModelDesc, MoeFfn};

/// Volle Attention mit Q-Gate, Q/K-RMSNorm je Kopf, RoPE, GQA (q-Kopf h -> kv-Kopf h / (n_head/n_head_kv)).
#[allow(clippy::too_many_arguments)]
pub(super) fn full_attn(
    g: &Gguf,
    d: &ModelDesc,
    fa: &FullAttn,
    s: &LayerSmall,
    xn: &[f32],
    pos: usize,
    kc: &mut Vec<f32>,
    vc: &mut Vec<f32>,
    threads: usize,
    var: Variant,
    sel: Option<&[usize]>,
) -> Vec<f32> {
    let (qf, mut k, mut v) = qkv_project(g, d, fa, xn, threads);
    let (q, gate) = q_norm_rope(d, s, &qf, pos);
    k_norm_rope(d, s, &mut k, pos);
    if var.kv_f16 {
        for a in k.iter_mut().chain(v.iter_mut()) {
            *a = half::f16::from_f32(*a).to_f32();
        }
    }
    kc.extend_from_slice(&k);
    vc.extend_from_slice(&v);
    let n_kv = pos + 1;
    debug_assert_eq!(kc.len(), n_kv * d.attn.n_head_kv * d.attn.head_dim);
    let o = attend(d, &q, &gate, kc, vc, n_kv, sel);
    let mut out = vec![0.0f32; d.n_embd];
    ops::matvec(Mat::new(g, &fa.wo), &o, &mut out, threads);
    out
}

/// q (mit Gate), k, v in einem Stapel
fn qkv_project(
    g: &Gguf,
    d: &ModelDesc,
    fa: &FullAttn,
    xn: &[f32],
    threads: usize,
) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
    let (hd, nh, nkv) = (d.attn.head_dim, d.attn.n_head, d.attn.n_head_kv);
    let mut qf = vec![0.0f32; nh * hd * 2];
    let mut k = vec![0.0f32; nkv * hd];
    let mut v = vec![0.0f32; nkv * hd];
    ops::matvec_batch(
        vec![
            Job {
                w: Mat::new(g, &fa.wq),
                x: xn,
                out: &mut qf,
            },
            Job {
                w: Mat::new(g, &fa.wk),
                x: xn,
                out: &mut k,
            },
            Job {
                w: Mat::new(g, &fa.wv),
                x: xn,
                out: &mut v,
            },
        ],
        threads,
    );
    (qf, k, v)
}

/// je Kopf [Query hd | Gate hd]: Query normiert und gedreht, Gate unveraendert
fn q_norm_rope(d: &ModelDesc, s: &LayerSmall, qf: &[f32], pos: usize) -> (Vec<f32>, Vec<f32>) {
    let (hd, nh) = (d.attn.head_dim, d.attn.n_head);
    let mut q = vec![0.0f32; nh * hd];
    let mut gate = vec![0.0f32; nh * hd];
    for h in 0..nh {
        let src = &qf[h * 2 * hd..(h + 1) * 2 * hd];
        ops::rms_norm(
            &src[..hd],
            &s.q_norm,
            d.rms_eps,
            &mut q[h * hd..(h + 1) * hd],
        );
        gate[h * hd..(h + 1) * hd].copy_from_slice(&src[hd..]);
        ops::rope_neox(
            &mut q[h * hd..(h + 1) * hd],
            pos,
            d.rope.n_rot,
            d.rope.freq_base,
            d.rope.freq_scale,
        );
    }
    (q, gate)
}

fn k_norm_rope(d: &ModelDesc, s: &LayerSmall, k: &mut [f32], pos: usize) {
    let hd = d.attn.head_dim;
    for h in 0..d.attn.n_head_kv {
        let kh = &mut k[h * hd..(h + 1) * hd];
        ops::rms_norm_inplace(kh, &s.k_norm, d.rms_eps);
        ops::rope_neox(kh, pos, d.rope.n_rot, d.rope.freq_base, d.rope.freq_scale);
    }
}

/// Softmax-Attention ueber den KV-Cache je Kopf, Ausgang mit sigmoid(Gate); `sel`: nur diese
/// Positionen (aufsteigend, Sparse-Attention von Qwen4), sonst alle `n_kv`
#[allow(clippy::too_many_arguments)]
fn attend(
    d: &ModelDesc,
    q: &[f32],
    gate: &[f32],
    kc: &[f32],
    vc: &[f32],
    n_kv: usize,
    sel: Option<&[usize]>,
) -> Vec<f32> {
    let (hd, nh, nkv) = (d.attn.head_dim, d.attn.n_head, d.attn.n_head_kv);
    let scale = 1.0 / (hd as f32).sqrt();
    let group = nh / nkv;
    let cells: Vec<usize> = match sel {
        Some(s) => s.to_vec(),
        None => (0..n_kv).collect(),
    };
    let mut o = vec![0.0f32; nh * hd];
    let mut sc = vec![0.0f32; cells.len()];
    for h in 0..nh {
        let kvh = h / group;
        let qh = &q[h * hd..(h + 1) * hd];
        for (&t, s_t) in cells.iter().zip(sc.iter_mut()) {
            let kt = &kc[(t * nkv + kvh) * hd..(t * nkv + kvh + 1) * hd];
            *s_t = ops::dot(qh, kt) * scale;
        }
        ops::softmax_inplace(&mut sc);
        let oh = &mut o[h * hd..(h + 1) * hd];
        for (&t, &p) in cells.iter().zip(sc.iter()) {
            let vt = &vc[(t * nkv + kvh) * hd..(t * nkv + kvh + 1) * hd];
            for (a, &b) in oh.iter_mut().zip(vt) {
                *a += p * b;
            }
        }
        for (a, &gt) in oh.iter_mut().zip(&gate[h * hd..(h + 1) * hd]) {
            *a *= ops::sigmoid(gt);
        }
    }
    o
}

/// Projektionen einer DeltaNet-Schicht
struct LinProj {
    qkv: Vec<f32>,
    z: Vec<f32>,
    beta: Vec<f32>,
    alpha: Vec<f32>,
}

/// Gated DeltaNet, ein Token (autoregressiv).
#[allow(clippy::too_many_arguments)]
pub(super) fn linear_attn(
    g: &Gguf,
    d: &ModelDesc,
    la: &LinearAttn,
    s: &LayerSmall,
    xn: &[f32],
    conv: &mut [f32],
    ssm: &mut [f32],
    threads: usize,
    var: Variant,
) -> Vec<f32> {
    let sd = &d.ssm;
    let nv = sd.n_v_heads; // 32
    let LinProj {
        qkv,
        z,
        mut beta,
        alpha,
    } = lin_project(g, d, la, xn, threads);
    // beta = sigmoid, gate g = softplus(alpha + dt_bias) * ssm_a
    let gdecay: Vec<f32> = (0..nv)
        .map(|h| ops::softplus(alpha[h] + s.dt_bias[h]) * s.ssm_a[h])
        .collect();
    for b in beta.iter_mut() {
        *b = ops::sigmoid(*b);
    }
    let mut cx = conv_step(d, s, conv, &qkv);
    let o = delta_heads(d, s, &mut cx, ssm, &gdecay, &beta, &z, var);
    let mut out = vec![0.0f32; d.n_embd];
    ops::matvec(Mat::new(g, &la.out), &o, &mut out, threads);
    out
}

fn lin_project(g: &Gguf, d: &ModelDesc, la: &LinearAttn, xn: &[f32], threads: usize) -> LinProj {
    let sd = &d.ssm;
    let nv = sd.n_v_heads;
    let mut p = LinProj {
        qkv: vec![0.0f32; sd.conv_channels()],
        z: vec![0.0f32; sd.inner_size],
        beta: vec![0.0f32; nv],
        alpha: vec![0.0f32; nv],
    };
    ops::matvec_batch(
        vec![
            Job {
                w: Mat::new(g, &la.wqkv),
                x: xn,
                out: &mut p.qkv,
            },
            Job {
                w: Mat::new(g, &la.wgate),
                x: xn,
                out: &mut p.z,
            },
            Job {
                w: Mat::new(g, &la.beta),
                x: xn,
                out: &mut p.beta,
            },
            Job {
                w: Mat::new(g, &la.alpha),
                x: xn,
                out: &mut p.alpha,
            },
        ],
        threads,
    );
    p
}

/// kausale Conv1d (Kern kc): Fenster [Zustand (kc-1, aelteste zuerst) | aktueller Wert], danach SiLU
fn conv_step(d: &ModelDesc, s: &LayerSmall, conv: &mut [f32], qkv: &[f32]) -> Vec<f32> {
    let ch = d.ssm.conv_channels(); // 8192
    let kc = d.ssm.conv_kernel; // 4
    let w = &s.conv1d; // [ch][kc]
    let ns = kc - 1;
    let mut cx = vec![0.0f32; ch];
    for c in 0..ch {
        let st = &mut conv[c * ns..(c + 1) * ns];
        let wc = &w[c * kc..(c + 1) * kc];
        let mut acc = 0.0f32;
        for i in 0..ns {
            acc += st[i] * wc[i];
        }
        acc += qkv[c] * wc[ns];
        cx[c] = ops::silu(acc);
        st.copy_within(1.., 0);
        st[ns - 1] = qkv[c];
    }
    cx
}

/// DeltaNet-Rekurrenz je v-Kopf und gated RMSNorm; `cx` = [q | k | v] nach der Conv
#[allow(clippy::too_many_arguments)]
fn delta_heads(
    d: &ModelDesc,
    s: &LayerSmall,
    cx: &mut [f32],
    ssm: &mut [f32],
    gdecay: &[f32],
    beta: &[f32],
    z: &[f32],
    var: Variant,
) -> Vec<f32> {
    let sd = &d.ssm;
    let dk = sd.state_size; // 128
    let nk = sd.n_group; // 16
    let nv = sd.n_v_heads; // 32
    let dv = sd.head_v_dim(); // 128
    let (q_all, rest) = cx.split_at_mut(nk * dk);
    let (k_all, v_all) = rest.split_at_mut(nk * dk);
    for h in 0..nk {
        ops::l2_norm_inplace(&mut q_all[h * dk..(h + 1) * dk], d.rms_eps);
        ops::l2_norm_inplace(&mut k_all[h * dk..(h + 1) * dk], d.rms_eps);
    }
    let scale = 1.0 / (dk as f32).sqrt();
    let mut o = vec![0.0f32; nv * dv];
    let mut delta = vec![0.0f32; dv];
    for h in 0..nv {
        // v-Kopf h nutzt q/k-Kopf h % nk (ggml_repeat: Kachelung, keine Verschraenkung)
        let kh = if var.gdn_div { h / (nv / nk) } else { h % nk };
        let qh = &q_all[kh * dk..(kh + 1) * dk];
        let khv = &k_all[kh * dk..(kh + 1) * dk];
        let vh = &v_all[h * dv..(h + 1) * dv];
        let st = &mut ssm[h * dv * dk..(h + 1) * dv * dk]; // Zeile j (v-Index), Spalte i (k-Index)
        delta_update(st, gdecay[h].exp(), khv, vh, beta[h], &mut delta, dk);
        let oh = &mut o[h * dv..(h + 1) * dv];
        for j in 0..dv {
            oh[j] = ops::dot(&st[j * dk..(j + 1) * dk], qh) * scale;
        }
        // gated RMSNorm: RMSNorm(o_h) * ssm_norm * silu(z_h) (Qwen4: sigmoid(z_h))
        ops::rms_norm_inplace(oh, &s.ssm_norm, d.rms_eps);
        for (a, &zz) in oh.iter_mut().zip(&z[h * dv..(h + 1) * dv]) {
            *a *= if s.z_sigmoid {
                ops::sigmoid(zz)
            } else {
                ops::silu(zz)
            };
        }
    }
    o
}

/// Zustand eines Kopfs: S ← decay·S, delta = (v − S·k)·beta, S += k ⊗ delta
fn delta_update(
    st: &mut [f32],
    decay: f32,
    khv: &[f32],
    vh: &[f32],
    beta: f32,
    delta: &mut [f32],
    dk: usize,
) {
    for a in st.iter_mut() {
        *a *= decay;
    }
    for (j, dj) in delta.iter_mut().enumerate() {
        let row = &st[j * dk..(j + 1) * dk];
        *dj = (vh[j] - ops::dot(row, khv)) * beta;
    }
    for (j, &dj) in delta.iter().enumerate() {
        let row = &mut st[j * dk..(j + 1) * dk];
        for (r, &ki) in row.iter_mut().zip(khv) {
            *r += ki * dj;
        }
    }
}

/// Ergebnisse von gate/up (Experten und geteilter Experte)
struct GateUp {
    gate: Vec<f32>,
    up: Vec<f32>,
    sg: Vec<f32>,
    su: Vec<f32>,
    sgate: [f32; 1],
}

/// MoE: Softmax-Router, Top-k, Gewichte normiert; SwiGLU-Experten; geteilter Experte mit Sigmoid-Gate.
pub(super) fn moe_ffn(g: &Gguf, d: &ModelDesc, f: &MoeFfn, xn: &[f32], threads: usize) -> Vec<f32> {
    let (sel, weights) = route(g, d, f, xn, threads);
    let gu = gate_up(g, d, f, &sel, xn, threads);
    let act: Vec<f32> = gu
        .gate
        .iter()
        .zip(&gu.up)
        .map(|(&a, &b)| ops::silu(a) * b)
        .collect();
    let sact: Vec<f32> = gu
        .sg
        .iter()
        .zip(&gu.su)
        .map(|(&a, &b)| ops::silu(a) * b)
        .collect();
    let (downs, sdown) = down(g, d, f, &sel, &act, &sact, threads);
    let mut out = vec![0.0f32; d.n_embd];
    for (w, dn) in weights.iter().zip(downs.chunks(d.n_embd)) {
        for (o, &v) in out.iter_mut().zip(dn) {
            *o += w * v;
        }
    }
    if shared(f).is_some() {
        let sgv = if f.shared_gate_inp.is_some() {
            ops::sigmoid(gu.sgate[0])
        } else {
            1.0
        };
        for (o, &v) in out.iter_mut().zip(&sdown) {
            *o += v * sgv;
        }
    }
    out
}

type Shared<'a> = (
    &'a crate::model::TensorRef,
    &'a crate::model::TensorRef,
    &'a crate::model::TensorRef,
);

/// geteilter Experte (gate, up, down), wenn alle drei da sind
fn shared(f: &MoeFfn) -> Option<Shared<'_>> {
    match (&f.shared_gate, &f.shared_up, &f.shared_down) {
        (Some(gate), Some(up), Some(down)) => Some((gate, up, down)),
        _ => None,
    }
}

/// Router: Softmax, Top-k, Gewichte normiert (Summe mindestens 2^-14)
fn route(
    g: &Gguf,
    d: &ModelDesc,
    f: &MoeFfn,
    xn: &[f32],
    threads: usize,
) -> (Vec<usize>, Vec<f32>) {
    let mut probs = vec![0.0f32; d.moe.n_expert];
    ops::matvec(Mat::new(g, &f.router), xn, &mut probs, threads);
    ops::softmax_inplace(&mut probs);
    let sel = top_k(&probs, d.moe.n_expert_used);
    // 2^-14 (kleinste normale f16-Zahl), wie ggml
    let wsum: f32 = sel
        .iter()
        .map(|&e| probs[e])
        .sum::<f32>()
        .max(1.0 / 16384.0);
    let weights: Vec<f32> = sel.iter().map(|&e| probs[e] / wsum).collect();
    (sel, weights)
}

/// gate und up der gewaehlten Experten und des geteilten Experten (mit Gate-Eingang) in einem Stapel
fn gate_up(
    g: &Gguf,
    d: &ModelDesc,
    f: &MoeFfn,
    sel: &[usize],
    xn: &[f32],
    threads: usize,
) -> GateUp {
    let (k, ff, ffs) = (d.moe.n_expert_used, d.moe.n_ff_exp, d.moe.n_ff_shexp);
    let mut r = GateUp {
        gate: vec![0.0f32; k * ff],
        up: vec![0.0f32; k * ff],
        sg: vec![0.0f32; ffs],
        su: vec![0.0f32; ffs],
        sgate: [0.0f32; 1],
    };
    let mut jobs = Vec::new();
    for ((&e, gch), uch) in sel
        .iter()
        .zip(r.gate.chunks_mut(ff))
        .zip(r.up.chunks_mut(ff))
    {
        jobs.push(Job {
            w: Mat::expert(g, &f.gate_exps, e),
            x: xn,
            out: gch,
        });
        jobs.push(Job {
            w: Mat::expert(g, &f.up_exps, e),
            x: xn,
            out: uch,
        });
    }
    if let Some((shared_gate, shared_up, _)) = shared(f) {
        jobs.push(Job {
            w: Mat::new(g, shared_gate),
            x: xn,
            out: &mut r.sg,
        });
        jobs.push(Job {
            w: Mat::new(g, shared_up),
            x: xn,
            out: &mut r.su,
        });
        if let Some(gi) = &f.shared_gate_inp {
            jobs.push(Job {
                w: Mat::new(g, gi),
                x: xn,
                out: &mut r.sgate,
            });
        }
    }
    ops::matvec_batch(jobs, threads);
    r
}

/// down der gewaehlten Experten und des geteilten Experten in einem Stapel
fn down(
    g: &Gguf,
    d: &ModelDesc,
    f: &MoeFfn,
    sel: &[usize],
    act: &[f32],
    sact: &[f32],
    threads: usize,
) -> (Vec<f32>, Vec<f32>) {
    let (k, ff) = (d.moe.n_expert_used, d.moe.n_ff_exp);
    let mut downs = vec![0.0f32; k * d.n_embd];
    let mut sdown = vec![0.0f32; d.n_embd];
    let mut jobs = Vec::new();
    for ((&e, a), o) in sel
        .iter()
        .zip(act.chunks(ff))
        .zip(downs.chunks_mut(d.n_embd))
    {
        jobs.push(Job {
            w: Mat::expert(g, &f.down_exps, e),
            x: a,
            out: o,
        });
    }
    if let Some((_, _, shared_down)) = shared(f) {
        jobs.push(Job {
            w: Mat::new(g, shared_down),
            x: sact,
            out: &mut sdown,
        });
    }
    ops::matvec_batch(jobs, threads);
    (downs, sdown)
}
