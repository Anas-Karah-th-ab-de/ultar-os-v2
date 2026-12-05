//! Referenz-Vorwaertsrechnung `qwen35moe` Token fuer Token (Decode), f32, nach llama.cpp-Mathematik.
//! Zustaende: KV-Cache (volle Attention), Conv- und SSM-Zustand (Gated DeltaNet).

use crate::cpu::ops::{self, Job, Mat};
use crate::gguf::Gguf;
use crate::model::{FullAttn, LayerDesc, LinearAttn, Mixer, ModelDesc, MoeFfn};

/// Klein gehaltene f32-Gewichte einer Schicht (einmal gelesen)
struct LayerSmall {
    attn_norm: Vec<f32>,
    post_norm: Vec<f32>,
    q_norm: Vec<f32>,
    k_norm: Vec<f32>,
    conv1d: Vec<f32>,
    dt_bias: Vec<f32>,
    ssm_a: Vec<f32>,
    ssm_norm: Vec<f32>,
}

/// Zustand einer Schicht
enum LayerState {
    Full { k: Vec<f32>, v: Vec<f32> },
    Linear { conv: Vec<f32>, ssm: Vec<f32> },
}

/// Schalter fuer Vergleichsversuche (Umgebung): ULTAR_GDN_MAP=div (k-Kopf h / r statt h % n_k),
/// ULTAR_KV_F16=1 (KV-Cache auf f16 runden wie llama.cpp-Standard)
#[derive(Clone, Copy, Default)]
pub struct Variant {
    pub gdn_div: bool,
    pub kv_f16: bool,
}

impl Variant {
    pub fn from_env() -> Self {
        Variant {
            gdn_div: std::env::var("ULTAR_GDN_MAP")
                .map(|v| v == "div")
                .unwrap_or(false),
            kv_f16: std::env::var("ULTAR_KV_F16")
                .map(|v| v == "1")
                .unwrap_or(false),
        }
    }
}

pub struct CpuModel<'g> {
    pub g: &'g Gguf,
    pub desc: ModelDesc,
    small: Vec<LayerSmall>,
    output_norm: Vec<f32>,
    state: Vec<LayerState>,
    /// Anzahl bereits verarbeiteter Positionen
    pub n_past: usize,
    pub threads: usize,
    pub variant: Variant,
}

impl<'g> CpuModel<'g> {
    pub fn new(g: &'g Gguf, desc: ModelDesc, threads: usize) -> Self {
        let small = desc.layers.iter().map(|l| Self::load_small(g, l)).collect();
        let output_norm = ops::load_f32(g, &desc.output_norm);
        let variant = Variant::from_env();
        let mut m = CpuModel {
            g,
            desc,
            small,
            output_norm,
            state: Vec::new(),
            n_past: 0,
            threads,
            variant,
        };
        m.reset();
        m
    }

    fn load_small(g: &Gguf, l: &LayerDesc) -> LayerSmall {
        let mut s = LayerSmall {
            attn_norm: ops::load_f32(g, &l.attn_norm),
            post_norm: ops::load_f32(g, &l.post_attn_norm),
            q_norm: Vec::new(),
            k_norm: Vec::new(),
            conv1d: Vec::new(),
            dt_bias: Vec::new(),
            ssm_a: Vec::new(),
            ssm_norm: Vec::new(),
        };
        match &l.mixer {
            Mixer::Full(a) => {
                s.q_norm = ops::load_f32(g, &a.q_norm);
                s.k_norm = ops::load_f32(g, &a.k_norm);
            }
            Mixer::Linear(a) => {
                s.conv1d = ops::load_f32(g, &a.conv1d);
                s.dt_bias = ops::load_f32(g, &a.dt_bias);
                s.ssm_a = ops::load_f32(g, &a.a);
                s.ssm_norm = ops::load_f32(g, &a.norm);
            }
        }
        s
    }

    /// Alle Zustaende leeren (neue Sequenz)
    pub fn reset(&mut self) {
        let d = &self.desc;
        let ssm = &d.ssm;
        self.state = d
            .layers
            .iter()
            .map(|l| match l.mixer {
                Mixer::Full(_) => LayerState::Full {
                    k: Vec::new(),
                    v: Vec::new(),
                },
                Mixer::Linear(_) => LayerState::Linear {
                    conv: vec![0.0; (ssm.conv_kernel - 1) * ssm.conv_channels()],
                    ssm: vec![0.0; ssm.n_v_heads * ssm.head_v_dim() * ssm.head_v_dim()],
                },
            })
            .collect();
        self.n_past = 0;
    }

    /// Ein Token an Position `n_past` verarbeiten, liefert die Logits (n_vocab).
    pub fn forward(&mut self, token: u32) -> Vec<f32> {
        let d = &self.desc;
        let g = self.g;
        let n_embd = d.n_embd;
        let pos = self.n_past;
        let eps = d.rms_eps;

        // Einbettung
        let emb = Mat::new(g, &d.tok_embd);
        let mut x = vec![0.0f32; n_embd];
        let rb = emb.ty.row_bytes(n_embd);
        crate::quant::dequant_row(
            emb.ty,
            &emb.data[token as usize * rb..(token as usize + 1) * rb],
            &mut x,
        );

        let mut xn = vec![0.0f32; n_embd];
        for il in 0..d.layers.len() {
            let layer = &d.layers[il];
            let small = &self.small[il];
            ops::rms_norm(&x, &small.attn_norm, eps, &mut xn);
            let a = match (&layer.mixer, &mut self.state[il]) {
                (Mixer::Full(fa), LayerState::Full { k, v }) => {
                    full_attn(g, d, fa, small, &xn, pos, k, v, self.threads, self.variant)
                }
                (Mixer::Linear(la), LayerState::Linear { conv, ssm }) => {
                    linear_attn(g, d, la, small, &xn, conv, ssm, self.threads, self.variant)
                }
                _ => unreachable!("Schichttyp und Zustand passen nicht"),
            };
            for (xi, ai) in x.iter_mut().zip(&a) {
                *xi += ai;
            }
            ops::rms_norm(&x, &small.post_norm, eps, &mut xn);
            let f = moe_ffn(g, d, &layer.ffn, &xn, self.threads);
            for (xi, fi) in x.iter_mut().zip(&f) {
                *xi += fi;
            }
        }
        ops::rms_norm_inplace(&mut x, &self.output_norm, eps);
        let mut logits = vec![0.0f32; d.n_vocab];
        ops::matvec(Mat::new(g, &d.output), &x, &mut logits, self.threads);
        self.n_past += 1;
        logits
    }
}

/// Volle Attention mit Q-Gate, Q/K-RMSNorm je Kopf, RoPE, GQA (q-Kopf h -> kv-Kopf h / (n_head/n_head_kv)).
#[allow(clippy::too_many_arguments)]
fn full_attn(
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
) -> Vec<f32> {
    let hd = d.head_dim;
    let nh = d.n_head;
    let nkv = d.n_head_kv;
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
    // je Kopf [Query hd | Gate hd]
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
    for h in 0..nkv {
        let kh = &mut k[h * hd..(h + 1) * hd];
        ops::rms_norm_inplace(kh, &s.k_norm, d.rms_eps);
        ops::rope_neox(kh, pos, d.rope.n_rot, d.rope.freq_base, d.rope.freq_scale);
    }
    if var.kv_f16 {
        for a in k.iter_mut().chain(v.iter_mut()) {
            *a = half::f16::from_f32(*a).to_f32();
        }
    }
    kc.extend_from_slice(&k);
    vc.extend_from_slice(&v);
    let n_kv = pos + 1;
    debug_assert_eq!(kc.len(), n_kv * nkv * hd);
    let scale = 1.0 / (hd as f32).sqrt();
    let group = nh / nkv;
    let mut o = vec![0.0f32; nh * hd];
    let mut sc = vec![0.0f32; n_kv];
    for h in 0..nh {
        let kvh = h / group;
        let qh = &q[h * hd..(h + 1) * hd];
        for (t, s_t) in sc.iter_mut().enumerate() {
            let kt = &kc[(t * nkv + kvh) * hd..(t * nkv + kvh + 1) * hd];
            *s_t = ops::dot(qh, kt) * scale;
        }
        ops::softmax_inplace(&mut sc);
        let oh = &mut o[h * hd..(h + 1) * hd];
        for (t, &p) in sc.iter().enumerate() {
            let vt = &vc[(t * nkv + kvh) * hd..(t * nkv + kvh + 1) * hd];
            for (a, &b) in oh.iter_mut().zip(vt) {
                *a += p * b;
            }
        }
        for (a, &gt) in oh.iter_mut().zip(&gate[h * hd..(h + 1) * hd]) {
            *a *= ops::sigmoid(gt);
        }
    }
    let mut out = vec![0.0f32; d.n_embd];
    ops::matvec(Mat::new(g, &fa.wo), &o, &mut out, threads);
    out
}

/// Gated DeltaNet, ein Token (autoregressiv).
#[allow(clippy::too_many_arguments)]
fn linear_attn(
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
    let dk = sd.state_size; // 128
    let nk = sd.n_group; // 16
    let nv = sd.n_v_heads; // 32
    let dv = sd.head_v_dim(); // 128
    let ch = sd.conv_channels(); // 8192
    let kc = sd.conv_kernel; // 4
    let mut qkv = vec![0.0f32; ch];
    let mut z = vec![0.0f32; sd.inner_size];
    let mut beta = vec![0.0f32; nv];
    let mut alpha = vec![0.0f32; nv];
    ops::matvec_batch(
        vec![
            Job {
                w: Mat::new(g, &la.wqkv),
                x: xn,
                out: &mut qkv,
            },
            Job {
                w: Mat::new(g, &la.wgate),
                x: xn,
                out: &mut z,
            },
            Job {
                w: Mat::new(g, &la.beta),
                x: xn,
                out: &mut beta,
            },
            Job {
                w: Mat::new(g, &la.alpha),
                x: xn,
                out: &mut alpha,
            },
        ],
        threads,
    );
    // beta = sigmoid, gate g = softplus(alpha + dt_bias) * ssm_a
    let gdecay: Vec<f32> = (0..nv)
        .map(|h| ops::softplus(alpha[h] + s.dt_bias[h]) * s.ssm_a[h])
        .collect();
    for b in beta.iter_mut() {
        *b = ops::sigmoid(*b);
    }
    // kausale Conv1d (Kern kc): Fenster [Zustand (kc-1, aelteste zuerst) | aktueller Wert]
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
        let decay = gdecay[h].exp();
        for a in st.iter_mut() {
            *a *= decay;
        }
        for j in 0..dv {
            let row = &st[j * dk..(j + 1) * dk];
            delta[j] = (vh[j] - ops::dot(row, khv)) * beta[h];
        }
        for j in 0..dv {
            let row = &mut st[j * dk..(j + 1) * dk];
            let dj = delta[j];
            for (r, &ki) in row.iter_mut().zip(khv) {
                *r += ki * dj;
            }
        }
        let oh = &mut o[h * dv..(h + 1) * dv];
        for j in 0..dv {
            oh[j] = ops::dot(&st[j * dk..(j + 1) * dk], qh) * scale;
        }
        // gated RMSNorm: RMSNorm(o_h) * ssm_norm * silu(z_h)
        ops::rms_norm_inplace(oh, &s.ssm_norm, d.rms_eps);
        for (a, &zz) in oh.iter_mut().zip(&z[h * dv..(h + 1) * dv]) {
            *a *= ops::silu(zz);
        }
    }
    let mut out = vec![0.0f32; d.n_embd];
    ops::matvec(Mat::new(g, &la.out), &o, &mut out, threads);
    out
}

/// MoE: Softmax-Router, Top-k, Gewichte normiert; SwiGLU-Experten; geteilter Experte mit Sigmoid-Gate.
fn moe_ffn(g: &Gguf, d: &ModelDesc, f: &MoeFfn, xn: &[f32], threads: usize) -> Vec<f32> {
    let n_exp = d.n_expert;
    let k = d.n_expert_used;
    let ff = d.n_ff_exp;
    let mut probs = vec![0.0f32; n_exp];
    ops::matvec(Mat::new(g, &f.router), xn, &mut probs, threads);
    ops::softmax_inplace(&mut probs);
    let sel = top_k(&probs, k);
    let wsum: f32 = sel
        .iter()
        .map(|&e| probs[e])
        .sum::<f32>()
        .max(6.103515625e-5);
    let weights: Vec<f32> = sel.iter().map(|&e| probs[e] / wsum).collect();

    let ffs = d.n_ff_shexp;
    let shared = match (&f.shared_gate, &f.shared_up, &f.shared_down) {
        (Some(gate), Some(up), Some(down)) => Some((gate, up, down)),
        _ => None,
    };
    let mut gate = vec![0.0f32; k * ff];
    let mut up = vec![0.0f32; k * ff];
    let mut sg = vec![0.0f32; ffs];
    let mut su = vec![0.0f32; ffs];
    let mut sgate = [0.0f32; 1];
    {
        let mut jobs = Vec::new();
        for ((&e, gch), uch) in sel.iter().zip(gate.chunks_mut(ff)).zip(up.chunks_mut(ff)) {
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
        if let Some((shared_gate, shared_up, _)) = shared {
            jobs.push(Job {
                w: Mat::new(g, shared_gate),
                x: xn,
                out: &mut sg,
            });
            jobs.push(Job {
                w: Mat::new(g, shared_up),
                x: xn,
                out: &mut su,
            });
            if let Some(gi) = &f.shared_gate_inp {
                jobs.push(Job {
                    w: Mat::new(g, gi),
                    x: xn,
                    out: &mut sgate,
                });
            }
        }
        ops::matvec_batch(jobs, threads);
    }
    let act: Vec<f32> = gate
        .iter()
        .zip(&up)
        .map(|(&a, &b)| ops::silu(a) * b)
        .collect();
    let sact: Vec<f32> = sg
        .iter()
        .zip(&su)
        .map(|(&a, &b)| ops::silu(a) * b)
        .collect();
    let mut downs = vec![0.0f32; k * d.n_embd];
    let mut sdown = vec![0.0f32; d.n_embd];
    {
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
        if let Some((_, _, shared_down)) = shared {
            jobs.push(Job {
                w: Mat::new(g, shared_down),
                x: &sact,
                out: &mut sdown,
            });
        }
        ops::matvec_batch(jobs, threads);
    }
    let mut out = vec![0.0f32; d.n_embd];
    for (w, dn) in weights.iter().zip(downs.chunks(d.n_embd)) {
        for (o, &v) in out.iter_mut().zip(dn) {
            *o += w * v;
        }
    }
    if shared.is_some() {
        let sgv = if f.shared_gate_inp.is_some() {
            ops::sigmoid(sgate[0])
        } else {
            1.0
        };
        for (o, &v) in out.iter_mut().zip(&sdown) {
            *o += v * sgv;
        }
    }
    out
}

/// Indizes der k groessten Werte, absteigend (bei Gleichstand kleinerer Index zuerst)
pub fn top_k(v: &[f32], k: usize) -> Vec<usize> {
    let mut idx: Vec<usize> = (0..v.len()).collect();
    idx.sort_by(|&a, &b| {
        v[b].partial_cmp(&v[a])
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.cmp(&b))
    });
    idx.truncate(k);
    idx
}
