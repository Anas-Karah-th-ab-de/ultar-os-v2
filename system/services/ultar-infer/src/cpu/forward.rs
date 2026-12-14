//! Referenz-Vorwaertsrechnung `qwen35moe` Token fuer Token (Decode), f32, nach llama.cpp-Mathematik.
//! Zustaende: KV-Cache (volle Attention), Conv- und SSM-Zustand (Gated DeltaNet).

use crate::cpu::ops::{self, Mat};
use crate::gguf::Gguf;
use crate::model::{LayerDesc, Mixer, ModelDesc};

mod blocks;
mod hc;
use blocks::{full_attn, linear_attn, moe_ffn};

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
    /// Ausgangs-Gate der DeltaNet-Norm: sigmoid (Qwen4) statt silu
    z_sigmoid: bool,
    /// Qwen4: Normen des Indexers (Query je Kopf, gepoolter Schluessel)
    iq_norm: Vec<f32>,
    ik_norm: Vec<f32>,
    /// Qwen4: Normen und Conv-Kern der N-Gramm-Einbettung
    ple: Option<PleSmall>,
}

struct PleSmall {
    norm_key: Vec<f32>,
    norm_query: Vec<f32>,
    norm_conv: Vec<f32>,
    /// [Kanal][Kern]
    conv1d: Vec<f32>,
}

/// Zustand einer Schicht
enum LayerState {
    /// KV-Cache; Qwen4 dazu rohe Indexer-Schluessel je Position (`ik`) und gepoolte je Block (`pk`)
    Full {
        k: Vec<f32>,
        v: Vec<f32>,
        ik: Vec<f32>,
        pk: Vec<f32>,
    },
    Linear {
        conv: Vec<f32>,
        ssm: Vec<f32>,
    },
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
    /// Qwen4: alle Token der Sequenz (N-Gramm-Hash) und Verlauf der PLE-Conv (aelteste zuerst)
    tokens: Vec<u32>,
    ple_hist: Vec<f32>,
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
            tokens: Vec::new(),
            ple_hist: Vec::new(),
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
            z_sigmoid: false,
            iq_norm: Vec::new(),
            ik_norm: Vec::new(),
            ple: l.ple.as_ref().map(|p| PleSmall {
                norm_key: ops::load_f32(g, &p.norm_key),
                norm_query: ops::load_f32(g, &p.norm_query),
                norm_conv: ops::load_f32(g, &p.norm_conv),
                conv1d: ops::load_f32(g, &p.conv1d),
            }),
        };
        match &l.mixer {
            Mixer::Full(a) => {
                s.q_norm = ops::load_f32(g, &a.q_norm);
                s.k_norm = ops::load_f32(g, &a.k_norm);
                if let Some(i) = &a.indexer {
                    s.iq_norm = ops::load_f32(g, &i.q_norm);
                    s.ik_norm = ops::load_f32(g, &i.k_norm);
                }
            }
            Mixer::Linear(a) => {
                s.conv1d = ops::load_f32(g, &a.conv1d);
                s.dt_bias = ops::load_f32(g, &a.dt_bias);
                s.ssm_a = ops::load_f32(g, &a.a);
                s.ssm_norm = ops::load_f32(g, &a.norm);
                s.z_sigmoid = a.z_sigmoid;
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
                    ik: Vec::new(),
                    pk: Vec::new(),
                },
                Mixer::Linear(_) => LayerState::Linear {
                    conv: vec![0.0; (ssm.conv_kernel - 1) * ssm.conv_channels()],
                    ssm: vec![0.0; ssm.n_v_heads * ssm.head_v_dim() * ssm.head_v_dim()],
                },
            })
            .collect();
        self.n_past = 0;
        self.tokens.clear();
        self.ple_hist = match &d.q4 {
            Some(q) => vec![0.0; (q.ple_conv_kernel.max(1) - 1) * q.ple_ngram * q.hc * d.n_embd],
            None => Vec::new(),
        };
    }

    /// Ein Token an Position `n_past` verarbeiten, liefert die Logits (n_vocab).
    pub fn forward(&mut self, token: u32) -> Vec<f32> {
        if self.desc.q4.is_some() {
            return self.forward_hc(token);
        }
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
                (Mixer::Full(fa), LayerState::Full { k, v, .. }) => full_attn(
                    g,
                    d,
                    fa,
                    small,
                    &xn,
                    pos,
                    k,
                    v,
                    self.threads,
                    self.variant,
                    None,
                ),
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
