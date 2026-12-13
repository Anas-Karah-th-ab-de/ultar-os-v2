//! Speech to text on the NPU: whisper as three networks compiled ahead of time
//! (`tools/npu/whisper.py`), run through `ultar-hal-npu` – no OpenVINO and no server process
//! on the device. Per 30 s window: the encoder reads the log-mel spectrogram, the `kv` network
//! turns its state into the keys and values of the cross attention, then the decoder runs one
//! token per step (greedy, as `whisper-server` with temperature 0) with its own keys and values
//! kept in the decoder's input buffers. The networks stay loaded while the service is used and
//! are dropped when idle, like the server. Nothing of what was said is logged.

use crate::engine::{EngineError, Transcriber};
use crate::logmel::{to_16k, LogMel, SAMPLES};
use crate::models::{KNOWN, NPU_FILES, PREFERRED};
use crate::npu_tokens::{looping, read_vocab, Meta};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use ultar_hal_npu::{Net, Npu};

/// The networks are dropped after this long without a request.
pub const IDLE_DROP: Duration = Duration::from_secs(120);
/// At most this many text tokens per 30 s window.
const MAX_TOKENS: usize = 224;
/// Frames of the encoder's state (30 s).
const ENC_T: usize = 1_500;
/// The additive mask of a slot that may not be seen.
const BLOCKED: f32 = -65_504.0;

fn fail(what: &str) -> impl Fn(ultar_hal_npu::NpuError) -> EngineError + '_ {
    move |e| EngineError::Failed(format!("npu {what}: {e}"))
}

/// Where the time of the last request went (the first window): encoder and cross keys/values,
/// decoder steps and their time.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Times {
    /// Log-mel, encoder and cross keys/values.
    pub encode: Duration,
    /// Decoder steps (4 for the prompt, then one per token).
    pub steps: u32,
    /// All decoder steps with the choice of the next token.
    pub decode: Duration,
}

struct Loaded {
    times: Times,
    name: String,
    meta: Meta,
    vocab: Vec<Vec<u8>>,
    logmel: LogMel,
    enc: Net,
    kv: Net,
    dec: Net,
    last_used: Instant,
}

/// Indices of the decoder's arguments. The blob keeps the node names of the original model,
/// so they are counted in the order `tools/npu/whisper.py` fixes: inputs `input_ids`, per
/// layer `pk`/`pv`, per layer `ck`/`cv`, `mask`, `pos`; outputs `logits`, per layer `nk`/`nv`.
struct DecArgs {
    ids: usize,
    pos: usize,
    mask: usize,
    logits: usize,
    /// first `ck` input (layer `l`: `cross + 2 l`, its `cv` one after)
    cross: usize,
    /// bytes per key/value number (2: f16)
    value_bytes: usize,
    /// per layer: (input pk, input pv, output nk, output nv)
    own: Vec<(usize, usize, usize, usize)>,
}

impl Loaded {
    fn load(npu: &Arc<Npu>, dir: &Path, name: &str) -> Result<Loaded, EngineError> {
        let file = |suffix: &str| dir.join(format!("whisper-{name}{suffix}"));
        let read = |p: PathBuf| {
            ultar_hal_npu::read_blob(&p).map_err(|e| EngineError::Failed(format!("npu read: {e}")))
        };
        let meta: Meta = serde_json::from_slice(&read(file(".json"))?)
            .map_err(|_| EngineError::Failed("npu meta".into()))?;
        let vocab = read_vocab(&read(file("-vocab.json"))?)?;
        let net = |s: &str| -> Result<Net, EngineError> {
            Net::load(npu, &read(file(&format!("-{s}.blob")))?).map_err(fail("load"))
        };
        Ok(Loaded {
            name: name.to_owned(),
            logmel: LogMel::new(meta.mel),
            meta,
            vocab,
            enc: net("enc")?,
            kv: net("kv")?,
            dec: net("dec")?,
            last_used: Instant::now(),
            times: Times::default(),
        })
    }

    fn dec_args(&self) -> Result<DecArgs, EngineError> {
        let m = &self.meta;
        let l = m.layers;
        let ins: Vec<_> = self.dec.args().filter(|a| !a.output).collect();
        let outs = self.dec.args().filter(|a| a.output).count();
        let own = [1, m.heads, m.slots, m.head_dim];
        let cross = [1, m.heads, ENC_T, m.head_dim];
        let fits = ins.len() == 3 + 4 * l
            && outs == 1 + 2 * l
            && (1..1 + 2 * l).all(|i| ins[i].dims == own)
            && (1 + 2 * l..1 + 4 * l).all(|i| ins[i].dims == cross)
            && ins[1 + 4 * l].len() == m.slots + 1;
        if !fits {
            return Err(EngineError::Failed(
                "npu: decoder does not fit its meta".into(),
            ));
        }
        Ok(DecArgs {
            value_bytes: ins[1].precision.bytes(),
            ids: 0,
            pos: 2 + 4 * l,
            mask: 1 + 4 * l,
            logits: 0,
            cross: 1 + 2 * l,
            own: (0..l)
                .map(|i| (1 + 2 * i, 2 + 2 * i, 1 + 2 * i, 2 + 2 * i))
                .collect(),
        })
    }

    /// Encoder and cross keys/values of one window; the cross ones land in the decoder.
    fn encode(&mut self, a: &DecArgs, window: &[f32]) -> Result<(), EngineError> {
        let spec = self.logmel.compute(window);
        self.enc.input(0, &spec).map_err(fail("enc in"))?;
        self.enc.run().map_err(fail("enc"))?;
        let state = self.enc.output_bytes(0).map_err(fail("enc out"))?;
        self.kv
            .input_bytes(0)
            .map_err(fail("kv in"))?
            .copy_from_slice(state);
        self.kv.run().map_err(fail("kv"))?;
        for l in 0..self.meta.layers {
            for v in [0, 1] {
                let from = 2 * l + v;
                let to = a.cross + 2 * l + v;
                let src = self.kv.output_bytes(from).map_err(fail("kv out"))?;
                self.dec
                    .input_bytes(to)
                    .map_err(fail("dec in"))?
                    .copy_from_slice(src);
            }
        }
        Ok(())
    }

    /// One decoder step for `token` at `pos`; returns the logits.
    fn step(&mut self, a: &DecArgs, token: i64, pos: usize) -> Result<Vec<f32>, EngineError> {
        let d = &mut self.dec;
        d.input_bytes(a.ids)
            .map_err(fail("ids"))?
            .copy_from_slice(&token.to_ne_bytes());
        let p = i32::try_from(pos).map_err(|_| EngineError::Failed("pos".into()))?;
        d.input_bytes(a.pos)
            .map_err(fail("pos"))?
            .copy_from_slice(&p.to_ne_bytes());
        d.run().map_err(fail("dec"))?;
        // the new token's keys and values go to slot `pos` of the own ones
        // bytes of one head's row (f16 or f32, as the blob says)
        let row = self.meta.head_dim * a.value_bytes;
        let (heads, slots) = (self.meta.heads, self.meta.slots);
        for &(pk, pv, nk, nv) in &a.own {
            for (input, output) in [(pk, nk), (pv, nv)] {
                let new = d.output_bytes(output).map_err(fail("kv new"))?.to_vec();
                let past = d.input_bytes(input).map_err(fail("kv past"))?;
                for h in 0..heads {
                    let at = (h * slots + pos) * row;
                    past[at..at + row].copy_from_slice(&new[h * row..(h + 1) * row]);
                }
            }
        }
        let mask = d.input_bytes(a.mask).map_err(fail("mask"))?;
        mask[pos * 4..pos * 4 + 4].copy_from_slice(&0f32.to_ne_bytes());
        d.output(a.logits).map_err(fail("logits"))
    }

    /// Fresh own keys/values (zero) and a mask that sees only the token itself.
    fn reset(&mut self, a: &DecArgs) -> Result<(), EngineError> {
        for &(pk, pv, _, _) in &a.own {
            for i in [pk, pv] {
                self.dec.input_bytes(i).map_err(fail("reset"))?.fill(0);
            }
        }
        let mask = self.dec.input_bytes(a.mask).map_err(fail("mask"))?;
        for (i, m) in mask.chunks_exact_mut(4).enumerate() {
            let v = if i == self.meta.slots { 0.0 } else { BLOCKED };
            m.copy_from_slice(&f32::to_ne_bytes(v));
        }
        Ok(())
    }

    fn window(&mut self, samples: &[f32], language: &str) -> Result<Vec<i64>, EngineError> {
        let a = self.dec_args()?;
        let start = Instant::now();
        self.encode(&a, samples)?;
        let encoded = Instant::now();
        self.reset(&a)?;
        let m = self.meta.clone();
        let mut pos = 0;
        let mut logits = self.step(&a, m.sot, pos)?;
        pos += 1;
        let lang = match m.languages.get(language) {
            Some(&id) => id,
            // no language given: the most likely language token after <|startoftranscript|>
            None => *m
                .languages
                .values()
                .max_by(|&&x, &&y| logits[x as usize].total_cmp(&logits[y as usize]))
                .ok_or_else(|| EngineError::Failed("languages".into()))?,
        };
        for t in [lang, m.transcribe, m.no_timestamps] {
            logits = self.step(&a, t, pos)?;
            pos += 1;
        }
        let mut out = Vec::new();
        while pos < m.slots && out.len() < MAX_TOKENS {
            for &t in m.suppress.iter().chain(if out.is_empty() {
                &m.begin_suppress[..]
            } else {
                &[]
            }) {
                if let Some(l) = logits.get_mut(t as usize) {
                    *l = f32::NEG_INFINITY;
                }
            }
            // only text or the end: no special tokens
            for l in logits.iter_mut().skip(m.eot as usize + 1) {
                *l = f32::NEG_INFINITY;
            }
            let tok = (0..logits.len())
                .max_by(|&x, &y| logits[x].total_cmp(&logits[y]))
                .unwrap_or(m.eot as usize) as i64;
            if tok == m.eot {
                break;
            }
            out.push(tok);
            if let Some(keep) = looping(&out) {
                out.truncate(keep);
                break;
            }
            logits = self.step(&a, tok, pos)?;
            pos += 1;
        }
        self.times = Times {
            encode: encoded - start,
            steps: pos as u32,
            decode: encoded.elapsed(),
        };
        Ok(out)
    }

    fn text(&self, tokens: &[i64]) -> String {
        let bytes: Vec<u8> = tokens
            .iter()
            .filter(|&&t| t < self.meta.eot)
            .filter_map(|&t| self.vocab.get(t as usize))
            .flatten()
            .copied()
            .collect();
        String::from_utf8_lossy(&bytes).trim().to_owned()
    }
}

/// Whisper on the NPU, with the networks in `dir` (`whisper-<name>-{enc,kv,dec}.blob`).
pub struct NpuWhisper {
    dir: PathBuf,
    npu: OnceLock<Option<Arc<Npu>>>,
    loaded: Mutex<Option<Loaded>>,
}

impl NpuWhisper {
    /// The NPU networks of `dir`; the NPU itself is opened on first use.
    pub fn new(dir: &Path) -> Self {
        Self {
            dir: dir.to_path_buf(),
            npu: OnceLock::new(),
            loaded: Mutex::new(None),
        }
    }

    fn npu(&self) -> Option<Arc<Npu>> {
        self.npu
            .get_or_init(|| {
                if std::env::var("ULTAR_VOICED_NPU").is_ok_and(|v| v == "0") {
                    return None;
                }
                Npu::open().ok().map(Arc::new)
            })
            .clone()
    }

    fn has(&self, name: &str) -> bool {
        KNOWN.iter().any(|(k, _)| *k == name)
            && NPU_FILES
                .iter()
                .all(|s| self.dir.join(format!("whisper-{name}{s}")).is_file())
    }

    /// The model to use: the chosen one if its networks are here, else the best preferred one.
    pub fn resolve(&self, chosen: &str) -> Option<String> {
        if self.has(chosen) {
            return Some(chosen.to_owned());
        }
        PREFERRED
            .iter()
            .find(|n| self.has(n))
            .map(|n| (*n).to_owned())
    }

    /// Where the time of the last request went (`None`: nothing loaded).
    pub fn last_times(&self) -> Option<Times> {
        self.loaded.lock().ok()?.as_ref().map(|l| l.times)
    }

    /// Whether the networks are loaded now.
    pub fn is_loaded(&self) -> bool {
        self.loaded.lock().map(|l| l.is_some()).unwrap_or(false)
    }
}

impl Transcriber for NpuWhisper {
    fn installed(&self, model: &str) -> bool {
        self.resolve(model).is_some() && self.npu().is_some()
    }

    fn transcribe(
        &self,
        pcm16: &[i16],
        rate: u32,
        language: &str,
        model: &str,
    ) -> Result<String, EngineError> {
        let name = self.resolve(model).ok_or(EngineError::Missing("model"))?;
        let npu = self.npu().ok_or(EngineError::Missing("npu"))?;
        let mut slot = self
            .loaded
            .lock()
            .map_err(|_| EngineError::Failed("lock".into()))?;
        if slot.as_ref().is_some_and(|l| l.name != name) {
            *slot = None;
        }
        if slot.is_none() {
            *slot = Some(Loaded::load(&npu, &self.dir, &name)?);
        }
        let Some(net) = slot.as_mut() else {
            return Err(EngineError::Failed("npu".into()));
        };
        let samples = to_16k(pcm16, rate);
        let mut texts = Vec::new();
        for window in samples.chunks(SAMPLES) {
            let tokens = net.window(window, language)?;
            texts.push(net.text(&tokens));
        }
        net.last_used = Instant::now();
        Ok(texts
            .into_iter()
            .filter(|t| !t.is_empty())
            .collect::<Vec<_>>()
            .join(" "))
    }

    fn idle_check(&self) {
        let Ok(mut slot) = self.loaded.try_lock() else {
            return;
        };
        if slot
            .as_ref()
            .is_some_and(|l| l.last_used.elapsed() >= IDLE_DROP)
        {
            *slot = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_networks_it_says_missing() {
        let dir = std::env::temp_dir().join(format!("voiced-npu-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let w = NpuWhisper::new(&dir);
        assert_eq!(w.resolve(""), None);
        assert!(!w.installed("small"));
        assert_eq!(
            w.transcribe(&[0; 160], 16_000, "ar", ""),
            Err(EngineError::Missing("model"))
        );
        for s in NPU_FILES {
            std::fs::write(dir.join(format!("whisper-base{s}")), b"x").unwrap();
        }
        assert_eq!(w.resolve("small").as_deref(), Some("base"));
        assert!(!w.is_loaded());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
