//! Rechenkern llama.cpp, statisch eingebunden (über llama-cpp-2). Hält Modell + Kontext,
//! verwendet den Anfang des letzten Prompts wieder (Systemprompt des Agenten wird nur einmal gerechnet).

use crate::config::Config;
use crate::engine::{
    by_hand, chatml, no_think, GenParams, ModelInfo, Msg, Session, Stats, StopFilter,
};
use crate::thoughts::without_thinking;
use llama_cpp_2::context::params::{KvCacheType, LlamaContextParams};
use llama_cpp_2::context::LlamaContext;
use llama_cpp_2::llama_backend::LlamaBackend;
use llama_cpp_2::llama_batch::LlamaBatch;
use llama_cpp_2::model::params::LlamaModelParams;
use llama_cpp_2::model::{LlamaChatMessage, LlamaModel};
#[cfg(feature = "vision")]
use llama_cpp_2::mtmd::{MtmdBitmap, MtmdContext, MtmdContextParams, MtmdInputText};
use llama_cpp_2::sampling::LlamaSampler;
use llama_cpp_2::token::LlamaToken;
use llama_cpp_2::vocab::LlamaVocab;
use std::num::NonZeroU32;
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::Instant;

static BACKEND: OnceLock<LlamaBackend> = OnceLock::new();
/// Nur einer richtet llama.cpp ein: Dem Zweiten, der es zugleich versucht, meldet es einen Fehler.
static SETUP: Mutex<()> = Mutex::new(());

fn backend() -> Result<&'static LlamaBackend, String> {
    let _alone = SETUP.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(b) = BACKEND.get() {
        return Ok(b);
    }
    let mut b = LlamaBackend::init().map_err(|e| e.to_string())?;
    if std::env::var_os("ULTAR_LLM_DEBUG").is_none() {
        b.void_logs();
    }
    let _ = BACKEND.set(b);
    Ok(BACKEND.get().unwrap())
}

/// The context borrows its model; both live in one value (self_cell), the context is dropped
/// first – no raw pointers, no `unsafe` (READINESS 3.2, 10.12.2026).
type Ctx<'a> = LlamaContext<'a>;

self_cell::self_cell!(
    struct Loaded {
        owner: LlamaModel,
        #[not_covariant]
        dependent: Ctx,
    }
);

pub struct LlamaSession {
    /// Bild-Projektor (mmproj) – nur mit Feature `vision` und passender Datei neben dem Modell.
    /// Steht vor `loaded`: Felder werden in dieser Reihenfolge freigegeben, der Projektor vor dem Modell.
    #[cfg(feature = "vision")]
    mm: Option<MtmdContext>,
    loaded: Loaded,
    /// Token, die gerade im KV-Cache stehen (Sequenz 0)
    cache: Vec<LlamaToken>,
    info: ModelInfo,
    batch: usize,
    /// Bauart und Chat-Vorlage der Modelldatei: ob und wie das Modell laut denkt (5.1e)
    arch: String,
    template: String,
}

pub fn open(c: &Config, id: &str, path: &str) -> Result<Box<dyn Session>, String> {
    let t0 = Instant::now();
    let be = backend()?;
    let mp = LlamaModelParams::default()
        .with_n_gpu_layers(c.gpu_layers)
        .with_use_mmap(true);
    let model =
        LlamaModel::load_from_file(be, path, &mp).map_err(|e| format!("Modell laden: {e}"))?;
    let n_ctx = c.ctx.min(model.n_ctx_train().max(512));
    let mut cp = LlamaContextParams::default()
        .with_n_ctx(NonZeroU32::new(n_ctx))
        .with_n_batch(c.batch)
        .with_n_ubatch(c.batch)
        .with_n_threads(c.threads)
        .with_n_threads_batch(c.threads_batch);
    if c.kv_q8 {
        cp = cp
            .with_type_k(KvCacheType::Q8_0)
            .with_type_v(KvCacheType::Q8_0);
    }
    let arch = model
        .meta_val_str("general.architecture")
        .unwrap_or_default();
    let template = model
        .meta_val_str("tokenizer.chat_template")
        .unwrap_or_default();
    let info = ModelInfo {
        id: id.to_string(),
        path: path.to_string(),
        engine: "llama.cpp".into(),
        n_ctx,
        n_params: model.n_params(),
        bytes: model.size(),
        threads: c.threads,
        load_ms: 0.0,
    };
    let loaded = Loaded::try_new(model, |m| m.new_context(be, cp))
        .map_err(|e| format!("Kontext anlegen: {e}"))?;
    #[cfg(feature = "vision")]
    let mm = match crate::models::mmproj_for(path) {
        Some(pp) => {
            let mp = MtmdContextParams {
                use_gpu: c.gpu_layers > 0,
                print_timings: false,
                n_threads: c.threads,
                media_marker: std::ffi::CString::new(crate::engine::MEDIA_MARKER).unwrap(),
                image_min_tokens: -1,
                image_max_tokens: -1,
            };
            MtmdContext::init_from_file(&pp, loaded.borrow_owner(), &mp)
                .ok()
                .filter(|m| m.support_vision())
        }
        None => None,
    };
    let mut s = LlamaSession {
        #[cfg(feature = "vision")]
        mm,
        loaded,
        cache: Vec::new(),
        info,
        batch: c.batch as usize,
        arch,
        template,
    };
    s.info.load_ms = t0.elapsed().as_secs_f64() * 1000.0;
    Ok(Box::new(s))
}

impl Session for LlamaSession {
    fn info(&self) -> ModelInfo {
        self.info.clone()
    }

    fn chat_prompt(&self, msgs: &[Msg], at_once: bool) -> Result<String, String> {
        let m = self.loaded.borrow_owner();
        let p = match m.chat_template(None) {
            Ok(t) => {
                let chat: Result<Vec<LlamaChatMessage>, _> = msgs
                    .iter()
                    .map(|x| LlamaChatMessage::new(x.role.clone(), x.content_mm()))
                    .collect();
                let chat = chat.map_err(|e| e.to_string())?;
                m.apply_chat_template(&t, &chat, true)
                    .unwrap_or_else(|_| by_hand(msgs, &self.template))
            }
            Err(_) => chatml(msgs),
        };
        // ohne Denkphase: leeren Denk-Block vorgeben (wie enable_thinking=false), sonst würde die
        // JSON-Grammatik das Denken abwürgen bzw. /no_think wäre nur ein Hinweis
        if !(at_once || no_think(msgs)) {
            return Ok(p);
        }
        Ok(without_thinking(p, &self.template, &self.arch))
    }

    fn generate(
        &mut self,
        prompt: &str,
        p: &GenParams,
        sink: &mut dyn FnMut(&str) -> bool,
    ) -> Result<Stats, String> {
        let t0 = Instant::now();
        let n_ctx = self.info.n_ctx as usize;
        let batch_cap = self.batch;
        let filter = StopFilter::of(p, &self.template, &self.arch, prompt);
        let cache = &mut self.cache;
        self.loaded.with_dependent_mut(|mref, ctx| {
            generate_text(
                ctx, mref, cache, batch_cap, n_ctx, prompt, p, filter, t0, sink,
            )
        })
    }

    fn vision(&self) -> bool {
        #[cfg(feature = "vision")]
        {
            return self.mm.is_some();
        }
        #[allow(unreachable_code)]
        false
    }

    #[cfg(feature = "vision")]
    fn generate_mm(
        &mut self,
        prompt: &str,
        images: &[String],
        p: &GenParams,
        sink: &mut dyn FnMut(&str) -> bool,
    ) -> Result<Stats, String> {
        let t0 = Instant::now();
        let n_ctx = self.info.n_ctx as usize;
        let batch_cap = self.batch;
        let mm = self
            .mm
            .as_mut()
            .ok_or("this model cannot see images (no mmproj next to the model)")?;
        let mut bitmaps = Vec::new();
        for f in images {
            bitmaps.push(
                MtmdBitmap::from_file(mm, f, false).map_err(|e| format!("image {f}: {e:?}"))?,
            );
        }
        let refs: Vec<&MtmdBitmap> = bitmaps.iter().collect();
        let chunks = mm
            .tokenize(
                MtmdInputText {
                    text: prompt.to_string(),
                    add_special: true,
                    parse_special: true,
                },
                &refs,
            )
            .map_err(|e| format!("image tokens: {e:?}"))?;
        if chunks.total_tokens() + 8 > n_ctx {
            return Err(format!(
                "Prompt zu lang: {} Token (mit Bild), Kontext {}",
                chunks.total_tokens(),
                n_ctx
            ));
        }
        let filter = StopFilter::of(p, &self.template, &self.arch, prompt);
        // Bilder stehen nicht als Token im Zwischenspeicher → neu beginnen
        self.cache.clear();
        self.loaded.with_dependent_mut(|mref, ctx| {
            ctx.clear_kv_cache();
            let n_past = chunks
                .eval_chunks(mm, ctx, 0, 0, batch_cap as i32, true)
                .map_err(|e| format!("image eval: {e:?}"))?;
            let st = Stats {
                prompt_tokens: chunks.total_tokens() as u32,
                prompt_ms: t0.elapsed().as_secs_f64() * 1000.0,
                ..Default::default()
            };
            let mut scratch = Vec::new();
            let r = sample_loop(
                ctx,
                mref,
                &mut scratch,
                batch_cap,
                n_ctx,
                p,
                filter,
                n_past as usize,
                -1,
                st,
                sink,
            );
            // Nach einem Bild ist der Cache nicht mehr wiederverwendbar
            ctx.clear_kv_cache();
            r
        })
    }
}

/// Text generation: the prompt's common start with the KV cache is kept, the rest is computed.
#[allow(clippy::too_many_arguments)]
fn generate_text(
    ctx: &mut LlamaContext<'_>,
    mref: &LlamaModel,
    cache: &mut Vec<LlamaToken>,
    batch_cap: usize,
    n_ctx: usize,
    prompt: &str,
    p: &GenParams,
    filter: StopFilter,
    t0: Instant,
    sink: &mut dyn FnMut(&str) -> bool,
) -> Result<Stats, String> {
    let vocab = mref.vocab();
    let tokens = vocab.tokenize(prompt.as_bytes(), vocab.should_add_bos(), true);
    if tokens.is_empty() {
        return Err("leerer Prompt".into());
    }
    if tokens.len() + 8 > n_ctx {
        return Err(format!(
            "Prompt zu lang: {} Token, Kontext {}",
            tokens.len(),
            n_ctx
        ));
    }
    // gemeinsamen Anfang mit dem KV-Cache wiederverwenden; das letzte Token immer neu rechnen (für die Logits)
    let mut keep = cache
        .iter()
        .zip(tokens.iter())
        .take_while(|(a, b)| a == b)
        .count();
    if keep >= tokens.len() {
        keep = tokens.len() - 1;
    }
    if ctx.kv_cache_seq_rm(0, Some(keep as u32), None).is_err() {
        ctx.clear_kv_cache();
        keep = 0;
    }
    cache.truncate(keep);
    let mut st = Stats {
        prompt_tokens: tokens.len() as u32,
        cached_tokens: keep as u32,
        ..Default::default()
    };

    let mut batch = LlamaBatch::new(batch_cap.max(1), 1);
    let rest = &tokens[keep..];
    let mut pos = keep;
    for chunk in rest.chunks(batch_cap) {
        batch.clear();
        for (i, t) in chunk.iter().enumerate() {
            let last = pos + i == tokens.len() - 1;
            batch
                .add(*t, (pos + i) as i32, &[0], last)
                .map_err(|e| e.to_string())?;
        }
        ctx.decode(&mut batch).map_err(|e| format!("decode: {e}"))?;
        pos += chunk.len();
        cache.extend_from_slice(chunk);
        // der Fragende ist weg: das Einlesen eines langen Prompts nicht zu Ende rechnen
        if pos < tokens.len() && !sink("") {
            st.finish = "cancelled".into();
            return Ok(st);
        }
    }
    st.prompt_ms = t0.elapsed().as_secs_f64() * 1000.0;

    let idx = batch.n_tokens() - 1;
    sample_loop(
        ctx, mref, cache, batch_cap, n_ctx, p, filter, pos, idx, st, sink,
    )
}

/// Was `tok` zum Text beiträgt; ein Steuerzeichen nur, wenn das laute Denken daran zu erkennen ist.
fn piece_of(vocab: &LlamaVocab<'_>, tok: LlamaToken, filter: &StopFilter) -> Vec<u8> {
    let piece = vocab.token_to_piece(tok, false, None);
    if !piece.is_empty() {
        return piece;
    }
    let named = vocab.token_to_piece(tok, true, None);
    let is_mark = std::str::from_utf8(&named).is_ok_and(|name| filter.names(name));
    if is_mark {
        named
    } else {
        piece
    }
}

/// Erzeugen ab Position `pos`; `idx` = Logit-Index der letzten Eingabe (-1 = letzte Ausgabe).
#[allow(clippy::too_many_arguments)]
fn sample_loop(
    ctx: &mut LlamaContext<'_>,
    mref: &LlamaModel,
    cache: &mut Vec<LlamaToken>,
    batch_cap: usize,
    n_ctx: usize,
    p: &GenParams,
    mut filter: StopFilter,
    mut pos: usize,
    first_idx: i32,
    mut st: Stats,
    sink: &mut dyn FnMut(&str) -> bool,
) -> Result<Stats, String> {
    let vocab = mref.vocab();
    let mut batch = LlamaBatch::new(batch_cap.max(1), 1);
    // Sampler-Kette
    let mut chain = Vec::new();
    if let Some(g) = &p.grammar {
        chain.push(LlamaSampler::grammar(mref, g, "root").map_err(|e| format!("Grammatik: {e}"))?);
    }
    if p.repeat_penalty > 1.0 {
        chain.push(LlamaSampler::penalties(
            mref.n_vocab(),
            64,
            p.repeat_penalty,
            0.0,
            0.0,
        ));
    }
    if p.temperature <= 0.0 {
        chain.push(LlamaSampler::greedy());
    } else {
        chain.push(LlamaSampler::top_k(p.top_k.max(1)));
        chain.push(LlamaSampler::top_p(p.top_p.clamp(0.01, 1.0), 1));
        if p.min_p > 0.0 {
            chain.push(LlamaSampler::min_p(p.min_p, 1));
        }
        chain.push(LlamaSampler::temp(p.temperature));
        chain.push(LlamaSampler::dist(p.seed));
    }
    let mut sampler = LlamaSampler::chain_simple(chain);

    let t1 = Instant::now();
    let budget = (p.max_tokens as usize).min(n_ctx.saturating_sub(pos + 1));
    st.finish = "length".into();
    let mut idx = first_idx;
    let mut cancelled = false;
    for _ in 0..budget {
        // sample() nimmt das Token bereits an (Grammatik/Strafen) – kein zweites accept()
        let tok = sampler.sample(ctx, idx);
        if vocab.is_eog(tok) {
            st.finish = "stop".into();
            break;
        }
        st.completion_tokens += 1;
        let (txt, stop) = filter.push(&piece_of(&vocab, tok, &filter));
        // auch ein leeres Stück fragt, ob noch jemand wartet: Beim lauten Denken kommt lange nichts
        if !sink(&txt) {
            cancelled = true;
        }
        batch.clear();
        batch
            .add(tok, pos as i32, &[0], true)
            .map_err(|e| e.to_string())?;
        cache.push(tok);
        ctx.decode(&mut batch).map_err(|e| format!("decode: {e}"))?;
        pos += 1;
        idx = 0;
        if stop {
            st.finish = "stop".into();
            break;
        }
        if cancelled {
            st.finish = "cancelled".into();
            break;
        }
    }
    if !cancelled {
        let r = filter.finish();
        if !r.is_empty() {
            sink(&r);
        }
    }
    st.thought = filter.thought();
    st.gen_ms = t1.elapsed().as_secs_f64() * 1000.0;
    Ok(st)
}
