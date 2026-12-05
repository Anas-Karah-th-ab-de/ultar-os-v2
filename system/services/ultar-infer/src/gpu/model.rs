//! Grafik-Vorwaertsrechnung qwen35moe (Agent C): ein Block von n Spalten (Token) = ein vorab aufgezeichneter
//! Befehlspuffer ueber alle 40 Schichten + Ausgabekopf + Argmax + Schrittzaehler.
//!
//! - Token-IDs liegen in `tok` (Geraetespeicher); Argmax schreibt den naechsten Token dorthin, das Embedding
//!   des naechsten Schritts liest ihn → Decode ohne Prozessor-Eingriff, auch mehrere Token je Submit.
//! - Position/KV-Laenge in `st[0]`, erzeugte Token in `out_ids` (Zaehler `st[1]`); `seq_advance` zaehlt am
//!   Ende des Schritts selbst hoch.
//! - Dichte Teile und MoE ueber die n-Spalten-Kerne von Agent B, Conv/DeltaNet/Attention innerhalb des Blocks
//!   Token fuer Token in je einem Dispatch (`kernels_seq`).

use std::collections::HashMap;
use std::time::Duration;

use crate::gguf::Gguf;
use crate::model::{LayerKind, ModelDesc};
use crate::vk::kernels_seq::{SeqKernels, ATTN_CHUNK};
use crate::vk::{
    Buffer, Ctx, EltOp, Kernels, MemKind, QAct, Recorder, VkError, VkResult, WRef, Weights,
};

/// Hoechste Spaltenzahl eines Blocks
pub const MAXN: u32 = 16;
const D: u32 = 2048;
const NH: u32 = 16;
const NKV: u32 = 2;
const HD: u32 = 256;
const QG: u32 = NH * HD * 2;
const QKV: u32 = 8192;
const ZD: u32 = 4096;
const NV: u32 = 32;
const SSM_BYTES: u64 = 32 * 128 * 128 * 4;
const CONV_BYTES: u64 = 8192 * 3 * 4;

/// Schrittzaehler-Flags (`seq_advance`)
pub const ADV_POS: u32 = 0;
pub const ADV_HIST: u32 = 1;
pub const ADV_ACC: u32 = 2;
/// kein Schrittzaehler (Position setzt der Prozessor)
pub const ADV_SKIP: u32 = 4;
/// Argmax nach `vout` statt nach `tok`
pub const ADV_VOUT: u32 = 8;
/// Conv-/DeltaNet-Zustaende je Spalte sichern (Ruecksprung bei Spekulation)
pub const ADV_SNAP: u32 = 16;
/// normierten Endzustand aller Spalten nach `hm` (Eingang des MTP-Blocks)
pub const ADV_HM: u32 = 32;
/// Spalten mit Zustandssicherung (Pruefblock der Spekulation: k+1 <= SNAPN)
pub const SNAPN: u32 = 8;

#[derive(Clone, Copy, Debug)]
pub struct Opts {
    /// 8-Bit-Aktivierungen (Integer-Skalarprodukt) fuer Q8_0/Q4_K/Q5_K
    pub q8: bool,
    /// Hoechste Kontextlaenge (KV-Cache)
    pub ctx: u32,
    /// Profil-Marken je Abschnitt (nur Befehlspuffer mit einem Schritt)
    pub profile: bool,
    /// Spekulation (MTP): Zustandssicherung je Spalte, KV-Platz fuer den MTP-Block, Puffer hm/vout
    pub snapshots: bool,
    /// KV-Cache f32 statt f16
    pub kv32: bool,
    /// MoE ebenfalls mit 8-Bit-Aktivierungen (Kerne von Agent D); setzt `q8` voraus
    pub q8moe: bool,
}

/// Was am Blockende gerechnet wird
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Out {
    /// nur Zustaende/KV (Prefill-Zwischenbloecke)
    None,
    /// Logits + Argmax der letzten Spalte → tok[0]
    Last,
    /// Logits + Argmax aller Spalten → tok[0..n]
    All,
}

/// Aufzeichnungsschluessel: Spalten, Ausgabe, Zaehler-Flags, Wiederholungen
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Key {
    pub n: u32,
    pub out: Out,
    pub adv: u32,
    pub reps: u32,
}

struct LinW {
    qkv: WRef,
    gate: WRef,
    alpha: WRef,
    beta: WRef,
    out: WRef,
    conv: WRef,
    dt: WRef,
    a: WRef,
    norm: WRef,
    slot: u64,
}

struct FullW {
    q: WRef,
    k: WRef,
    v: WRef,
    o: WRef,
    qn: WRef,
    kn: WRef,
    slot: u64,
}

enum Mix {
    Lin(LinW),
    Full(FullW),
}

pub(crate) struct LayerW {
    attn_norm: WRef,
    post_norm: WRef,
    mix: Mix,
    router: WRef,
    gate_exps: WRef,
    up_exps: WRef,
    down_exps: WRef,
    sh_gate: WRef,
    sh_up: WRef,
    sh_down: WRef,
    sh_inp: WRef,
}

/// Arbeits- und Zustandspuffer (fuer MAXN Spalten)
pub struct Bufs {
    pub x: Buffer,
    pub xn: Buffer,
    pub big: Buffer,
    pub z: Buffer,
    pub ab: Buffer,
    pub u: Buffer,
    pub o: Buffer,
    pub kk: Buffer,
    pub vv: Buffer,
    pub qr: Buffer,
    pub rl: Buffer,
    pub ids: Buffer,
    pub wts: Buffer,
    pub h: Buffer,
    pub hs: Buffer,
    pub gs: Buffer,
    pub wsh: Buffer,
    pub y: Buffer,
    pub zero: Buffer,
    pub logits: Buffer,
    pub scratch: Buffer,
    pub tok: Buffer,
    pub st: Buffer,
    pub out_ids: Buffer,
    pub acc: Buffer,
    pub qx: Buffer,
    pub qo: Buffer,
    pub conv: Buffer,
    pub ssm: Buffer,
    pub kc: Buffer,
    pub vc: Buffer,
    pub part: Buffer,
    pub rope: Buffer,
    /// Zustaende je Spalte (nur mit `snapshots`)
    pub conv_hist: Option<Buffer>,
    pub ssm_hist: Option<Buffer>,
    /// normierter Endzustand je Spalte [MAXN][2048] (ADV_HM)
    pub hm: Buffer,
    /// normierter Ausgang des MTP-Blocks [2048]
    pub hmtp: Buffer,
    /// Argmax je Spalte (ADV_VOUT)
    pub vout: Buffer,
    /// 8-Bit-Aktivierungen der MoE-Zwischenwerte (geteilter Experte / Experten)
    pub qhs: Buffer,
    pub qh: Buffer,
    /// Hilfspuffer der gruppierten MoE (Gruppen, gate·up je Experte/Spalte, Teilergebnisse)
    pub grp: Buffer,
    pub hg: Buffer,
    pub pp: Buffer,
}

pub struct GpuModel<'a> {
    pub ctx: &'a Ctx,
    pub g: &'a Gguf,
    pub k: Kernels,
    pub s: SeqKernels,
    pub(crate) layers: Vec<LayerW>,
    pub(crate) out_norm: WRef,
    pub output: WRef,
    pub emb: WRef,
    pub b: Bufs,
    pub opts: Opts,
    pub eps: f32,
    pub n_vocab: u32,
    max_chunks: u32,
    n_lin: u64,
    pub(crate) n_full: u64,
    recs: HashMap<Key, Recorder>,
    /// Profil des letzten Laufs mit Marken (ms je Abschnitt)
    pub last_profile: Vec<(&'static str, f64)>,
    /// Grafikzeit des letzten Submits (ms)
    pub last_gpu_ms: f64,
    /// Prozessor-gecachter Puffer fuer Logits (bei Bedarf angelegt)
    lrb: std::cell::RefCell<Option<Buffer>>,
}

/// Versuch: MoE gruppiert nach Experten (`ULTAR_MOEG=1`; gemessen langsamer, siehe `docs/integration/ultar-infer.md` (Prüfung, Teil C) → aus)
pub(crate) fn moe_grouped() -> bool {
    std::env::var("ULTAR_MOEG")
        .map(|v| v == "1")
        .unwrap_or(false)
}

/// Versuch (`ULTAR_MTP_H=raw`): MTP bekommt den Endzustand vor statt nach der Endnorm
pub(crate) fn mtp_h_raw() -> bool {
    std::env::var("ULTAR_MTP_H")
        .map(|v| v == "raw")
        .unwrap_or(false)
}

fn wget(g: &Gguf, w: &Weights, name: &str) -> VkResult<WRef> {
    w.get(g, name)
        .ok_or_else(|| VkError(format!("Tensor {name} fehlt")))
}

impl<'a> GpuModel<'a> {
    pub fn new(ctx: &'a Ctx, g: &'a Gguf, w: &'a Weights, opts: Opts) -> VkResult<GpuModel<'a>> {
        let desc = ModelDesc::from_gguf(g).map_err(|e| VkError(e.to_string()))?;
        if desc.n_embd != D as usize
            || desc.n_head != NH as usize
            || desc.n_head_kv != NKV as usize
            || desc.head_dim != HD as usize
        {
            return Err(VkError(
                "Abmessungen passen nicht zu qwen35moe 35B-A3B".into(),
            ));
        }
        let mut layers = Vec::new();
        let (mut n_lin, mut n_full) = (0u64, 0u64);
        for l in &desc.layers {
            let il = l.index;
            let t = |s: &str| wget(g, w, &format!("blk.{il}.{s}"));
            let mix = match l.kind {
                LayerKind::LinearAttention => {
                    n_lin += 1;
                    Mix::Lin(LinW {
                        qkv: t("attn_qkv.weight")?,
                        gate: t("attn_gate.weight")?,
                        alpha: t("ssm_alpha.weight")?,
                        beta: t("ssm_beta.weight")?,
                        out: t("ssm_out.weight")?,
                        conv: t("ssm_conv1d.weight")?,
                        dt: t("ssm_dt.bias")?,
                        a: t("ssm_a")?,
                        norm: t("ssm_norm.weight")?,
                        slot: n_lin - 1,
                    })
                }
                LayerKind::FullAttention => {
                    n_full += 1;
                    Mix::Full(FullW {
                        q: t("attn_q.weight")?,
                        k: t("attn_k.weight")?,
                        v: t("attn_v.weight")?,
                        o: t("attn_output.weight")?,
                        qn: t("attn_q_norm.weight")?,
                        kn: t("attn_k_norm.weight")?,
                        slot: n_full - 1,
                    })
                }
            };
            layers.push(LayerW {
                attn_norm: t("attn_norm.weight")?,
                post_norm: t("post_attention_norm.weight")?,
                mix,
                router: t("ffn_gate_inp.weight")?,
                gate_exps: t("ffn_gate_exps.weight")?,
                up_exps: t("ffn_up_exps.weight")?,
                down_exps: t("ffn_down_exps.weight")?,
                sh_gate: t("ffn_gate_shexp.weight")?,
                sh_up: t("ffn_up_shexp.weight")?,
                sh_down: t("ffn_down_shexp.weight")?,
                sh_inp: t("ffn_gate_inp_shexp.weight")?,
            });
        }
        let n_vocab = desc.n_vocab as u32;
        let max_chunks = opts.ctx.div_ceil(ATTN_CHUNK);
        let n = MAXN as u64;
        let dev = |len: u64| ctx.buffer(len * 4 * n, MemKind::Device);
        // KV-Plaetze: volle Schichten (+1 fuer den MTP-Block)
        let kv_slots = n_full + opts.snapshots as u64;
        let kv_bytes =
            kv_slots * opts.ctx as u64 * (NKV * HD) as u64 * if opts.kv32 { 4 } else { 2 };
        let sn = SNAPN as u64;
        let b = Bufs {
            x: dev(D as u64)?,
            xn: dev(D as u64)?,
            big: dev(QG.max(QKV) as u64)?,
            z: dev(ZD as u64)?,
            ab: dev(64)?,
            u: dev(QKV as u64)?,
            o: dev(ZD as u64)?,
            kk: dev((NKV * HD) as u64)?,
            vv: dev((NKV * HD) as u64)?,
            qr: dev((NH * HD) as u64)?,
            rl: dev(256)?,
            ids: dev(8)?,
            wts: dev(8)?,
            h: dev(8 * 512)?,
            hs: dev(512)?,
            gs: dev(1)?,
            wsh: dev(1)?,
            y: dev(D as u64)?,
            zero: dev(1)?,
            logits: dev(n_vocab as u64)?,
            scratch: ctx.buffer(
                Kernels::argmax_scratch_bytes(n_vocab, MAXN),
                MemKind::Device,
            )?,
            tok: dev(1)?,
            st: ctx.buffer(16, MemKind::Device)?,
            out_ids: ctx.buffer((opts.ctx as u64 + 64) * 4, MemKind::Device)?,
            acc: ctx.buffer(16, MemKind::Device)?,
            qx: ctx.buffer(QAct::bytes(D, MAXN), MemKind::Device)?,
            qo: ctx.buffer(QAct::bytes(ZD, MAXN), MemKind::Device)?,
            conv: ctx.buffer(n_lin * CONV_BYTES, MemKind::Device)?,
            ssm: ctx.buffer(n_lin * SSM_BYTES, MemKind::Device)?,
            kc: ctx.buffer(kv_bytes, MemKind::Device)?,
            vc: ctx.buffer(kv_bytes, MemKind::Device)?,
            part: ctx.buffer(
                SeqKernels::attn_part_bytes(NH, max_chunks, MAXN),
                MemKind::Device,
            )?,
            rope: ctx.buffer(
                opts.ctx as u64 * (desc.rope.n_rot as u64 / 2) * 8,
                MemKind::Device,
            )?,
            conv_hist: if opts.snapshots {
                Some(ctx.buffer(n_lin * CONV_BYTES * sn, MemKind::Device)?)
            } else {
                None
            },
            ssm_hist: if opts.snapshots {
                Some(ctx.buffer(n_lin * SSM_BYTES * sn, MemKind::Device)?)
            } else {
                None
            },
            hm: dev(D as u64)?,
            hmtp: ctx.buffer(D as u64 * 4, MemKind::Device)?,
            vout: dev(1)?,
            qhs: ctx.buffer(QAct::bytes(512, MAXN), MemKind::Device)?,
            qh: ctx.buffer(QAct::bytes(512, 8 * MAXN), MemKind::Device)?,
            grp: ctx.buffer(SeqKernels::moe_grouped_bytes(8, 512, D).0, MemKind::Device)?,
            hg: ctx.buffer(SeqKernels::moe_grouped_bytes(8, 512, D).1, MemKind::Device)?,
            pp: ctx.buffer(SeqKernels::moe_grouped_bytes(8, 512, D).2, MemKind::Device)?,
        };
        b.zero.write(0, &[0u32; MAXN as usize]);
        // RoPE-Tabelle wie die CPU-Referenz (f32, theta iterativ): (cos, sin) je Position und Paar
        let half = desc.rope.n_rot / 2;
        let theta_scale = desc.rope.freq_base.powf(-2.0 / desc.rope.n_rot as f32);
        let mut tab = Vec::with_capacity(opts.ctx as usize * half * 2);
        for p in 0..opts.ctx as usize {
            let mut theta = p as f32;
            for _ in 0..half {
                let t = theta * desc.rope.freq_scale;
                tab.push(t.cos());
                tab.push(t.sin());
                theta *= theta_scale;
            }
        }
        b.rope.write(0, &tab);
        let m = GpuModel {
            ctx,
            g,
            k: Kernels::new(ctx)?,
            s: {
                let mut s = SeqKernels::new(ctx)?;
                s.kv32 = opts.kv32;
                s
            },
            layers,
            out_norm: wget(g, w, "output_norm.weight")?,
            output: wget(g, w, "output.weight")?,
            emb: wget(g, w, "token_embd.weight")?,
            b,
            opts,
            eps: desc.rms_eps,
            n_vocab,
            max_chunks,
            n_lin,
            n_full,
            recs: HashMap::new(),
            last_profile: vec![],
            last_gpu_ms: 0.0,
            lrb: std::cell::RefCell::new(None),
        };
        Ok(m)
    }

    /// Gelesene Gewichtsbytes je Decode-Token (dicht + 8 Experten je Schicht + Ausgabekopf)
    pub fn bytes_per_token(&self) -> u64 {
        let mut s = self.output.n_bytes + self.emb.row_bytes;
        for l in &self.layers {
            s += l.attn_norm.n_bytes + l.post_norm.n_bytes + l.router.n_bytes;
            s += l.sh_gate.n_bytes + l.sh_up.n_bytes + l.sh_down.n_bytes + l.sh_inp.n_bytes;
            s += 8
                * (l.gate_exps.expert_stride()
                    + l.up_exps.expert_stride()
                    + l.down_exps.expert_stride());
            s += match &l.mix {
                Mix::Lin(m) => {
                    m.qkv.n_bytes
                        + m.gate.n_bytes
                        + m.alpha.n_bytes
                        + m.beta.n_bytes
                        + m.out.n_bytes
                        + m.conv.n_bytes
                }
                Mix::Full(m) => m.q.n_bytes + m.k.n_bytes + m.v.n_bytes + m.o.n_bytes,
            };
        }
        s
    }

    /// Aktuelle Position (st[0]) und Zahl erzeugter Token (st[1])
    pub fn state(&self) -> (u32, u32) {
        let v: Vec<u32> = self.b.st.read(0, 2);
        (v[0], v[1])
    }

    /// Neue Sequenz: Conv-/DeltaNet-Zustaende und Zaehler auf 0
    pub fn reset(&mut self) -> VkResult<()> {
        let mut r = self.ctx.recorder()?;
        r.begin()?;
        r.fill(&self.b.conv, 0, self.b.conv.size, 0);
        r.fill(&self.b.ssm, 0, self.b.ssm.size, 0);
        r.fill(&self.b.st, 0, self.b.st.size, 0);
        r.barrier();
        r.run()
    }
}

impl<'a> GpuModel<'a> {
    /// x (f32, Abstand = k) auf 8 Bit quantisieren, falls eingeschaltet (mit Barriere)
    pub(crate) fn quant(
        &self,
        rec: &mut Recorder,
        x: u64,
        k: u32,
        n: u32,
        base: u64,
    ) -> VkResult<Option<QAct>> {
        if !self.opts.q8 {
            return Ok(None);
        }
        let q = self.k.quantize_x(rec, x, k, k, n, base)?;
        rec.barrier();
        Ok(Some(q))
    }

    /// Matvec ueber den 8-Bit-Weg (falls quantisiert und Format vorhanden) oder f32
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn mv(
        &self,
        rec: &mut Recorder,
        w: &WRef,
        x: u64,
        xs: u32,
        q: Option<&QAct>,
        y: u64,
        ys: u32,
        n: u32,
        acc: bool,
    ) -> VkResult<()> {
        match q {
            Some(qa)
                if self.k.has_q(w.ty) && self.k.x_fits(w.ty, w.ne[0]) && qa.k as u64 == w.ne[0] =>
            {
                self.k.matvec_q(rec, w, w.rows(), qa, y, ys, acc)
            }
            _ if SeqKernels::has_f(w) => self.s.matvec_f(rec, w, w.rows(), x, xs, y, ys, n, acc),
            _ => self.k.matvec_ex(rec, w, w.rows(), x, xs, y, ys, n, acc),
        }
    }

    /// RMSNorm x → xn (f32) und bei `q8` zugleich 8-Bit-Aktivierungen nach qx (ein Dispatch, Agent D); mit Barriere
    fn norm_q(
        &self,
        rec: &mut Recorder,
        x: u64,
        w: u64,
        n: u32,
        q8: bool,
    ) -> VkResult<Option<QAct>> {
        let b = &self.b;
        let q = if q8 {
            Some(self.k.rmsnorm_q(
                rec,
                x,
                D,
                Some((w, D)),
                Some((b.xn.addr, D)),
                D,
                n,
                self.eps,
                b.qx.addr,
            )?)
        } else {
            self.k
                .rmsnorm(rec, x, D, Some((w, D)), b.xn.addr, D, D, n, self.eps)?;
            None
        };
        rec.barrier();
        Ok(q)
    }

    /// MoE-Teil mit 8-Bit-Aktivierungen (Kerne von Agent D: Experten-Dedup bei N > 1, Residuum direkt in x).
    /// Router bleibt f32 (Auswahl der Experten exakt wie im f32-Weg).
    fn rec_moe_q(&self, rec: &mut Recorder, l: &LayerW, n: u32) -> VkResult<()> {
        let (k, b) = (&self.k, &self.b);
        let qn = self
            .norm_q(rec, b.x.addr, l.post_norm.addr, n, true)?
            .ok_or_else(|| VkError("8-Bit-Norm ohne Ergebnis".into()))?;
        rec.mark("Router + geteilter Experte gate/up");
        k.router(
            rec, &l.router, b.xn.addr, D, b.rl.addr, b.ids.addr, b.wts.addr, 8, n, true,
        )?;
        k.moe_gate_up_q(rec, &l.sh_gate, &l.sh_up, &qn, b.zero.addr, 1, b.hs.addr)?;
        k.matvec_ex(rec, &l.sh_inp, 1, b.xn.addr, D, b.gs.addr, 1, n, false)?;
        rec.barrier();
        rec.mark("MoE gate+up (+ geteilter Experte down)");
        k.moe_gate_up_q(rec, &l.gate_exps, &l.up_exps, &qn, b.ids.addr, 8, b.h.addr)?;
        let qhs = k.quantize_x(rec, b.hs.addr, 512, 512, n, b.qhs.addr)?;
        rec.barrier();
        rec.mark("MoE down (+ geteilter Experte)");
        let qh = k.quantize_x(rec, b.h.addr, 512, 512, 8 * n, b.qh.addr)?;
        k.matvec_q_gated(
            rec,
            &l.sh_down,
            l.sh_down.rows(),
            &qhs,
            b.x.addr,
            D,
            b.gs.addr,
        )?;
        rec.barrier();
        rec.mark("MoE down");
        k.moe_down_q(
            rec,
            &l.down_exps,
            &qh,
            b.ids.addr,
            b.wts.addr,
            8,
            b.x.addr,
            D,
            n,
            true,
        )?;
        rec.barrier();
        Ok(())
    }

    /// Byte-Versatz der Zustandssicherung (Schicht `slot`, Spalte `c`) in conv_hist bzw. ssm_hist
    pub fn hist_off(slot: u64, c: u32, conv: bool) -> u64 {
        let b = if conv { CONV_BYTES } else { SSM_BYTES };
        (slot * SNAPN as u64 + c as u64) * b
    }

    fn hist(&self, h: &Option<Buffer>, slot: u64, snap: bool, conv: bool) -> u64 {
        match h {
            Some(h) if snap => h.addr + Self::hist_off(slot, 0, conv),
            _ => 0,
        }
    }

    /// Zeichnet eine Schicht auf; `pos` = Geraeteadresse der Position (u32), `snap` = Zustaende je Spalte sichern
    pub(crate) fn rec_layer(
        &self,
        rec: &mut Recorder,
        l: &LayerW,
        n: u32,
        pos: u64,
        snap: bool,
    ) -> VkResult<()> {
        if snap && n > SNAPN {
            return Err(VkError(format!(
                "Zustandssicherung nur fuer <= {SNAPN} Spalten"
            )));
        }
        let (k, s, b, eps) = (&self.k, &self.s, &self.b, self.eps);
        rec.mark("Normen/Elementweise");
        let qx = self.norm_q(rec, b.x.addr, l.attn_norm.addr, n, self.opts.q8)?;
        match &l.mix {
            Mix::Lin(m) => {
                rec.mark("Matvec qkv/gate/alpha/beta");
                self.mv(
                    rec,
                    &m.qkv,
                    b.xn.addr,
                    D,
                    qx.as_ref(),
                    b.big.addr,
                    QKV,
                    n,
                    false,
                )?;
                self.mv(
                    rec,
                    &m.gate,
                    b.xn.addr,
                    D,
                    qx.as_ref(),
                    b.z.addr,
                    ZD,
                    n,
                    false,
                )?;
                self.mv(
                    rec,
                    &m.alpha,
                    b.xn.addr,
                    D,
                    qx.as_ref(),
                    b.ab.addr,
                    64,
                    n,
                    false,
                )?;
                self.mv(
                    rec,
                    &m.beta,
                    b.xn.addr,
                    D,
                    qx.as_ref(),
                    b.ab.addr + 128,
                    64,
                    n,
                    false,
                )?;
                rec.barrier();
                rec.mark("DeltaNet (Conv, Schritt, Norm)");
                let hc = self.hist(&b.conv_hist, m.slot, snap, true);
                s.conv_step(
                    rec,
                    b.big.addr,
                    QKV,
                    m.conv.addr,
                    b.conv.addr + m.slot * CONV_BYTES,
                    b.u.addr,
                    QKV,
                    hc,
                    QKV,
                    n,
                )?;
                rec.barrier();
                let st = b.ssm.addr + m.slot * SSM_BYTES;
                let hs = self.hist(&b.ssm_hist, m.slot, snap, false);
                s.dn_step(
                    rec,
                    b.u.addr,
                    QKV,
                    b.ab.addr,
                    b.ab.addr + 128,
                    64,
                    m.dt.addr,
                    m.a.addr,
                    st,
                    b.o.addr,
                    ZD,
                    hs,
                    n,
                    eps,
                )?;
                rec.barrier();
                s.gated_norm(
                    rec,
                    b.o.addr,
                    ZD,
                    b.z.addr,
                    ZD,
                    m.norm.addr,
                    b.o.addr,
                    ZD,
                    NV,
                    n,
                    eps,
                )?;
                rec.barrier();
                let qo = self.quant(rec, b.o.addr, ZD, n, b.qo.addr)?;
                rec.mark("Matvec ssm_out/attn_output");
                self.mv(rec, &m.out, b.o.addr, ZD, qo.as_ref(), b.x.addr, D, n, true)?;
            }
            Mix::Full(m) => {
                rec.mark("Matvec q/k/v");
                self.mv(
                    rec,
                    &m.q,
                    b.xn.addr,
                    D,
                    qx.as_ref(),
                    b.big.addr,
                    QG,
                    n,
                    false,
                )?;
                self.mv(
                    rec,
                    &m.k,
                    b.xn.addr,
                    D,
                    qx.as_ref(),
                    b.kk.addr,
                    NKV * HD,
                    n,
                    false,
                )?;
                self.mv(
                    rec,
                    &m.v,
                    b.xn.addr,
                    D,
                    qx.as_ref(),
                    b.vv.addr,
                    NKV * HD,
                    n,
                    false,
                )?;
                rec.barrier();
                rec.mark("Attention (Norm, RoPE, KV, Softmax)");
                let kvoff = m.slot
                    * self.opts.ctx as u64
                    * (NKV * HD) as u64
                    * if self.opts.kv32 { 4 } else { 2 };
                let (kc, vc) = (b.kc.addr + kvoff, b.vc.addr + kvoff);
                s.attn_prep(
                    rec,
                    b.big.addr,
                    QG,
                    b.kk.addr,
                    b.vv.addr,
                    NKV * HD,
                    m.qn.addr,
                    m.kn.addr,
                    b.rope.addr,
                    pos,
                    b.qr.addr,
                    kc,
                    vc,
                    NH,
                    NKV,
                    64,
                    n,
                    eps,
                )?;
                rec.barrier();
                s.attn(
                    rec,
                    b.qr.addr,
                    kc,
                    vc,
                    pos,
                    b.part.addr,
                    b.big.addr,
                    QG,
                    b.o.addr,
                    ZD,
                    NH,
                    NKV,
                    self.max_chunks,
                    n,
                )?;
                rec.barrier();
                let qo = self.quant(rec, b.o.addr, ZD, n, b.qo.addr)?;
                rec.mark("Matvec ssm_out/attn_output");
                self.mv(rec, &m.o, b.o.addr, ZD, qo.as_ref(), b.x.addr, D, n, true)?;
            }
        }
        rec.barrier();
        rec.mark("Normen/Elementweise");
        if self.opts.q8moe {
            return self.rec_moe_q(rec, l, n);
        }
        k.rmsnorm(
            rec,
            b.x.addr,
            D,
            Some((l.post_norm.addr, D)),
            b.xn.addr,
            D,
            D,
            n,
            eps,
        )?;
        rec.barrier();
        rec.mark("Router + geteilter Experte gate/up");
        k.moe_gate_up(
            rec,
            &l.sh_gate,
            &l.sh_up,
            b.xn.addr,
            D,
            b.zero.addr,
            1,
            b.hs.addr,
            n,
        )?;
        k.matvec_ex(rec, &l.sh_inp, 1, b.xn.addr, D, b.gs.addr, 1, n, false)?;
        // Router: Matvec, Barriere, Top-8; sigmoid(Gate des geteilten Experten) im selben Abschnitt wie Top-8
        k.router(
            rec, &l.router, b.xn.addr, D, b.rl.addr, b.ids.addr, b.wts.addr, 8, n, true,
        )?;
        k.eltwise(
            rec,
            EltOp::Sigmoid,
            b.gs.addr,
            1,
            0,
            0,
            0,
            b.wsh.addr,
            1,
            1,
            n,
            0.0,
        )?;
        rec.barrier();
        // geteilter Experte down addiert direkt in x (parallel zu gate+up der Experten, die nur xn lesen)
        rec.mark("MoE gate+up (+ geteilter Experte down)");
        if moe_grouped() {
            // Experten je Spaltenblock nur einmal lesen (gruppiert, f32, Ergebnis je Spalte unabhaengig vom Block)
            k.moe_down(
                rec,
                &l.sh_down,
                b.hs.addr,
                b.zero.addr,
                b.wsh.addr,
                1,
                b.x.addr,
                D,
                n,
                true,
            )?;
            self.s.moe_grouped(
                rec,
                &l.gate_exps,
                &l.up_exps,
                &l.down_exps,
                b.xn.addr,
                D,
                b.ids.addr,
                b.wts.addr,
                8,
                b.x.addr,
                D,
                n,
                true,
                b.grp.addr,
                b.hg.addr,
                b.pp.addr,
            )?;
            rec.barrier();
            return Ok(());
        }
        k.moe_gate_up(
            rec,
            &l.gate_exps,
            &l.up_exps,
            b.xn.addr,
            D,
            b.ids.addr,
            8,
            b.h.addr,
            n,
        )?;
        k.moe_down(
            rec,
            &l.sh_down,
            b.hs.addr,
            b.zero.addr,
            b.wsh.addr,
            1,
            b.x.addr,
            D,
            n,
            true,
        )?;
        rec.barrier();
        rec.mark("MoE down");
        k.moe_down(
            rec,
            &l.down_exps,
            b.h.addr,
            b.ids.addr,
            b.wts.addr,
            8,
            b.x.addr,
            D,
            n,
            true,
        )?;
        rec.barrier();
        Ok(())
    }

    /// Ausgabekopf: x (nc Spalten ab `xa`) → Norm (`norm`) → `xn` → Logits (erste `rows` Zeilen) → Argmax → `dst`
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn rec_head_ex(
        &self,
        rec: &mut Recorder,
        xa: u64,
        norm: &WRef,
        out: &WRef,
        nc: u32,
        rows: u32,
        dst: u64,
    ) -> VkResult<()> {
        let (k, b) = (&self.k, &self.b);
        rec.mark("Ausgabekopf + Argmax");
        let q = if self.opts.q8 {
            Some(k.rmsnorm_q(
                rec,
                xa,
                D,
                Some((norm.addr, D)),
                Some((b.xn.addr, D)),
                D,
                nc,
                self.eps,
                b.qx.addr,
            )?)
        } else {
            k.rmsnorm(
                rec,
                xa,
                D,
                Some((norm.addr, D)),
                b.xn.addr,
                D,
                D,
                nc,
                self.eps,
            )?;
            None
        };
        rec.barrier();
        match q {
            Some(qa) if k.has_q(out.ty) && k.x_fits(out.ty, D as u64) => {
                k.matvec_q(rec, out, rows as u64, &qa, b.logits.addr, rows, false)?
            }
            _ if SeqKernels::has_f(out) => self.s.matvec_f(
                rec,
                out,
                rows as u64,
                b.xn.addr,
                D,
                b.logits.addr,
                rows,
                nc,
                false,
            )?,
            _ => k.matvec_ex(
                rec,
                out,
                rows as u64,
                b.xn.addr,
                D,
                b.logits.addr,
                rows,
                nc,
                false,
            )?,
        }
        rec.barrier();
        k.argmax(rec, b.logits.addr, rows, rows, nc, b.scratch.addr, dst)?;
        rec.barrier();
        Ok(())
    }

    /// Ausgabekopf fuer die Spalten c0..c0+nc (volles Vokabular)
    fn rec_head(&self, rec: &mut Recorder, c0: u32, nc: u32, dst: u64) -> VkResult<()> {
        let xa = self.b.x.addr + (c0 * D) as u64 * 4;
        self.rec_head_ex(rec, xa, &self.out_norm, &self.output, nc, self.n_vocab, dst)
    }

    /// Zeichnet einen Block von n Spalten auf (Embedding aus tok[0..n] bis Schrittzaehler)
    pub fn record_block(&self, rec: &mut Recorder, key: Key) -> VkResult<()> {
        let n = key.n;
        if n == 0 || n > MAXN {
            return Err(VkError(format!("Blockgroesse {n} nicht in 1..{MAXN}")));
        }
        let b = &self.b;
        rec.mark("Embedding");
        self.k.embed(rec, &self.emb, b.tok.addr, b.x.addr, D, n)?;
        rec.barrier();
        let snap = key.adv & ADV_SNAP != 0;
        for l in &self.layers {
            self.rec_layer(rec, l, n, b.st.addr, snap)?;
        }
        if key.adv & ADV_HM != 0 {
            if mtp_h_raw() {
                self.k.eltwise(
                    rec,
                    EltOp::Copy,
                    b.x.addr,
                    D,
                    0,
                    0,
                    0,
                    b.hm.addr,
                    D,
                    D,
                    n,
                    0.0,
                )?;
            } else {
                self.k.rmsnorm(
                    rec,
                    b.x.addr,
                    D,
                    Some((self.out_norm.addr, D)),
                    b.hm.addr,
                    D,
                    D,
                    n,
                    self.eps,
                )?;
            }
            rec.barrier();
        }
        let dst = if key.adv & ADV_VOUT != 0 {
            b.vout.addr
        } else {
            b.tok.addr
        };
        match key.out {
            Out::None => {}
            Out::Last => self.rec_head(rec, n - 1, 1, dst)?,
            Out::All => self.rec_head(rec, 0, n, dst)?,
        }
        if key.adv & ADV_SKIP == 0 {
            rec.mark("Schrittzaehler");
            self.s.advance(
                rec,
                b.st.addr,
                b.tok.addr,
                b.out_ids.addr,
                b.acc.addr,
                n,
                key.adv & 3,
            )?;
            rec.barrier();
        }
        Ok(())
    }

    /// MTP-Block (blk.<n_layer>): volle Attention mit eigenem KV-Platz (hinter den vollen Schichten) + MoE
    pub(crate) fn mtp_layer(&self, w: &Weights, il: usize) -> VkResult<LayerW> {
        if !self.opts.snapshots {
            return Err(VkError("MTP braucht Opts::snapshots".into()));
        }
        let g = self.g;
        let t = |s: &str| wget(g, w, &format!("blk.{il}.{s}"));
        Ok(LayerW {
            attn_norm: t("attn_norm.weight")?,
            post_norm: t("post_attention_norm.weight")?,
            mix: Mix::Full(FullW {
                q: t("attn_q.weight")?,
                k: t("attn_k.weight")?,
                v: t("attn_v.weight")?,
                o: t("attn_output.weight")?,
                qn: t("attn_q_norm.weight")?,
                kn: t("attn_k_norm.weight")?,
                slot: self.n_full,
            }),
            router: t("ffn_gate_inp.weight")?,
            gate_exps: t("ffn_gate_exps.weight")?,
            up_exps: t("ffn_up_exps.weight")?,
            down_exps: t("ffn_down_exps.weight")?,
            sh_gate: t("ffn_gate_shexp.weight")?,
            sh_up: t("ffn_up_shexp.weight")?,
            sh_down: t("ffn_down_shexp.weight")?,
            sh_inp: t("ffn_gate_inp_shexp.weight")?,
        })
    }

    /// Fuehrt einen fertig aufgezeichneten Befehlspuffer aus (Zeiten wie `run`)
    pub(crate) fn submit_wait(&mut self, rec: &mut Recorder) -> VkResult<()> {
        rec.submit()?;
        rec.wait(Duration::from_secs(20))?;
        let t = rec.times_ns()?;
        if t.len() >= 2 {
            self.last_gpu_ms = (t[t.len() - 1] - t[0]) / 1e6;
        }
        Ok(())
    }

    /// Fuehrt den (bei Bedarf aufgezeichneten) Befehlspuffer `key` einmal aus und wartet
    pub fn run(&mut self, key: Key) -> VkResult<()> {
        let mut rec = match self.recs.remove(&key) {
            Some(r) => r,
            None => {
                let mut r = self.ctx.recorder()?;
                r.profiling = self.opts.profile && key.reps == 1;
                r.begin()?;
                r.timestamp();
                for _ in 0..key.reps {
                    self.record_block(&mut r, key)?;
                }
                r.mark("Ende");
                r.timestamp();
                r.end()?;
                r
            }
        };
        rec.submit()?;
        let res = rec.wait(Duration::from_secs(20));
        if res.is_ok() {
            let t = rec.times_ns()?;
            self.last_gpu_ms = (t[t.len() - 1] - t[0]) / 1e6;
            if rec.profiling {
                self.last_profile = rec.profile()?;
            }
        }
        self.recs.insert(key, rec);
        res
    }

    /// Prompt in Bloecken zu hoechstens `bs` Spalten; letzter Block liefert Logits und tok[0] = naechster Token
    pub fn prefill(&mut self, ids: &[u32], bs: u32) -> VkResult<u32> {
        let (pos, _) = self.state();
        if pos as usize + ids.len() > self.opts.ctx as usize {
            return Err(VkError("Kontext zu lang".into()));
        }
        let bs = bs.clamp(1, MAXN) as usize;
        let nb = ids.len().div_ceil(bs);
        for (i, ch) in ids.chunks(bs).enumerate() {
            self.b.tok.write(0, ch);
            let out = if i + 1 == nb { Out::Last } else { Out::None };
            self.run(Key {
                n: ch.len() as u32,
                out,
                adv: ADV_POS,
                reps: 1,
            })?;
        }
        Ok(self.b.tok.read::<u32>(0, 1)[0])
    }

    /// `n` Decode-Schritte ab tok[0] (greedy), `reps` Schritte je Submit. Rueckgabe: erzeugte Token
    /// (jeweils das Argmax nach jedem Schritt). `stop` beendet nach einem Submit, wenn ein Token passt.
    pub fn decode(&mut self, n: u32, reps: u32, stop: &dyn Fn(u32) -> bool) -> VkResult<Vec<u32>> {
        let (pos, _) = self.state();
        if (pos + n) as usize > self.opts.ctx as usize {
            return Err(VkError("Kontext zu lang".into()));
        }
        self.b.st.write(4, &[0u32]);
        let reps = reps.max(1);
        let mut done = 0;
        while done < n {
            let r = reps.min(n - done);
            self.run(Key {
                n: 1,
                out: Out::Last,
                adv: ADV_HIST,
                reps: r,
            })?;
            done += r;
            let got: Vec<u32> = self.b.out_ids.read(((done - r) * 4) as usize, r as usize);
            if got.iter().any(|&t| stop(t)) {
                break;
            }
        }
        let (_, cnt) = self.state();
        Ok(self.b.out_ids.read(0, cnt as usize))
    }

    /// Ein Token einspeisen (Lehrerzwang) und die Logits danach lesen
    pub fn step_logits(&mut self, tok: u32) -> VkResult<Vec<f32>> {
        self.b.tok.write(0, &[tok]);
        self.run(Key {
            n: 1,
            out: Out::Last,
            adv: ADV_POS,
            reps: 1,
        })?;
        self.logits(0)
    }

    /// Logits der Spalte c des letzten Ausgabekopfs
    /// (Kopie in einen Prozessor-gecachten Puffer: direktes Lesen des Geraetespeichers ist sehr langsam)
    pub fn logits(&self, c: u32) -> VkResult<Vec<f32>> {
        let bytes = self.n_vocab as u64 * 4;
        if self.lrb.borrow().is_none() {
            *self.lrb.borrow_mut() = Some(self.ctx.buffer(bytes, MemKind::Readback)?);
        }
        let lrb = self.lrb.borrow();
        let dst = lrb
            .as_ref()
            .ok_or_else(|| VkError("Logit-Puffer fehlt".into()))?;
        let mut r = self.ctx.recorder()?;
        r.begin()?;
        let reg = [ash::vk::BufferCopy {
            src_offset: c as u64 * bytes,
            dst_offset: 0,
            size: bytes,
        }];
        unsafe {
            self.ctx
                .dev
                .device
                .cmd_copy_buffer(r.cb, self.b.logits.buf, dst.buf, &reg)
        };
        r.run()?;
        Ok(dst.read(0, self.n_vocab as usize))
    }

    pub fn n_layers(&self) -> (u64, u64) {
        (self.n_lin, self.n_full)
    }
}
