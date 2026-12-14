//! Modellbeschreibung (`ModelDesc`): Hyperparameter aus den GGUF-Metadaten und je Schicht die
//! Tensor-Zuordnung. Bewusst allgemein gehalten: Schichttyp und Bausteine sind Aufzaehlungen, damit
//! spaetere Architekturen (Qwen4 mit Sparse Attention, N-Gramm-Embeddings) als weitere Varianten passen.

use crate::gguf::{Gguf, TensorInfo};
use crate::quant::GgmlType;

mod q4;
pub use q4::{HcLayer, HcMix, Indexer, PleLayer, Qwen4Desc};

/// Verweis auf einen Tensor in der eingeblendeten Datei (keine Kopie).
#[derive(Debug, Clone)]
pub struct TensorRef {
    pub name: String,
    pub ty: GgmlType,
    /// ggml-Konvention: dims[0] = Eingang (zusammenhaengend), dims[1] = Ausgaenge, dims[2] = Experte
    pub dims: Vec<u64>,
    pub offset: usize,
    pub n_bytes: usize,
}

impl TensorRef {
    fn from_info(t: &TensorInfo) -> Self {
        TensorRef {
            name: t.name.clone(),
            ty: t.ty,
            dims: t.dims.clone(),
            offset: t.offset,
            n_bytes: t.n_bytes,
        }
    }
    /// Eingangslaenge (Elemente je Zeile)
    pub fn n_in(&self) -> usize {
        self.dims[0] as usize
    }
    /// Zeilen je Matrix (bei Experten-Tensoren je Experte)
    pub fn n_out(&self) -> usize {
        self.dims.get(1).copied().unwrap_or(1) as usize
    }
    pub fn row_bytes(&self) -> usize {
        self.ty.row_bytes(self.n_in())
    }
    /// Bytes einer Experten-Matrix (dims[0] x dims[1])
    pub fn matrix_bytes(&self) -> usize {
        self.row_bytes() * self.n_out()
    }
    pub fn bytes<'a>(&self, g: &'a Gguf) -> &'a [u8] {
        &g.map[self.offset..self.offset + self.n_bytes]
    }
    /// Ausschnitt der Zeilen r0..r0+n einer 2D-Matrix (zusammengelegte Gewichte wie `attn_qkv_gate`)
    pub fn rows(&self, r0: usize, n: usize) -> TensorRef {
        let rb = self.row_bytes();
        assert!(
            self.dims.len() == 2 && r0 + n <= self.n_out(),
            "{}: Zeilen ausserhalb",
            self.name
        );
        TensorRef {
            name: format!("{}[{r0}..{}]", self.name, r0 + n),
            ty: self.ty,
            dims: vec![self.dims[0], n as u64],
            offset: self.offset + r0 * rb,
            n_bytes: n * rb,
        }
    }
}

/// Rope-Variante (wie ggml-Modus)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RopeKind {
    /// Paare (i, i + n_rot/2) – NEOX
    Neox,
    /// Verschraenktes Multi-RoPE (Qwen3-VL/3.5); bei reinem Text gleich NEOX
    IMrope,
}

#[derive(Debug, Clone)]
pub struct RopeDesc {
    pub kind: RopeKind,
    /// Anzahl gedrehter Dimensionen je Kopf
    pub n_rot: usize,
    pub freq_base: f32,
    pub freq_scale: f32,
    pub sections: [u32; 4],
}

/// Volle (Softmax-)Attention mit Gate im Q-Ausgang (Qwen3-Next/3.5)
#[derive(Debug, Clone)]
pub struct FullAttn {
    /// n_embd -> n_head * head_dim * 2, je Kopf [Query | Gate]
    pub wq: TensorRef,
    pub wk: TensorRef,
    pub wv: TensorRef,
    pub wo: TensorRef,
    pub q_norm: TensorRef,
    pub k_norm: TensorRef,
    /// Qwen4: Indexer der Sparse-Attention (QSA); fehlt er, rechnet die Schicht dicht
    pub indexer: Option<Indexer>,
}

/// Gated DeltaNet (lineare Attention)
#[derive(Debug, Clone)]
pub struct LinearAttn {
    /// n_embd -> [q | k | v]
    pub wqkv: TensorRef,
    /// z (Ausgangs-Gate), n_embd -> d_inner
    pub wgate: TensorRef,
    pub conv1d: TensorRef,
    pub dt_bias: TensorRef,
    /// bereits -exp(A_log)
    pub a: TensorRef,
    pub beta: TensorRef,
    pub alpha: TensorRef,
    pub norm: TensorRef,
    pub out: TensorRef,
    /// Ausgangs-Gate der Norm: sigmoid (Qwen4) statt silu (Qwen3.5)
    pub z_sigmoid: bool,
}

#[derive(Debug, Clone)]
pub enum Mixer {
    /// beide geboxt: die Beschreibungen sind gross und verschieden gross (Enum bleibt klein)
    Full(Box<FullAttn>),
    Linear(Box<LinearAttn>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayerKind {
    FullAttention,
    LinearAttention,
}

/// Mixture-of-Experts mit geteiltem Experten
#[derive(Debug, Clone)]
pub struct MoeFfn {
    pub router: TensorRef,
    pub gate_exps: TensorRef,
    pub up_exps: TensorRef,
    pub down_exps: TensorRef,
    pub shared_gate_inp: Option<TensorRef>,
    pub shared_gate: Option<TensorRef>,
    pub shared_up: Option<TensorRef>,
    pub shared_down: Option<TensorRef>,
}

#[derive(Debug, Clone)]
pub struct LayerDesc {
    pub index: usize,
    pub kind: LayerKind,
    /// Qwen3.5: RMSNorm vor dem Mischer; Qwen4: Norm der HC-Mischung vor dem Mischer [n_embd x hc]
    pub attn_norm: TensorRef,
    /// Qwen3.5: RMSNorm vor dem MoE; Qwen4: Norm der HC-Mischung vor dem MoE [n_embd x hc]
    pub post_attn_norm: TensorRef,
    pub mixer: Mixer,
    pub ffn: MoeFfn,
    /// Qwen4: Hyper-Connections (hc parallele Residualstroeme statt Normen)
    pub hc: Option<HcLayer>,
    /// Qwen4: N-Gramm-Einbettung (PLE) vor dieser Schicht
    pub ple: Option<PleLayer>,
}

/// MTP-Block (NextN): eigene Schicht hinter dem Hauptstapel, fuer spekulatives Dekodieren
#[derive(Debug, Clone)]
pub struct MtpDesc {
    pub layer: LayerDesc,
    pub eh_proj: TensorRef,
    pub enorm: TensorRef,
    pub hnorm: TensorRef,
    pub shared_head_norm: Option<TensorRef>,
}

#[derive(Debug, Clone)]
pub struct SsmDesc {
    pub conv_kernel: usize,
    /// Kopfdimension k/q (= v)
    pub state_size: usize,
    /// Anzahl k/q-Koepfe
    pub n_group: usize,
    /// Anzahl v-Koepfe
    pub n_v_heads: usize,
    pub inner_size: usize,
}

impl SsmDesc {
    pub fn head_v_dim(&self) -> usize {
        self.inner_size / self.n_v_heads
    }
    pub fn conv_channels(&self) -> usize {
        self.inner_size + 2 * self.n_group * self.state_size
    }
}

/// Abmessungen der vollen Attention
#[derive(Debug, Clone)]
pub struct AttnDims {
    pub n_head: usize,
    pub n_head_kv: usize,
    pub head_dim: usize,
    /// jede wievielte Schicht volle Attention hat (Rest: linear)
    pub full_attention_interval: usize,
    /// Kontextlaenge des Trainings
    pub ctx_train: usize,
}

/// Abmessungen der Mixture-of-Experts
#[derive(Debug, Clone)]
pub struct MoeDims {
    pub n_expert: usize,
    pub n_expert_used: usize,
    pub n_ff_exp: usize,
    pub n_ff_shexp: usize,
}

#[derive(Debug, Clone)]
pub struct ModelDesc {
    pub arch: String,
    pub n_embd: usize,
    /// Hauptschichten ohne MTP
    pub n_layer: usize,
    pub attn: AttnDims,
    pub n_vocab: usize,
    pub rms_eps: f32,
    pub rope: RopeDesc,
    pub ssm: SsmDesc,
    pub moe: MoeDims,
    pub tok_embd: TensorRef,
    pub output_norm: TensorRef,
    pub output: TensorRef,
    pub layers: Vec<LayerDesc>,
    pub mtp: Vec<MtpDesc>,
    /// nur bei `qwen4exp`
    pub q4: Option<Box<Qwen4Desc>>,
}

#[derive(Debug)]
pub struct ModelError(pub String);
impl std::fmt::Display for ModelError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "model: {}", self.0)
    }
}
impl std::error::Error for ModelError {}

fn need_u(g: &Gguf, key: &str) -> Result<usize, ModelError> {
    g.arch_u64(key)
        .map(|v| v as usize)
        .ok_or_else(|| ModelError(format!("Metadatum {}.{key} fehlt", g.arch())))
}

fn tref(g: &Gguf, name: &str) -> Result<TensorRef, ModelError> {
    g.tensor(name)
        .map(TensorRef::from_info)
        .ok_or_else(|| ModelError(format!("Tensor {name} fehlt")))
}

fn opt(g: &Gguf, name: &str) -> Option<TensorRef> {
    g.tensor(name).map(TensorRef::from_info)
}

impl LayerDesc {
    /// Alle Tensoren der Schicht
    fn tensors(&self) -> Vec<&TensorRef> {
        let mut v = vec![&self.attn_norm, &self.post_attn_norm];
        match &self.mixer {
            Mixer::Full(a) => {
                v.extend([&a.wq, &a.wk, &a.wv, &a.wo, &a.q_norm, &a.k_norm]);
                if let Some(i) = &a.indexer {
                    v.extend([&i.q_proj, &i.k_proj, &i.q_norm, &i.k_norm]);
                }
            }
            Mixer::Linear(a) => v.extend([
                &a.wqkv, &a.wgate, &a.conv1d, &a.dt_bias, &a.a, &a.beta, &a.alpha, &a.norm, &a.out,
            ]),
        }
        if let Some(h) = &self.hc {
            for x in [&h.attn, &h.ffn] {
                v.extend([&x.norm, &x.down, &x.up]);
                v.extend(x.inject.as_ref());
            }
        }
        if let Some(p) = &self.ple {
            v.extend([
                &p.key,
                &p.value,
                &p.norm_key,
                &p.norm_query,
                &p.norm_conv,
                &p.conv1d,
            ]);
        }
        let f = &self.ffn;
        v.extend([&f.router, &f.gate_exps, &f.up_exps, &f.down_exps]);
        v.extend(
            [
                &f.shared_gate_inp,
                &f.shared_gate,
                &f.shared_up,
                &f.shared_down,
            ]
            .into_iter()
            .flatten(),
        );
        v
    }
}

impl ModelDesc {
    /// Schichttyp-Regel (Qwen3-Next/3.5): voll, wenn (il + 1) % interval == 0, sonst linear.
    pub fn layer_kind(il: usize, interval: usize) -> LayerKind {
        if (il + 1).is_multiple_of(interval) {
            LayerKind::FullAttention
        } else {
            LayerKind::LinearAttention
        }
    }

    pub fn from_gguf(g: &Gguf) -> Result<Self, ModelError> {
        let arch = g.arch().to_string();
        let is_q4 = arch == "qwen4exp";
        if arch != "qwen35moe" && !is_q4 {
            return Err(ModelError(format!("Architektur {arch} nicht unterstuetzt")));
        }
        let block_count = need_u(g, "block_count")?;
        let n_mtp = g.arch_u64("nextn_predict_layers").unwrap_or(0) as usize;
        let n_layer = block_count - n_mtp;
        let n_embd = need_u(g, "embedding_length")?;
        let attn = Self::attn_dims(g, n_embd)?;
        let rms_eps = g
            .arch_f32("attention.layer_norm_rms_epsilon")
            .unwrap_or(1e-6);
        let rope = Self::rope_desc(g, &arch, attn.head_dim);
        let ssm = Self::ssm_desc(g)?;
        let tok_embd = tref(g, "token_embd.weight")?;
        let n_vocab = tok_embd.n_out();
        let output = opt(g, "output.weight").unwrap_or_else(|| tok_embd.clone());
        let interval = attn.full_attention_interval;
        let q4 = if is_q4 {
            Some(Box::new(Self::qwen4_desc(g)?))
        } else {
            None
        };
        let hc = q4.as_ref().map_or(0, |q| q.hc);
        let layers = Self::main_layers(g, n_layer, interval, hc)?;
        // MTP von Qwen4 (eigener HC-Kopf) ist noch nicht umgesetzt
        let mtp = if is_q4 {
            Vec::new()
        } else {
            Self::mtp_blocks(g, n_layer, block_count)?
        };
        let d = ModelDesc {
            arch,
            n_embd,
            n_layer,
            attn,
            n_vocab,
            rms_eps,
            rope,
            ssm,
            moe: Self::moe_dims(g)?,
            tok_embd,
            output_norm: match &q4 {
                Some(q) => q.head.norm.clone(),
                None => tref(g, "output_norm.weight")?,
            },
            output,
            layers,
            mtp,
            q4,
        };
        d.check_types()?;
        Ok(d)
    }

    fn ssm_desc(g: &Gguf) -> Result<SsmDesc, ModelError> {
        Ok(SsmDesc {
            conv_kernel: need_u(g, "ssm.conv_kernel")?,
            state_size: need_u(g, "ssm.state_size")?,
            n_group: need_u(g, "ssm.group_count")?,
            n_v_heads: need_u(g, "ssm.time_step_rank")?,
            inner_size: need_u(g, "ssm.inner_size")?,
        })
    }

    fn moe_dims(g: &Gguf) -> Result<MoeDims, ModelError> {
        Ok(MoeDims {
            n_expert: need_u(g, "expert_count")?,
            n_expert_used: need_u(g, "expert_used_count")?,
            n_ff_exp: need_u(g, "expert_feed_forward_length")?,
            n_ff_shexp: g.arch_u64("expert_shared_feed_forward_length").unwrap_or(0) as usize,
        })
    }

    /// Hauptschichten; Typ aus `attention.recurrent_layers` (Qwen4), sonst nach dem Abstand der vollen
    fn main_layers(
        g: &Gguf,
        n_layer: usize,
        interval: usize,
        hc: usize,
    ) -> Result<Vec<LayerDesc>, ModelError> {
        let recurrent = q4::q4_bools(g, "attention.recurrent_layers");
        (0..n_layer)
            .map(|il| {
                let kind = match recurrent.get(il) {
                    Some(false) => LayerKind::FullAttention,
                    Some(true) => LayerKind::LinearAttention,
                    None => Self::layer_kind(il, interval),
                };
                Self::layer(g, il, kind, hc)
            })
            .collect()
    }

    fn attn_dims(g: &Gguf, n_embd: usize) -> Result<AttnDims, ModelError> {
        let n_head = need_u(g, "attention.head_count")?;
        Ok(AttnDims {
            n_head,
            n_head_kv: need_u(g, "attention.head_count_kv")?,
            head_dim: g
                .arch_u64("attention.key_length")
                .map(|v| v as usize)
                .unwrap_or(n_embd / n_head),
            full_attention_interval: g.arch_u64("full_attention_interval").unwrap_or(4) as usize,
            ctx_train: g.arch_u64("context_length").unwrap_or(4096) as usize,
        })
    }

    fn rope_desc(g: &Gguf, arch: &str, head_dim: usize) -> RopeDesc {
        let mut sections = [0u32; 4];
        if let Some(a) = g
            .get(&format!("{arch}.rope.dimension_sections"))
            .and_then(|v| v.as_arr())
        {
            for (s, v) in sections.iter_mut().zip(a) {
                *s = v.as_u64().unwrap_or(0) as u32;
            }
        }
        RopeDesc {
            kind: RopeKind::IMrope,
            n_rot: g
                .arch_u64("rope.dimension_count")
                .map(|v| v as usize)
                .unwrap_or(head_dim),
            freq_base: g.arch_f32("rope.freq_base").unwrap_or(10000.0),
            freq_scale: 1.0,
            sections,
        }
    }

    fn mtp_blocks(
        g: &Gguf,
        n_layer: usize,
        block_count: usize,
    ) -> Result<Vec<MtpDesc>, ModelError> {
        let mut mtp = Vec::new();
        for il in n_layer..block_count {
            // MTP-Block hat volle Attention (Tensoren attn_q/k/v im Block)
            let layer = Self::layer(g, il, LayerKind::FullAttention, 0)?;
            let p = format!("blk.{il}.nextn.");
            mtp.push(MtpDesc {
                layer,
                eh_proj: tref(g, &format!("{p}eh_proj.weight"))?,
                enorm: tref(g, &format!("{p}enorm.weight"))?,
                hnorm: tref(g, &format!("{p}hnorm.weight"))?,
                shared_head_norm: opt(g, &format!("{p}shared_head_norm.weight")),
            });
        }
        Ok(mtp)
    }

    /// Alle Tensoren der Beschreibung in Formaten, die die Referenz dequantisieren kann
    fn check_types(&self) -> Result<(), ModelError> {
        let mut all: Vec<&TensorRef> = vec![&self.tok_embd, &self.output_norm, &self.output];
        for l in self.layers.iter().chain(self.mtp.iter().map(|m| &m.layer)) {
            all.extend(l.tensors());
        }
        for m in &self.mtp {
            all.extend([&m.eh_proj, &m.enorm, &m.hnorm]);
            all.extend(m.shared_head_norm.as_ref());
        }
        match all.iter().find(|t| !t.ty.can_dequant()) {
            Some(t) => Err(ModelError(format!(
                "Tensor {}: Format {:?} nicht unterstuetzt",
                t.name, t.ty
            ))),
            None => Ok(()),
        }
    }

    fn layer(g: &Gguf, il: usize, kind: LayerKind, hc: usize) -> Result<LayerDesc, ModelError> {
        let p = format!("blk.{il}.");
        let t = |n: &str| tref(g, &format!("{p}{n}"));
        if hc > 0 {
            return Self::layer_q4(g, il, kind, hc);
        }
        let mixer = match kind {
            LayerKind::FullAttention => Mixer::Full(Box::new(FullAttn {
                wq: t("attn_q.weight")?,
                wk: t("attn_k.weight")?,
                wv: t("attn_v.weight")?,
                wo: t("attn_output.weight")?,
                q_norm: t("attn_q_norm.weight")?,
                k_norm: t("attn_k_norm.weight")?,
                indexer: None,
            })),
            LayerKind::LinearAttention => Mixer::Linear(Box::new(LinearAttn {
                wqkv: t("attn_qkv.weight")?,
                wgate: t("attn_gate.weight")?,
                conv1d: t("ssm_conv1d.weight")?,
                dt_bias: t("ssm_dt.bias")?,
                a: t("ssm_a")?,
                beta: t("ssm_beta.weight")?,
                alpha: t("ssm_alpha.weight")?,
                norm: t("ssm_norm.weight")?,
                out: t("ssm_out.weight")?,
                z_sigmoid: false,
            })),
        };
        Ok(LayerDesc {
            index: il,
            kind,
            attn_norm: t("attn_norm.weight")?,
            post_attn_norm: t("post_attention_norm.weight")?,
            mixer,
            hc: None,
            ple: None,
            ffn: Self::moe(g, &p)?,
        })
    }

    fn moe(g: &Gguf, p: &str) -> Result<MoeFfn, ModelError> {
        let t = |n: &str| tref(g, &format!("{p}{n}"));
        let o = |n: &str| opt(g, &format!("{p}{n}"));
        Ok(MoeFfn {
            router: t("ffn_gate_inp.weight")?,
            gate_exps: t("ffn_gate_exps.weight")?,
            up_exps: t("ffn_up_exps.weight")?,
            down_exps: t("ffn_down_exps.weight")?,
            shared_gate_inp: o("ffn_gate_inp_shexp.weight"),
            shared_gate: o("ffn_gate_shexp.weight"),
            shared_up: o("ffn_up_shexp.weight"),
            shared_down: o("ffn_down_shexp.weight"),
        })
    }

    /// Kurzbeschreibung fuer `info`-Ausgaben
    pub fn summary(&self) -> String {
        let n_full = self
            .layers
            .iter()
            .filter(|l| l.kind == LayerKind::FullAttention)
            .count();
        format!(
            "arch={} n_embd={} n_layer={} (voll {} / linear {}) mtp={} n_head={} n_head_kv={} head_dim={} vocab={} \
             experts={}/{} ff_exp={} ff_shexp={} ssm(k={} groups={} v_heads={} inner={} conv={}) rope(n_rot={} base={} sections={:?}) eps={:e}",
            self.arch,
            self.n_embd,
            self.n_layer,
            n_full,
            self.n_layer - n_full,
            self.mtp.len(),
            self.attn.n_head,
            self.attn.n_head_kv,
            self.attn.head_dim,
            self.n_vocab,
            self.moe.n_expert_used,
            self.moe.n_expert,
            self.moe.n_ff_exp,
            self.moe.n_ff_shexp,
            self.ssm.state_size,
            self.ssm.n_group,
            self.ssm.n_v_heads,
            self.ssm.inner_size,
            self.ssm.conv_kernel,
            self.rope.n_rot,
            self.rope.freq_base,
            self.rope.sections,
            self.rms_eps
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layer_kind_rule() {
        let full: Vec<usize> = (0..40)
            .filter(|&il| ModelDesc::layer_kind(il, 4) == LayerKind::FullAttention)
            .collect();
        assert_eq!(full, vec![3, 7, 11, 15, 19, 23, 27, 31, 35, 39]);
    }
}
