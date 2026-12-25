//! Rechenkern `infer`: der eigene Rechenweg `ultar-infer` (Vulkan, eigene Kerne, MTP-Spekulation) für
//! Qwen3.5/3.6-MoE-Modelle (`qwen35moe`). Gewählt im Bau mit Grafikeinheit, wenn das Modell passt
//! (`engine = "auto"`); sonst und bei jedem Fehler beim Laden bleibt es bei llama.cpp.
//!
//! - Temperatur 0 (der Helfer): greedy mit Entwurf; die JSON-Grammatik prüft jedes Token
//!   (`guide.rs`), ein abgelehntes ersetzt das beste zugelassene aus den Logits – Ausgabe wie greedy mit
//!   Grammatik ohne Entwurf. Die Wiederholungsstrafe gilt hier nicht (reines Argmax des Modells).
//! - Temperatur > 0: ohne Entwurf, Kette aus `sample.rs`.
//! - Andere Grammatiken als `JSON_GBNF` und Bilder kann dieser Rechenkern nicht: Fehlermeldung.
//! - Der lange Anfang (System-Prompt) wird über einen Sicherungspunkt vor der letzten Nachricht nur einmal
//!   gerechnet; ein weitergeführtes Gespräch setzt am Stand der letzten Antwort an.

use std::path::Path;
use std::time::Instant;

use ultar_infer::gguf::Gguf;
#[cfg(test)]
use ultar_infer::gpu::stream;
use ultar_infer::gpu::stream::{End, Policy, Session as GpuSession, SessionOpts};
use ultar_infer::tokenizer::{chatml as infer_chatml, chatml_qwen4, ChatMsg, Tokenizer};
use ultar_infer::vk::{self, Ctx, Weights};

use crate::config::Config;
use crate::engine::{no_think, GenParams, ModelInfo, Msg, Session, Stats, StopFilter, JSON_GBNF};
use crate::guide::Json;
use crate::sample::{top_n, Sampler};

/// Modell, Grafikgerät und Gewichte – der Besitzer, von dem die Sitzung leiht
struct Base {
    ctx: Ctx,
    g: Gguf,
    w: Weights,
}

self_cell::self_cell!(
    struct Loaded {
        owner: Base,
        #[not_covariant]
        dependent: GpuSession,
    }
);

pub struct InferSession {
    loaded: Loaded,
    tok: Tokenizer,
    /// Bytes je Token (ohne Sondertoken), für Text und Grammatik
    pieces: Vec<Vec<u8>>,
    eos: Vec<u32>,
    im_start: Option<u32>,
    info: ModelInfo,
    /// Qwen4: eigene Chat-Vorlage
    qwen4: bool,
    /// letzte Anfrage: Prüfrunden, Entwürfe, angenommene Entwürfe
    pub last_spec: (u64, u64, u64),
}

/// Ist das ein Modell für diesen Rechenkern? (nur die Metadaten, ohne zu laden)
pub fn fits(path: &str) -> bool {
    Gguf::open(Path::new(path)).is_ok_and(|g| matches!(g.arch(), "qwen35moe" | "qwen4exp"))
}

/// Datei mit dem Teilvokabular für den Entwurfskopf neben dem Modell (`ultar-infer vocab`)
fn subset_file(path: &str) -> String {
    format!("{path}.mtp-vocab")
}

pub fn open(c: &Config, id: &str, path: &str) -> Result<Box<dyn Session>, String> {
    Ok(Box::new(open_session(c, id, path)?))
}

/// Wie [`open`], aber als eigener Typ (für `ultar-llm bench`: Annahme der Entwürfe)
pub fn open_session(c: &Config, id: &str, path: &str) -> Result<InferSession, String> {
    let t0 = Instant::now();
    let ctx = vk::open().map_err(|e| format!("Vulkan: {e}"))?;
    let g = Gguf::open(Path::new(path)).map_err(|e| format!("Modell lesen: {e}"))?;
    let tok = Tokenizer::from_gguf(&g).map_err(|e| format!("Tokenizer: {e}"))?;
    let w = Weights::load(&ctx, &g, Path::new(path)).map_err(|e| format!("Gewichte laden: {e}"))?;
    let n_params: u64 = g.tensors.iter().map(|t| t.n_elements()).sum();
    let qwen4 = g.arch() == "qwen4exp";
    let n_ctx = if c.ctx > 0 { c.ctx } else { 8192 };
    let n_ctx = n_ctx.min(g.arch_u64("context_length").unwrap_or(4096) as u32);
    let so = SessionOpts {
        ctx: n_ctx,
        draft: c.draft,
    };
    let loaded = Loaded::try_new(Base { ctx, g, w }, |b| {
        GpuSession::new(&b.ctx, &b.g, &b.w, so)
    })
    .map_err(|e| format!("Sitzung: {e}"))?;
    let eos = loaded.with_dependent(|b, _| ultar_infer::gpu::run::eos_ids(&b.g, &tok));
    let pieces = (0..tok.n_vocab() as u32)
        .map(|t| tok.token_bytes(t, false))
        .collect();
    let mut s = InferSession {
        im_start: tok.token_id("<|im_start|>"),
        tok,
        pieces,
        eos,
        last_spec: (0, 0, 0),
        qwen4,
        info: ModelInfo {
            id: id.to_string(),
            path: path.to_string(),
            engine: String::new(),
            n_ctx,
            n_params,
            bytes: std::fs::metadata(path).map(|m| m.len()).unwrap_or(0),
            threads: 1,
            load_ms: 0.0,
        },
        loaded,
    };
    let sub = subset_file(path);
    if let Ok(ids) = ultar_infer::gpu::spec::read_subset(&sub) {
        s.loaded
            .with_dependent_mut(|_, d| d.set_subset(&ids))
            .map_err(|e| format!("{sub}: {e}"))?;
    }
    let mtp = s.loaded.with_dependent(|_, d| d.has_mtp());
    s.info.engine = if mtp {
        format!("ultar-infer (Vulkan, MTP bis {})", c.draft.min(7))
    } else {
        "ultar-infer (Vulkan)".into()
    };
    s.info.load_ms = t0.elapsed().as_secs_f64() * 1000.0;
    Ok(s)
}

/// Auswahlregel aus den Anfrage-Parametern
struct Rule<'a> {
    pieces: &'a [Vec<u8>],
    eos: &'a [u32],
    json: Option<Json>,
    sampler: Option<Sampler>,
}

/// Darf `t` folgen? Ohne Grammatik alles; mit: nur passende Bytes, das Ende erst nach dem Objekt
fn allowed(json: &Option<Json>, pieces: &[Vec<u8>], eos: &[u32], t: u32) -> bool {
    let Some(j) = json else {
        return true;
    };
    if eos.contains(&t) {
        return j.done();
    }
    let b = &pieces[t as usize];
    !b.is_empty() && j.would_accept(b)
}

impl Rule<'_> {
    /// Der Wächter nach `before` (noch nicht angenommene Token einer Prüfrunde); `None`: `before`
    /// passt selbst nicht (dann passt auch nichts danach)
    fn json_after(&self, before: &[u32]) -> Option<Option<Json>> {
        let mut j = self.json.clone();
        if let Some(j) = j.as_mut() {
            for &b in before {
                if self.eos.contains(&b) || !j.feed_all(&self.pieces[b as usize]) {
                    return None;
                }
            }
        }
        Some(j)
    }
}

impl Policy for Rule<'_> {
    fn allows_after(&self, before: &[u32], t: u32) -> bool {
        self.json_after(before)
            .is_some_and(|j| allowed(&j, self.pieces, self.eos, t))
    }
    fn choose_after(&mut self, before: &[u32], logits: &[f32]) -> Option<u32> {
        if self.sampler.is_some() || before.is_empty() {
            return self.choose(logits);
        }
        let j = self.json_after(before)?;
        let ok = |t: u32| allowed(&j, self.pieces, self.eos, t);
        top_n(logits, 1, &ok).first().map(|x| x.0)
    }
    fn greedy(&self) -> bool {
        self.sampler.is_none()
    }
    fn allows(&self, t: u32) -> bool {
        allowed(&self.json, self.pieces, self.eos, t)
    }
    fn accept(&mut self, t: u32) {
        if let Some(j) = self.json.as_mut() {
            j.feed_all(&self.pieces[t as usize]);
        }
        if let Some(s) = self.sampler.as_mut() {
            s.accept(t);
        }
    }
    fn choose(&mut self, logits: &[f32]) -> Option<u32> {
        let (json, pieces, eos) = (&self.json, self.pieces, self.eos);
        let ok = |t: u32| allowed(json, pieces, eos, t);
        match self.sampler.as_mut() {
            None => top_n(logits, 1, &ok).first().map(|x| x.0),
            Some(s) => s.choose(logits, &ok),
        }
    }
}

/// Grammatik der Anfrage: keine oder JSON; andere kann dieser Rechenkern nicht
fn json_guide(p: &GenParams) -> Result<Option<Json>, String> {
    match p.grammar.as_deref() {
        None => Ok(None),
        Some(g) if g == JSON_GBNF => Ok(Some(Json::new())),
        Some(_) => Err(
            "this engine knows only the JSON grammar – set engine = \"llama\" in llm.toml".into(),
        ),
    }
}

/// `finish` der Antwort wie beim Rechenkern llama.cpp
fn finish_of(end: End, stopword: bool) -> &'static str {
    match end {
        End::Eos | End::Dead => "stop",
        End::Stopped if stopword => "stop",
        End::Stopped => "cancelled",
        End::Length | End::Context => "length",
    }
}

/// Sicherungspunkt: Anfang der letzten Nachricht vor der Antwort (zweitletztes `<|im_start|>`)
fn mark_at(ids: &[u32], im_start: Option<u32>) -> Option<usize> {
    let s = im_start?;
    let mut it = ids.iter().enumerate().rev().filter(|(_, &t)| t == s);
    it.next()?;
    it.next().map(|(i, _)| i)
}

impl Session for InferSession {
    fn info(&self) -> ModelInfo {
        self.info.clone()
    }

    fn chat_prompt(&self, msgs: &[Msg], at_once: bool) -> Result<String, String> {
        if msgs.iter().any(|m| !m.images.is_empty()) {
            return Err(
                "this engine cannot see images – set engine = \"llama\" in llm.toml".into(),
            );
        }
        let chat: Vec<ChatMsg> = msgs
            .iter()
            .map(|m| ChatMsg {
                role: &m.role,
                content: &m.content,
            })
            .collect();
        // ohne Denkphase für JSON (wie llama.rs) oder auf Wunsch
        let think = !(at_once || no_think(msgs));
        Ok(if self.qwen4 {
            chatml_qwen4(&chat, true, think)
        } else {
            infer_chatml(&chat, true, think)
        })
    }

    fn generate(
        &mut self,
        prompt: &str,
        p: &GenParams,
        sink: &mut dyn FnMut(&str) -> bool,
    ) -> Result<Stats, String> {
        let t0 = Instant::now();
        let json = json_guide(p)?;
        let ids = self.tok.encode(prompt, true);
        if ids.is_empty() {
            return Err("leerer Prompt".into());
        }
        let mark = mark_at(&ids, self.im_start);
        let mut rule = Rule {
            pieces: &self.pieces,
            eos: &self.eos,
            json,
            sampler: (p.temperature > 0.0).then(|| Sampler::new(p)),
        };
        // beide Vorlagen dieses Rechenkerns (Qwen3, Qwen4) denken zwischen <think> und </think>
        let mut filter = StopFilter::of(p, "<think>", "", prompt);
        let (mut stopword, mut cancelled) = (false, false);
        let pieces = &self.pieces;
        let mut on_token = |t: Option<u32>| {
            let Some(t) = t else {
                // beim Einlesen des Prompts: wartet noch jemand? (wie llama.rs, ein leeres Stück)
                cancelled = !sink("");
                return !cancelled;
            };
            let (txt, stop) = filter.push(&pieces[t as usize]);
            // auch ein leeres Stück fragt, ob noch jemand wartet (langes lautes Denken)
            if !sink(&txt) {
                cancelled = true;
            }
            stopword = stop;
            !(stop || cancelled)
        };
        let eos = self.eos.clone();
        let run = self
            .loaded
            .with_dependent_mut(|_, d| {
                d.generate(
                    &ids,
                    mark,
                    p.max_tokens.max(1),
                    &eos,
                    &mut rule,
                    &mut on_token,
                )
            })
            .map_err(|e| format!("ultar-infer: {e}"))?;
        self.last_spec = (run.spec.rounds, run.spec.drafted, run.spec.accepted);
        if !cancelled {
            let rest = filter.finish();
            if !rest.is_empty() {
                sink(&rest);
            }
        }
        Ok(stats(ids.len(), &run, t0, stopword))
    }
}

/// Zahlen der Antwort; Einlesezeit = alles bis zum ersten Erzeugen (mit Tokenisieren)
fn stats(
    n_prompt: usize,
    run: &ultar_infer::gpu::stream::Run,
    t0: Instant,
    stopword: bool,
) -> Stats {
    let gen_ms = run.gen_s * 1000.0;
    Stats {
        prompt_tokens: n_prompt as u32,
        cached_tokens: run.cached,
        completion_tokens: run.tokens.len() as u32,
        prompt_ms: (t0.elapsed().as_secs_f64() * 1000.0 - gen_ms).max(0.0),
        gen_ms,
        finish: finish_of(run.end, stopword).into(),
        // die Modelle dieses Rechenkerns denken alle zwischen <think> und </think>
        thought: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pieces() -> Vec<Vec<u8>> {
        vec![
            b"{".to_vec(),
            b"\"a\"".to_vec(),
            b":".to_vec(),
            b"1".to_vec(),
            b"}".to_vec(),
            b"x".to_vec(),
            vec![],
        ]
    }

    #[test]
    fn regel_laesst_nur_json_zu_und_ende_erst_danach() {
        let p = pieces();
        let eos = [6u32];
        let mut r = Rule {
            pieces: &p,
            eos: &eos,
            json: Some(Json::new()),
            sampler: None,
        };
        assert!(r.greedy());
        assert!(r.allows(0) && !r.allows(5) && !r.allows(6));
        // greedy wählt das beste zugelassene
        let l = [0.0, 0.0, 0.0, 0.0, 0.0, 9.0, 8.0];
        assert_eq!(r.choose(&l), Some(0));
        assert_eq!(stream::argmax(&l, |t| r.allows(t)), Some(0));
        for t in [0, 1, 2, 3, 4] {
            assert!(r.allows(t), "{t}");
            r.accept(t);
        }
        assert!(r.allows(6), "nach dem Objekt darf das Ende kommen");
        assert!(!r.allows(5));
    }

    /// Eine Prüfrunde fragt jedes Token nach den noch nicht angenommenen davor (Fehler bis 14.12.2026:
    /// alle gegen den Stand vor der Runde – der Helfer bekam `"args\":{\"on\":true}}}}…` statt JSON).
    #[test]
    fn in_einer_runde_gilt_der_waechter_nach_den_token_davor() {
        let p = pieces();
        let eos = [6u32];
        let mut r = Rule {
            pieces: &p,
            eos: &eos,
            json: Some(Json::new()),
            sampler: None,
        };
        // vor der Runde: nur `{`; nach `{"a"` der Doppelpunkt, nach dem ganzen Objekt das Ende
        assert!(!r.allows(2) && r.allows_after(&[0, 1], 2));
        assert!(
            !r.allows_after(&[0, 1], 3),
            "Wert erst nach dem Doppelpunkt"
        );
        assert!(r.allows_after(&[0, 1, 2, 3, 4], 6) && !r.allows_after(&[0, 1, 2, 3], 6));
        assert!(
            !r.allows_after(&[5], 0),
            "nach einem unpassenden Token passt nichts"
        );
        let l = [0.0, 0.0, 5.0, 9.0, 0.0, 0.0, 0.0];
        assert_eq!(r.choose_after(&[0, 1], &l), Some(2));
        assert_eq!(r.choose(&l), Some(0), "der Stand selbst bleibt");
    }

    #[test]
    fn mit_temperatur_wird_gezogen_und_grammatik_gilt() {
        let p = pieces();
        let eos = [6u32];
        let mut r = Rule {
            pieces: &p,
            eos: &eos,
            json: Some(Json::new()),
            sampler: Some(Sampler::new(&GenParams {
                temperature: 0.8,
                ..Default::default()
            })),
        };
        assert!(!r.greedy());
        let l = [0.0, 0.0, 0.0, 0.0, 0.0, 9.0, 8.0];
        assert_eq!(r.choose(&l), Some(0));
    }

    #[test]
    fn sicherungspunkt_vor_der_letzten_nachricht() {
        assert_eq!(mark_at(&[9, 1, 1, 9, 2, 9, 3], Some(9)), Some(3));
        assert_eq!(mark_at(&[9, 1], Some(9)), None);
        assert_eq!(mark_at(&[9, 1, 9], None), None);
    }
}
