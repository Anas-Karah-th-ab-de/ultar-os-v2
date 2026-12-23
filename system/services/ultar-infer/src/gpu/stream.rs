//! Erzeugen für einen Dienst (`ultar-llm`): Token für Token an einen Empfänger, mit einer Auswahlregel
//! ([`Policy`]: greedy, Grammatik, Stichprobe) und Wiederverwendung des Prompt-Anfangs.
//!
//! - **Greedy** (Temperatur 0, auch mit JSON-Grammatik): mit MTP-Entwurf, Ausgabe gleich dem Verfahren ohne
//!   Entwurf. Lässt die Regel ein Token nicht zu, wählt sie aus den Logits derselben Spalte.
//! - **Stichprobe** (Temperatur > 0): ohne Entwurf, je Schritt die Logits an die Regel.
//! - **Wiederverwendung:** Die Zustände (DeltaNet, Conv) laufen nur vorwärts. Wiederverwendet wird deshalb
//!   (a) der Stand nach der letzten Anfrage, wenn der neue Prompt mit allem Eingespeisten beginnt (Gespräch
//!   geht weiter), oder (b) ein Sicherungspunkt, den der Aufrufer im Prompt setzt (z. B. vor der letzten
//!   Nachricht: der lange System-Prompt des Helfers wird nur einmal gerechnet). KV-Einträge ab der
//!   Wiederaufnahme werden überschrieben; der MTP-Block kann dort veraltet sein – das ändert nur Entwürfe,
//!   nie die Ausgabe.

use std::time::Instant;

use super::model::{GpuModel, Key, Opts, Out, ADV_POS, MAXN};
use super::spec::{Mtp, SpecStats};
use crate::gguf::Gguf;
use crate::vk::{Buffer, CopyRegion, Ctx, MemKind, VkError, VkResult, Weights};

/// Auswahlregel für das nächste Token
pub trait Policy {
    /// Genügt das Argmax (dann darf der Entwurf mitlaufen)? Sonst wählt [`Policy::choose`] je Schritt.
    fn greedy(&self) -> bool;
    /// Darf `t` als nächstes folgen (Grammatik)?
    fn allows(&self, t: u32) -> bool;
    /// `t` ist ausgegeben
    fn accept(&mut self, t: u32);
    /// Aus den Logits wählen (nur zugelassene Token); `None`: keines zugelassen
    fn choose(&mut self, logits: &[f32]) -> Option<u32>;
    /// Wie [`Policy::allows`], aber nach `before`: Token derselben Prüfrunde, die vor `t` stehen und noch
    /// nicht angenommen sind. Eine Regel mit Zustand (Grammatik) muss das überschreiben – sonst prüft sie
    /// jedes Token der Runde gegen den Stand vor dem ersten.
    fn allows_after(&self, before: &[u32], t: u32) -> bool {
        let _ = before;
        self.allows(t)
    }
    /// Wie [`Policy::choose`], nach `before` (siehe [`Policy::allows_after`])
    fn choose_after(&mut self, before: &[u32], logits: &[f32]) -> Option<u32> {
        let _ = before;
        self.choose(logits)
    }
}

/// Greedy ohne Einschränkung
pub struct Greedy;
impl Policy for Greedy {
    fn greedy(&self) -> bool {
        true
    }
    fn allows(&self, _: u32) -> bool {
        true
    }
    fn accept(&mut self, _: u32) {}
    fn choose(&mut self, l: &[f32]) -> Option<u32> {
        argmax(l, |_| true)
    }
}

/// Index des größten Werts unter den zugelassenen (bei Gleichstand der kleinste Index, wie der Grafik-Kern)
pub fn argmax(l: &[f32], ok: impl Fn(u32) -> bool) -> Option<u32> {
    let mut best: Option<(u32, f32)> = None;
    for (i, &v) in l.iter().enumerate() {
        let i = i as u32;
        if best.is_none_or(|(_, b)| v > b) && ok(i) {
            best = Some((i, v));
        }
    }
    best.map(|(i, _)| i)
}

/// Warum die Erzeugung endete
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// Ende-Token (nicht in `tokens`)
    Eos,
    /// höchstens so viele Token
    Length,
    /// Kontext voll
    Context,
    /// der Empfänger wollte nicht mehr
    Stopped,
    /// die Regel ließ kein Token zu
    Dead,
}

/// Ergebnis einer Anfrage
#[derive(Debug)]
pub struct Run {
    pub tokens: Vec<u32>,
    pub end: End,
    /// Prompt-Token, die nicht neu gerechnet wurden
    pub cached: u32,
    pub prompt_s: f64,
    pub gen_s: f64,
    pub spec: SpecStats,
}

/// Sicherungspunkt: Prompt-Anfang und die Zustände danach
struct Mark {
    toks: Vec<u32>,
    conv: Buffer,
    ssm: Buffer,
    /// Qwen4: Verlauf der N-Gramm-Conv
    ple: Option<Buffer>,
}

/// So viele Prompt-Token werden am Stück eingelesen, bevor gefragt wird, ob noch jemand wartet: ein
/// Vielfaches der Blöcke des Modells (`MAXN`), damit genau dieselben Blöcke gerechnet werden wie am Stück.
pub const ASK_EVERY: usize = 4 * MAXN as usize;

/// Argmax nach dem Einlesen, dazu die Logits, wenn es nicht zugelassen ist
type Read = (u32, Option<Vec<f32>>);

/// `from..to` in Stücken von höchstens [`ASK_EVERY`]
fn pieces(from: usize, to: usize) -> impl Iterator<Item = (usize, usize)> {
    (from..to)
        .step_by(ASK_EVERY)
        .map(move |a| (a, (a + ASK_EVERY).min(to)))
}

/// `feed` für jedes Stück von `from..to`, solange vor jedem noch jemand wartet; das Ergebnis des
/// letzten (`none`: es gab keins), `None`: niemand wartet mehr, das Stück davor war das letzte
fn in_pieces<T, E>(
    (from, to): (usize, usize),
    none: T,
    wanted: &mut dyn FnMut() -> bool,
    mut feed: impl FnMut(usize, usize) -> Result<T, E>,
) -> Result<Option<T>, E> {
    let mut last = none;
    for (a, b) in pieces(from, to) {
        if !wanted() {
            return Ok(None);
        }
        last = feed(a, b)?;
    }
    Ok(Some(last))
}

/// Ein geladenes Modell für viele Anfragen
pub struct Session<'a> {
    pub m: GpuModel<'a>,
    mtp: Option<Mtp>,
    /// eingespeiste Token (Positionen 0..len)
    seq: Vec<u32>,
    mark: Option<Mark>,
}

/// Einstellungen der Sitzung
#[derive(Clone, Copy, Debug)]
pub struct SessionOpts {
    pub ctx: u32,
    /// höchste Zahl der Entwürfe je Runde (0 = ohne MTP); angepasst je Runde
    pub draft: u32,
}

impl<'a> Session<'a> {
    pub fn new(ctx: &'a Ctx, g: &'a Gguf, w: &'a Weights, so: SessionOpts) -> VkResult<Self> {
        let has_mtp = so.draft > 0
            && g.tensor(&format!("blk.{}.nextn.eh_proj.weight", n_main(g)))
                .is_some();
        let opts = Opts {
            q8: false,
            ctx: so.ctx,
            profile: false,
            snapshots: has_mtp,
            kv32: false,
            q8moe: false,
        };
        let m = GpuModel::new(ctx, g, w, opts)?;
        let mtp = if has_mtp {
            // Qwen4: jede weitere Pruefspalte laedt eigene Experten (Pruefblock 2 Spalten 74 statt 58 ms),
            // ein Entwurf je Runde ist am schnellsten (server1 14.12.: 21-22 statt 18-20 t/s mit bis zu 3)
            let kmax = if g.arch() == "qwen4exp" { 1 } else { 7 };
            let mut t = Mtp::new(&m, w, so.draft.min(kmax), m.n_vocab)?;
            t.adaptive = true;
            Some(t)
        } else {
            None
        };
        Ok(Session {
            m,
            mtp,
            seq: Vec::new(),
            mark: None,
        })
    }

    /// Entwurfskopf über ein Teilvokabular (schnellere Entwürfe, Ausgabe unverändert)
    pub fn set_subset(&mut self, ids: &[u32]) -> VkResult<()> {
        match self.mtp.as_mut() {
            Some(t) => t.set_subset(&self.m, ids),
            None => Ok(()),
        }
    }

    pub fn has_mtp(&self) -> bool {
        self.mtp.is_some()
    }

    pub fn ctx_len(&self) -> u32 {
        self.m.opts.ctx
    }

    /// Erzeugen. `mark_at`: Sicherungspunkt im Prompt (Position), `sink` bekommt jedes Token und gibt
    /// `false` zurück, um abzubrechen. Beim Einlesen des Prompts wird `sink` alle [`ASK_EVERY`] Token
    /// mit `None` gefragt, ob noch jemand wartet (OFFEN-PLAN 7.35 c); was bis dahin eingelesen ist, bleibt
    /// für die nächste Anfrage mit demselben Anfang.
    pub fn generate(
        &mut self,
        prompt: &[u32],
        mark_at: Option<usize>,
        max: u32,
        eos: &[u32],
        pol: &mut dyn Policy,
        sink: &mut dyn FnMut(Option<u32>) -> bool,
    ) -> VkResult<Run> {
        let res = self.generate_inner(prompt, mark_at, max, eos, pol, sink);
        if res.is_err() {
            // Zustand unklar: nächste Anfrage rechnet von vorn
            self.seq.clear();
            self.mark = None;
        }
        res
    }

    fn generate_inner(
        &mut self,
        prompt: &[u32],
        mark_at: Option<usize>,
        max: u32,
        eos: &[u32],
        pol: &mut dyn Policy,
        sink: &mut dyn FnMut(Option<u32>) -> bool,
    ) -> VkResult<Run> {
        if prompt.is_empty() {
            return Err(VkError("leerer Prompt".into()));
        }
        let k = self.mtp.as_ref().map(|t| t.k).unwrap_or(0);
        if prompt.len() as u32 + k + 2 > self.m.opts.ctx {
            return Err(VkError(format!(
                "Prompt zu lang: {} Token, Kontext {}",
                prompt.len(),
                self.m.opts.ctx
            )));
        }
        let t0 = Instant::now();
        let greedy = pol.greedy();
        let keep = |t: u32| greedy && pol.allows(t);
        let start = self.resume(prompt)?;
        let read = self.prefill_prompt(prompt, (start, mark_at), &keep, &mut || sink(None))?;
        let prompt_s = t0.elapsed().as_secs_f64();
        let t1 = Instant::now();
        let mut run = Run {
            tokens: Vec::new(),
            end: End::Length,
            cached: start as u32,
            prompt_s,
            gen_s: 0.0,
            spec: SpecStats {
                hist: vec![0; k as usize + 1],
                ..Default::default()
            },
        };
        let Some((first, logits)) = read else {
            run.end = End::Stopped;
            return Ok(run);
        };
        // erstes Token: Argmax des Prefills, sonst Wahl aus den Logits
        let first = match logits {
            None => Some(first),
            Some(l) => pol.choose(&l),
        };
        match first {
            None => run.end = End::Dead,
            Some(a) => {
                if pol.greedy() && self.mtp.is_some() {
                    self.gen_spec(a, max, eos, pol, sink, &mut run)?
                } else {
                    self.gen_steps(a, max, eos, pol, sink, &mut run)?
                }
            }
        }
        run.gen_s = t1.elapsed().as_secs_f64();
        Ok(run)
    }

    /// Prompt ab `start` einspeisen; am Sicherungspunkt die Zustände sichern. Liefert Argmax danach und
    /// Logits falls `keep` das Argmax ablehnt; `None`: niemand wartet mehr (`wanted`).
    fn prefill_prompt(
        &mut self,
        prompt: &[u32],
        (start, mark_at): (usize, Option<usize>),
        keep: &dyn Fn(u32) -> bool,
        wanted: &mut dyn FnMut() -> bool,
    ) -> VkResult<Option<Read>> {
        match mark_at.filter(|&s| s > start && s < prompt.len()) {
            Some(s) => {
                if self.prefill(prompt, (start, s), keep, wanted)?.is_none() {
                    return Ok(None);
                }
                self.save_mark(&prompt[..s])?;
                self.prefill(prompt, (s, prompt.len()), keep, wanted)
            }
            None => self.prefill(prompt, (start, prompt.len()), keep, wanted),
        }
    }

    /// Wo weitermachen? Stand der letzten Anfrage, Sicherungspunkt oder von vorn.
    fn resume(&mut self, prompt: &[u32]) -> VkResult<usize> {
        if !self.seq.is_empty() && self.seq.len() < prompt.len() && prompt.starts_with(&self.seq) {
            return Ok(self.seq.len());
        }
        let use_mark = self
            .mark
            .as_ref()
            .filter(|mk| !mk.toks.is_empty())
            .is_some_and(|mk| mk.toks.len() < prompt.len() && prompt.starts_with(&mk.toks));
        if use_mark {
            self.load_mark()?;
            return Ok(self.mark.as_ref().map_or(0, |mk| mk.toks.len()));
        }
        self.seq.clear();
        // Der Sicherungspunkt hält nur conv/ssm; die KV-Einträge davor stehen im Modell und werden ab
        // hier überschrieben – auch wenn dieser Prompt keinen neuen Sicherungspunkt setzt.
        if let Some(mk) = self.mark.as_mut() {
            mk.toks.clear();
        }
        self.m.reset()?;
        Ok(0)
    }

    /// prompt[from..to] einspeisen; liefert das Argmax nach dem letzten Prompt-Token (wenn `to` das Ende ist)
    /// und die Logits dazu, wenn `keep` das Argmax nicht annimmt. In Stücken von [`ASK_EVERY`] Token; will
    /// davor niemand mehr die Antwort, endet es dort mit `None`. `seq` ist immer, was eingespeist ist.
    fn prefill(
        &mut self,
        prompt: &[u32],
        (from, to): (usize, usize),
        keep: &dyn Fn(u32) -> bool,
        wanted: &mut dyn FnMut() -> bool,
    ) -> VkResult<Option<Read>> {
        in_pieces((from, to), (0, None), wanted, |a, b| {
            let read = self.prefill_piece(prompt, (a, b), keep)?;
            self.seq.truncate(a);
            self.seq.extend_from_slice(&prompt[a..b]);
            Ok(read)
        })
    }

    fn prefill_piece(
        &mut self,
        prompt: &[u32],
        (from, to): (usize, usize),
        keep: &dyn Fn(u32) -> bool,
    ) -> VkResult<Read> {
        match self.mtp.as_mut() {
            Some(t) => {
                let k = first_k(t);
                t.prefill_span(&mut self.m, prompt, (from, to), k, keep)
            }
            None => {
                self.m.b.io.st.write(0, &[from as u32])?;
                let a = self.m.prefill(&prompt[from..to], 16)?;
                let l = if to == prompt.len() && !keep(a) {
                    Some(self.m.logits(0)?)
                } else {
                    None
                };
                Ok((a, l))
            }
        }
    }

    fn state_regions(&self) -> (u64, u64) {
        (self.m.b.mem.conv.size, self.m.b.mem.ssm.size)
    }

    fn save_mark(&mut self, toks: &[u32]) -> VkResult<()> {
        let (cs, ss) = self.state_regions();
        let mk = match self.mark.take() {
            Some(mk) => mk,
            None => Mark {
                toks: Vec::new(),
                conv: self.m.ctx.buffer(cs, MemKind::Device)?,
                ssm: self.m.ctx.buffer(ss, MemKind::Device)?,
                ple: match &self.m.io.q4 {
                    Some(q) => Some(self.m.ctx.buffer(q.ple.st.size, MemKind::Device)?),
                    None => None,
                },
            },
        };
        let mut r = self.m.ctx.recorder()?;
        r.begin()?;
        r.copy(&self.m.b.mem.conv, &mk.conv, &[region(cs)])?;
        r.copy(&self.m.b.mem.ssm, &mk.ssm, &[region(ss)])?;
        if let (Some(q), Some(p)) = (&self.m.io.q4, &mk.ple) {
            r.copy(&q.ple.st, p, &[region(q.ple.st.size)])?;
        }
        r.run()?;
        self.mark = Some(Mark {
            toks: toks.to_vec(),
            ..mk
        });
        Ok(())
    }

    fn load_mark(&mut self) -> VkResult<()> {
        let Some(mk) = self.mark.as_ref() else {
            return Err(VkError("kein Sicherungspunkt".into()));
        };
        let (cs, ss) = self.state_regions();
        let mut r = self.m.ctx.recorder()?;
        r.begin()?;
        r.copy(&mk.conv, &self.m.b.mem.conv, &[region(cs)])?;
        r.copy(&mk.ssm, &self.m.b.mem.ssm, &[region(ss)])?;
        if let (Some(q), Some(p)) = (&self.m.io.q4, &mk.ple) {
            r.copy(p, &q.ple.st, &[region(q.ple.st.size)])?;
        }
        r.run()?;
        self.seq = mk.toks.clone();
        Ok(())
    }

    /// Ein Token ausgeben. `false`: Ende (Grund steht in `run.end`).
    fn emit(
        &mut self,
        t: u32,
        max: u32,
        eos: &[u32],
        pol: &mut dyn Policy,
        sink: &mut dyn FnMut(Option<u32>) -> bool,
        run: &mut Run,
    ) -> bool {
        if eos.contains(&t) {
            run.end = End::Eos;
            return false;
        }
        pol.accept(t);
        run.tokens.push(t);
        if !sink(Some(t)) {
            run.end = End::Stopped;
            return false;
        }
        if run.tokens.len() as u32 >= max {
            run.end = End::Length;
            return false;
        }
        true
    }

    /// Ohne Entwurf: je Schritt ein Token einspeisen, Argmax oder Wahl aus den Logits
    fn gen_steps(
        &mut self,
        mut a: u32,
        max: u32,
        eos: &[u32],
        pol: &mut dyn Policy,
        sink: &mut dyn FnMut(Option<u32>) -> bool,
        run: &mut Run,
    ) -> VkResult<()> {
        loop {
            if !self.emit(a, max, eos, pol, sink, run) {
                return Ok(());
            }
            if self.seq.len() as u32 + 2 > self.m.opts.ctx {
                run.end = End::Context;
                return Ok(());
            }
            self.m.b.io.st.write(0, &[self.seq.len() as u32])?;
            self.m.b.io.tok.write(0, &[a])?;
            self.m.run(Key {
                n: 1,
                out: Out::Last,
                adv: ADV_POS,
                reps: 1,
            })?;
            self.seq.push(a);
            let best = self.m.b.io.tok.read::<u32>(0, 1)?[0];
            let next = if pol.greedy() && pol.allows(best) {
                Some(best)
            } else {
                pol.choose(&self.m.logits(0)?)
            };
            match next {
                Some(t) => a = t,
                None => {
                    run.end = End::Dead;
                    return Ok(());
                }
            }
        }
    }

    /// Mit MTP-Entwurf (greedy): Prüfrunden, Wächter je Token, Zustände auf die letzte behaltene Spalte
    fn gen_spec(
        &mut self,
        a: u32,
        max: u32,
        eos: &[u32],
        pol: &mut dyn Policy,
        sink: &mut dyn FnMut(Option<u32>) -> bool,
        run: &mut Run,
    ) -> VkResult<()> {
        let Some(mut t) = self.mtp.take() else {
            return self.gen_steps(a, max, eos, pol, sink, run);
        };
        let res = self.spec_loop(&mut t, a, max, eos, pol, sink, run);
        self.mtp = Some(t);
        res
    }

    #[allow(clippy::too_many_arguments)]
    fn spec_loop(
        &mut self,
        t: &mut Mtp,
        mut a: u32,
        max: u32,
        eos: &[u32],
        pol: &mut dyn Policy,
        sink: &mut dyn FnMut(Option<u32>) -> bool,
        run: &mut Run,
    ) -> VkResult<()> {
        let mut k = first_k(t);
        let mut ema = 1.0f64;
        if !self.emit(a, max, eos, pol, sink, run) {
            return Ok(());
        }
        loop {
            let pos = self.seq.len() as u32;
            if pos + k + 2 > self.m.opts.ctx {
                run.end = End::Context;
                return Ok(());
            }
            let r = Mtp::round(&mut self.m, a, pos, k, &mut run.spec, pol)?;
            // Spalten 0..kept sind eingespeist; behalten wird bis zum ersten Ende
            let mut kept = 0usize;
            let mut go = !r.dead;
            for &e in &r.emit {
                kept += 1;
                if !self.emit(e, max, eos, pol, sink, run) {
                    go = false;
                    break;
                }
            }
            if r.dead {
                run.end = End::Dead;
            }
            // eingespeist: a und die behaltenen Entwürfe = Spalten 0..kept-1 (mindestens Spalte 0)
            let cols = kept.max(1) as u32;
            self.seq.push(a);
            self.seq.extend_from_slice(&r.emit[..cols as usize - 1]);
            if !go {
                if cols - 1 < k {
                    t.rollback_to(&mut self.m, cols - 1)?;
                }
                return Ok(());
            }
            let emit = &r.emit[..cols as usize];
            let knext = t.next_draft(k, cols - 1, &mut ema);
            t.advance(&mut self.m, emit, pos, k, knext)?;
            k = knext;
            a = emit[emit.len() - 1];
        }
    }
}

/// Entwürfe der ersten Runde (anpassbar: klein anfangen)
fn first_k(t: &Mtp) -> u32 {
    if t.adaptive {
        t.k.min(2)
    } else {
        t.k
    }
}

fn region(size: u64) -> CopyRegion {
    CopyRegion {
        src_offset: 0,
        dst_offset: 0,
        size,
    }
}

/// Zahl der Hauptschichten (block_count - nextn_predict_layers)
fn n_main(g: &Gguf) -> u64 {
    let bc = g.arch_u64("block_count").unwrap_or(0);
    bc - g.arch_u64("nextn_predict_layers").unwrap_or(0).min(bc)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn der_prompt_kommt_in_ganzen_bloecken() {
        assert_eq!(ASK_EVERY % MAXN as usize, 0);
        let all: Vec<_> = pieces(5, 2 * ASK_EVERY + 6).collect();
        let e = ASK_EVERY;
        assert_eq!(all, [(5, 5 + e), (5 + e, 5 + 2 * e), (5 + 2 * e, 6 + 2 * e)]);
        assert_eq!(pieces(7, 7).count(), 0);
    }

    /// OFFEN-PLAN 7.35 (c), ohne Grafikgerät: gefragt wird vor jedem Stück, nach einem Nein wird
    /// nichts mehr eingelesen, ein Fehler kommt durch.
    #[test]
    fn wer_nicht_mehr_wartet_beendet_das_einlesen_vor_dem_naechsten_stueck() {
        let mut fed = vec![];
        let mut asked = 0;
        let mut twice = || {
            asked += 1;
            asked <= 2
        };
        let end = 5 * ASK_EVERY;
        let run: Result<_, ()> = in_pieces((0, end), 0, &mut twice, |a, b| {
            fed.push((a, b));
            Ok(b)
        });
        assert_eq!(run, Ok(None));
        assert_eq!(fed, [(0, ASK_EVERY), (ASK_EVERY, 2 * ASK_EVERY)]);
        assert_eq!(asked, 3);
        let all: Result<_, ()> = in_pieces((0, end), 0, &mut || true, |_, b| Ok(b));
        assert_eq!(all, Ok(Some(end)));
        let bad: Result<Option<usize>, _> = in_pieces((0, end), 0, &mut || true, |_, _| Err("x"));
        assert_eq!(bad, Err("x"));
    }
}
