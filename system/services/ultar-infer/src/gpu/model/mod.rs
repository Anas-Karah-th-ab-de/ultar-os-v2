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
use crate::model::ModelDesc;
use crate::vk::kernels_seq::{SeqKernels, ATTN_CHUNK};

mod bufs;
mod head;
mod kopf;
mod layer;
mod moe;
mod q4;
mod wide;

use crate::vk::{
    Buffer, CopyRegion, Ctx, Kernels, MemKind, Recorder, VkError, VkResult, WRef, Weights,
};
use bufs::Sizes;
pub use bufs::{ActBufs, Bufs, IoBufs, MoeBufs, StateBufs};
pub use kopf::{Kopf, VOLL};
pub(crate) use layer::LayerW;
use layer::{load_layers, Mix};
pub(crate) use q4::Q4Mtp;
pub use wide::WIDE;

/// Hoechste Spaltenzahl eines Blocks mit den Kernen je Spalte (Prompt-Bloecke koennen breiter sein: `wide.rs`)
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

/// Schichtzahlen und Groesse der Attention-Teilergebnisse
#[derive(Clone, Copy, Debug)]
pub(crate) struct Shape {
    pub(crate) n_lin: u64,
    pub(crate) n_full: u64,
    pub(crate) max_chunks: u32,
    /// Spalten, fuer die die Arbeitspuffer reichen: `WIDE` oder `MAXN`
    pub(crate) cols: u32,
}

/// So lange darf ein Befehlspuffer hoechstens rechnen. Rechnet der Prozessor statt einer Grafikeinheit (llvmpipe, nur
/// fuer Tests), braucht ein Block neben anderen Bauten auch einmal eine Minute.
fn patience(ctx: &Ctx) -> Duration {
    let software = ctx.info().name.starts_with("llvmpipe");
    Duration::from_secs(if software { 900 } else { 20 })
}

/// Aufgezeichnete Befehlspuffer und Logit-Rueckgabepuffer (bei Bedarf angelegt)
#[derive(Default)]
struct Cache {
    recs: HashMap<Key, Recorder>,
    /// breite Bloecke: je Teil der Schichten ein Befehlspuffer
    wide: HashMap<(Key, usize), Recorder>,
    /// Prozessor-gecachter Puffer fuer Logits
    lrb: std::cell::RefCell<Option<Buffer>>,
}

/// Embedding und Endnorm (bei Qwen4 dazu dessen Ein- und Ausgangsteile)
pub struct Io {
    pub emb: WRef,
    pub(crate) out_norm: WRef,
    /// Qwen4: Hyper-Connections, N-Gramm-Einbettung, Sparse-Attention
    pub(crate) q4: Option<q4::Q4Gpu>,
    /// zweistufiger Ausgabekopf fuer den Pruefblock der Spekulation
    kopf: Option<Kopf>,
}

pub struct GpuModel<'a> {
    pub ctx: &'a Ctx,
    pub g: &'a Gguf,
    pub k: Kernels,
    pub s: SeqKernels,
    pub(crate) layers: Vec<LayerW>,
    pub io: Io,
    pub output: WRef,
    pub b: Bufs,
    pub opts: Opts,
    pub eps: f32,
    pub n_vocab: u32,
    pub(crate) shape: Shape,
    cache: Cache,
    /// Profil des letzten Laufs mit Marken (ms je Abschnitt)
    pub last_profile: Vec<(&'static str, f64)>,
    /// Grafikzeit des letzten Submits (ms)
    pub last_gpu_ms: f64,
}

/// Versuch: MoE gruppiert nach Experten (`ULTAR_MOEG=1`; gemessen langsamer, siehe `docs/archiv/integration/ultar-infer.md` (Prüfung, Teil C) → aus)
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
            || desc.attn.n_head != NH as usize
            || desc.attn.n_head_kv != NKV as usize
            || desc.attn.head_dim != HD as usize
        {
            return Err(VkError(
                "Abmessungen passen nicht zu qwen35moe 35B-A3B".into(),
            ));
        }
        let (layers, n_lin, n_full) = if desc.q4.is_some() {
            q4::load_layers(w, &desc)?
        } else {
            load_layers(g, w, &desc)?
        };
        let n_vocab = desc.n_vocab as u32;
        let shape = Shape {
            n_lin,
            n_full,
            max_chunks: opts.ctx.div_ceil(ATTN_CHUNK),
            cols: wide::cols(&layers, &opts),
        };
        let sizes = Sizes {
            n_lin,
            n_full,
            n_vocab,
            max_chunks: shape.max_chunks,
            n_rot: desc.rope.n_rot as u64,
            cols: shape.cols,
            streams: desc.q4.as_ref().map_or(1, |q| q.hc as u32),
        };
        let b = Bufs::new(ctx, &opts, &sizes)?;
        b.mem.rope.write(0, &rope_table(&desc, opts.ctx))?;
        let output = wget(g, w, "output.weight")?;
        let mut s = SeqKernels::new(ctx)?;
        s.kv32 = opts.kv32;
        Ok(GpuModel {
            ctx,
            g,
            k: Kernels::new(ctx)?,
            s,
            layers,
            io: Io {
                out_norm: q4::wr(w, &desc.output_norm)?,
                emb: wget(g, w, "token_embd.weight")?,
                q4: q4::Q4Gpu::for_model(ctx, g, w, &desc, &opts, shape.cols)?,
                kopf: Kopf::for_model(ctx, g, &output, &desc, &opts)?,
            },
            output,
            b,
            opts,
            eps: desc.rms_eps,
            n_vocab,
            shape,
            cache: Cache::default(),
            last_profile: vec![],
            last_gpu_ms: 0.0,
        })
    }

    /// Gelesene Gewichtsbytes je Decode-Token (dicht + 8 Experten je Schicht + Ausgabekopf)
    pub fn bytes_per_token(&self) -> u64 {
        let mut s = self.output.n_bytes + self.io.emb.row_bytes;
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
    pub fn state(&self) -> VkResult<(u32, u32)> {
        let v: Vec<u32> = self.b.io.st.read(0, 2)?;
        Ok((v[0], v[1]))
    }

    /// Neue Sequenz: Conv-/DeltaNet-Zustaende und Zaehler auf 0
    pub fn reset(&mut self) -> VkResult<()> {
        let mut r = self.ctx.recorder()?;
        r.begin()?;
        r.fill(&self.b.mem.conv, 0, self.b.mem.conv.size, 0);
        r.fill(&self.b.mem.ssm, 0, self.b.mem.ssm.size, 0);
        r.fill(&self.b.io.st, 0, self.b.io.st.size, 0);
        if let Some(q) = &self.io.q4 {
            r.fill(&q.ple.st, 0, q.ple.st.size, 0);
        }
        r.barrier();
        r.run()
    }
}

impl<'a> GpuModel<'a> {
    /// Fuehrt einen fertig aufgezeichneten Befehlspuffer aus (Zeiten wie `run`)
    pub(crate) fn submit_wait(&mut self, rec: &mut Recorder) -> VkResult<()> {
        rec.submit()?;
        rec.wait(patience(self.ctx))?;
        let t = rec.times_ns()?;
        if t.len() >= 2 {
            self.last_gpu_ms = (t[t.len() - 1] - t[0]) / 1e6;
        }
        Ok(())
    }

    /// Fuehrt den (bei Bedarf aufgezeichneten) Befehlspuffer `key` einmal aus und wartet
    pub fn run(&mut self, key: Key) -> VkResult<()> {
        if key.n > MAXN && self.shape.cols > MAXN {
            return self.run_wide(key);
        }
        let mut rec = match self.cache.recs.remove(&key) {
            Some(r) => r,
            None => {
                let mut r = self.ctx.recorder()?;
                r.profiling = self.opts.profile && key.reps == 1;
                // nur fuer Messungen: Barrieren weglassen (Ergebnisse dann falsch), Dispatches zaehlen
                r.no_barriers = std::env::var("ULTAR_NOBARRIER").is_ok();
                r.begin()?;
                r.timestamp();
                for _ in 0..key.reps {
                    self.record_block(&mut r, key)?;
                }
                r.mark("Ende");
                r.timestamp();
                r.end()?;
                if std::env::var("ULTAR_ZAEHL").is_ok() {
                    eprintln!(
                        "Aufzeichnung n={} reps={}: {} Dispatches",
                        key.n, key.reps, r.n_dispatch
                    );
                }
                r
            }
        };
        rec.submit()?;
        let res = rec.wait(patience(self.ctx));
        if res.is_ok() {
            let t = rec.times_ns()?;
            self.last_gpu_ms = (t[t.len() - 1] - t[0]) / 1e6;
            if rec.profiling {
                self.last_profile = rec.profile()?;
            }
        }
        self.cache.recs.insert(key, rec);
        res
    }

    /// Prompt in Bloecken zu hoechstens `bs` Spalten; letzter Block liefert Logits und tok[0] = naechster Token
    pub fn prefill(&mut self, ids: &[u32], bs: u32) -> VkResult<u32> {
        let (pos, _) = self.state()?;
        if pos as usize + ids.len() > self.opts.ctx as usize {
            return Err(VkError("Kontext zu lang".into()));
        }
        let blocks = self.blocks(ids, bs);
        for (i, ch) in blocks.iter().enumerate() {
            let last = i + 1 == blocks.len();
            self.b.io.tok.write(0, ch)?;
            self.run(Key {
                n: ch.len() as u32,
                out: if last { Out::Last } else { Out::None },
                adv: ADV_POS,
                reps: 1,
            })?;
        }
        Ok(self.b.io.tok.read::<u32>(0, 1)?[0])
    }

    /// `n` Decode-Schritte ab tok[0] (greedy), `reps` Schritte je Submit. Rueckgabe: erzeugte Token
    /// (jeweils das Argmax nach jedem Schritt). `stop` beendet nach einem Submit, wenn ein Token passt.
    pub fn decode(&mut self, n: u32, reps: u32, stop: &dyn Fn(u32) -> bool) -> VkResult<Vec<u32>> {
        let (pos, _) = self.state()?;
        if (pos + n) as usize > self.opts.ctx as usize {
            return Err(VkError("Kontext zu lang".into()));
        }
        self.b.io.st.write(4, &[0u32])?;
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
            let got: Vec<u32> = self
                .b
                .io
                .out_ids
                .read(((done - r) * 4) as usize, r as usize)?;
            if got.iter().any(|&t| stop(t)) {
                break;
            }
        }
        let (_, cnt) = self.state()?;
        self.b.io.out_ids.read(0, cnt as usize)
    }

    /// Ein Token einspeisen (Lehrerzwang) und die Logits danach lesen
    pub fn step_logits(&mut self, tok: u32) -> VkResult<Vec<f32>> {
        self.b.io.tok.write(0, &[tok])?;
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
        if self.cache.lrb.borrow().is_none() {
            *self.cache.lrb.borrow_mut() = Some(self.ctx.buffer(bytes, MemKind::Readback)?);
        }
        let lrb = self.cache.lrb.borrow();
        let dst = lrb
            .as_ref()
            .ok_or_else(|| VkError("Logit-Puffer fehlt".into()))?;
        let mut r = self.ctx.recorder()?;
        r.begin()?;
        let reg = [CopyRegion {
            src_offset: c as u64 * bytes,
            dst_offset: 0,
            size: bytes,
        }];
        r.copy(&self.b.io.logits, dst, &reg)?;
        r.run()?;
        dst.read(0, self.n_vocab as usize)
    }

    pub fn n_layers(&self) -> (u64, u64) {
        (self.shape.n_lin, self.shape.n_full)
    }
}

/// RoPE-Tabelle wie die CPU-Referenz (f32, theta iterativ): (cos, sin) je Position und Paar
fn rope_table(desc: &ModelDesc, ctx: u32) -> Vec<f32> {
    let half = desc.rope.n_rot / 2;
    let theta_scale = desc.rope.freq_base.powf(-2.0 / desc.rope.n_rot as f32);
    let mut tab = Vec::with_capacity(ctx as usize * half * 2);
    for p in 0..ctx as usize {
        let mut theta = p as f32;
        for _ in 0..half {
            let t = theta * desc.rope.freq_scale;
            tab.push(t.cos());
            tab.push(t.sin());
            theta *= theta_scale;
        }
    }
    tab
}
