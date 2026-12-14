//! Modellbeschreibung von Qwen4 (`qwen4exp`): Hyper-Connections, N-Gramm-Einbettung (PLE), Indexer der
//! Sparse-Attention, zusammengelegte Gewichte als Zeilenausschnitte.

use super::{
    need_u, opt, tref, FullAttn, LayerDesc, LayerKind, LinearAttn, Mixer, ModelDesc, ModelError,
    TensorRef,
};
use crate::gguf::Gguf;

/// Ein Mischer der Hyper-Connections (Qwen4): Norm je Strom (Gewicht [n_embd x hc], 1 + w gefaltet),
/// down (hc*n_embd -> Rang), Einspeisung (hc*n_embd -> hc), up (Rang -> hc*n_embd)
#[derive(Debug, Clone)]
pub struct HcMix {
    pub norm: TensorRef,
    pub down: TensorRef,
    pub inject: Option<TensorRef>,
    pub up: TensorRef,
}

#[derive(Debug, Clone)]
pub struct HcLayer {
    pub attn: HcMix,
    pub ffn: HcMix,
}

/// N-Gramm-Einbettung (PLE) einer Schicht (Qwen4)
#[derive(Debug, Clone)]
pub struct PleLayer {
    /// Einbettung -> hc*n_embd
    pub key: TensorRef,
    /// Einbettung -> n_embd
    pub value: TensorRef,
    pub norm_key: TensorRef,
    pub norm_query: TensorRef,
    pub norm_conv: TensorRef,
    /// [Kern x hc*n_embd], kausal, Abstand = N-Gramm-Laenge
    pub conv1d: TensorRef,
}

/// Modellweite Teile von Qwen4 (`qwen4exp`)
#[derive(Debug, Clone)]
pub struct Qwen4Desc {
    /// Anzahl Residualstroeme
    pub hc: usize,
    /// Mischer vor dem Ausgang (ersetzt die Ausgangsnorm)
    pub head: HcMix,
    /// N-Gramm-Tabelle [head_dim x Zeilen]
    pub ple_table: Option<TensorRef>,
    pub ple_ngram: usize,
    pub ple_heads_per_ngram: usize,
    pub ple_conv_kernel: usize,
    pub ple_eos: u32,
    pub ple_multipliers: Vec<u64>,
    pub ple_offsets: Vec<u64>,
    pub ple_vocab: Vec<u64>,
    /// Indexer: Koepfe, Kopfdimension, Budget (Positionen), Blockgroesse
    pub idx_heads: usize,
    pub idx_dim: usize,
    pub idx_top_k: usize,
    pub kpool: usize,
}

/// Indexer der Sparse-Attention von Qwen4 (QSA): bewertet Bloecke von `kpool` Positionen
#[derive(Debug, Clone)]
pub struct Indexer {
    /// n_embd -> idx_heads * idx_dim
    pub q_proj: TensorRef,
    /// n_embd -> idx_dim (roher Schluessel je Position)
    pub k_proj: TensorRef,
    pub q_norm: TensorRef,
    pub k_norm: TensorRef,
}

impl ModelDesc {
    /// Schicht von Qwen4: HC-Mischer statt Normen, zusammengelegte Gewichte, Indexer, PLE
    pub(crate) fn layer_q4(
        g: &Gguf,
        il: usize,
        kind: LayerKind,
        hc: usize,
    ) -> Result<LayerDesc, ModelError> {
        let p = format!("blk.{il}.");
        let t = |n: &str| tref(g, &format!("{p}{n}"));
        let mixer = Self::mixer_q4(g, &p, kind)?;
        let hcl = HcLayer {
            attn: Self::hc_mix(g, &format!("{p}hc_attn"), hc)?,
            ffn: Self::hc_mix(g, &format!("{p}hc_ffn"), hc)?,
        };
        let ple = match opt(g, &format!("{p}ple_key.weight")) {
            Some(key) => Some(PleLayer {
                key,
                value: t("ple_value.weight")?,
                norm_key: t("ple_norm_key.weight")?,
                norm_query: t("ple_norm_query.weight")?,
                norm_conv: t("ple_norm_conv.weight")?,
                conv1d: t("ple_conv1d.weight")?,
            }),
            None => None,
        };
        Ok(LayerDesc {
            index: il,
            kind,
            attn_norm: hcl.attn.norm.clone(),
            post_attn_norm: hcl.ffn.norm.clone(),
            mixer,
            ffn: Self::moe(g, &p)?,
            hc: Some(hcl),
            ple,
        })
    }

    /// HC-Mischer `<pre>_norm/_up` und `_down_inject` (zusammengelegt) oder `_down` + `_inject`
    pub(crate) fn hc_mix(g: &Gguf, pre: &str, hc: usize) -> Result<HcMix, ModelError> {
        let t = |n: &str| tref(g, &format!("{pre}{n}"));
        let (down, inject) = match opt(g, &format!("{pre}_down_inject.weight")) {
            Some(di) => {
                let lr = di.n_out() - hc;
                (di.rows(0, lr), Some(di.rows(lr, hc)))
            }
            None => (t("_down.weight")?, opt(g, &format!("{pre}_inject.weight"))),
        };
        Ok(HcMix {
            norm: t("_norm.weight")?,
            down,
            inject,
            up: t("_up.weight")?,
        })
    }

    pub(super) fn qwen4_desc(g: &Gguf) -> Result<Qwen4Desc, ModelError> {
        let hc = need_u(g, "hyper_connection.count")?;
        let arr = |k: &str| q4_u64s(g, k);
        let kpool = arr("attention.compress_ratios")
            .into_iter()
            .find(|&r| r > 0)
            .unwrap_or(0) as usize;
        Ok(Qwen4Desc {
            hc,
            head: Self::hc_mix(g, "output_hc", hc)?,
            ple_table: opt(g, "per_layer_token_embd.weight"),
            ple_ngram: g.arch_u64("ple.ngram_size").unwrap_or(0) as usize,
            ple_heads_per_ngram: g.arch_u64("ple.heads_per_ngram").unwrap_or(0) as usize,
            ple_conv_kernel: g.arch_u64("ple.conv_kernel").unwrap_or(0) as usize,
            ple_eos: g.arch_u64("ple.eos_token_id").unwrap_or(0) as u32,
            ple_multipliers: arr("ple.layer_multipliers"),
            ple_offsets: arr("ple.head_offsets"),
            ple_vocab: arr("ple.head_vocab_sizes"),
            idx_heads: g.arch_u64("attention.indexer.head_count").unwrap_or(0) as usize,
            idx_dim: g.arch_u64("attention.indexer.key_length").unwrap_or(0) as usize,
            idx_top_k: g.arch_u64("attention.indexer.top_k").unwrap_or(0) as usize,
            kpool,
        })
    }

    /// Mischer einer Schicht von Qwen4 (zusammengelegte Gewichte als Zeilenausschnitte)
    fn mixer_q4(g: &Gguf, p: &str, kind: LayerKind) -> Result<Mixer, ModelError> {
        let t = |n: &str| tref(g, &format!("{p}{n}"));
        Ok(match kind {
            LayerKind::FullAttention => Mixer::Full(Box::new(FullAttn {
                wq: t("attn_q.weight")?,
                wk: t("attn_k.weight")?,
                wv: t("attn_v.weight")?,
                wo: t("attn_output.weight")?,
                q_norm: t("attn_q_norm.weight")?,
                k_norm: t("attn_k_norm.weight")?,
                indexer: match opt(g, &format!("{p}indexer.q_proj.weight")) {
                    Some(q_proj) => Some(Indexer {
                        q_proj,
                        k_proj: t("indexer.k_proj.weight")?,
                        q_norm: t("indexer.q_norm.weight")?,
                        k_norm: t("indexer.k_norm.weight")?,
                    }),
                    None => None,
                },
            })),
            LayerKind::LinearAttention => {
                // [q | k | v | z] und [beta | alpha] liegen je in einer Matrix
                let out = t("ssm_out.weight")?;
                let qz = t("attn_qkv_gate.weight")?;
                let nz = out.n_in();
                let nq = qz.n_out() - nz;
                let ba = t("ssm_beta_alpha.weight")?;
                let nv = ba.n_out() / 2;
                Mixer::Linear(Box::new(LinearAttn {
                    wqkv: qz.rows(0, nq),
                    wgate: qz.rows(nq, nz),
                    conv1d: t("ssm_conv1d.weight")?,
                    dt_bias: t("ssm_dt.bias")?,
                    a: t("ssm_a")?,
                    beta: ba.rows(0, nv),
                    alpha: ba.rows(nv, nv),
                    norm: t("ssm_norm.weight")?,
                    out,
                    z_sigmoid: true,
                }))
            }
        })
    }
}

/// Feld `<arch>.<key>` als Liste von Ganzzahlen (leer, wenn es fehlt)
pub(super) fn q4_u64s(g: &Gguf, key: &str) -> Vec<u64> {
    g.get(&format!("{}.{}", g.arch(), key))
        .and_then(|v| v.as_arr())
        .map(|a| a.iter().map(|v| v.as_u64().unwrap_or(0)).collect())
        .unwrap_or_default()
}

/// Feld `<arch>.<key>` als Liste von Wahrheitswerten (leer, wenn es fehlt)
pub(super) fn q4_bools(g: &Gguf, key: &str) -> Vec<bool> {
    q4_u64s(g, key).into_iter().map(|v| v != 0).collect()
}
