//! Bausteine der Spekulation für den Dienst (`gpu::stream`): Prefill ab beliebiger Position, eine Prüfrunde
//! mit Wächter (Grammatik) und der Schritt danach. Ausgabe bleibt greedy-identisch: ein Token, das der Wächter
//! nicht zulässt, ersetzt das beste zugelassene aus den Logits derselben Spalte – genau das, was greedy mit
//! Grammatik ohne Entwurf gewählt hätte; die Zustände springen auf diese Spalte zurück.

use super::*;
use crate::gpu::stream::Policy;

/// Ergebnis einer Prüfrunde: ausgegebene Token (das letzte ist noch nicht eingespeist) und ob ein Token
/// aus den Logits gewählt werden musste, aber keines zugelassen war
pub struct Round {
    pub emit: Vec<u32>,
    pub dead: bool,
}

impl Mtp {
    /// Prompt-Teil `prompt[from..to]` einspeisen (Hauptmodell ab Position `from`, MTP-Block um eins versetzt).
    /// Liefert das Argmax nach dem letzten Prompt-Token (nur aussagekräftig, wenn `to == prompt.len()`) und,
    /// wenn `keep` es nicht annimmt, die Logits dazu (vor dem MTP-Block gelesen: der schreibt denselben Puffer).
    pub(crate) fn prefill_span(
        &mut self,
        m: &mut GpuModel,
        prompt: &[u32],
        (from, to): (usize, usize),
        k: u32,
        keep: &dyn Fn(u32) -> bool,
    ) -> VkResult<(u32, Option<Vec<f32>>)> {
        m.b.io.st.write(0, &[from as u32])?;
        let span = &prompt[from..to];
        let nb = span.len().div_ceil(MAXN as usize);
        let mut first = 0;
        let mut logits = None;
        for (i, ch) in span.chunks(MAXN as usize).enumerate() {
            let p0 = from + i * MAXN as usize;
            let last = i + 1 == nb && to == prompt.len();
            m.b.io.tok.write(0, ch)?;
            let out = if last { Out::Last } else { Out::None };
            m.run(Key {
                n: ch.len() as u32,
                out,
                adv: ADV_POS | ADV_HM | ADV_VOUT,
                reps: 1,
            })?;
            let next = if last {
                m.b.io.vout.read::<u32>(0, 1)?[0]
            } else {
                prompt[p0 + ch.len()]
            };
            if last && !keep(next) {
                logits = Some(m.logits(0)?);
            }
            first = next;
            let mut mt: Vec<u32> = ch[1..].to_vec();
            mt.push(next);
            self.mtok.write(0, &mt)?;
            m.b.io.st.write(8, &[p0 as u32 + 1])?;
            self.run(m, ch.len() as u32, if last { k - 1 } else { 0 }, None)?;
        }
        Ok((first, logits))
    }

    /// Eine Prüfrunde: [a, d1..dk] durch das Hauptmodell, Wächter über die ausgegebenen Token.
    pub(crate) fn round(
        m: &mut GpuModel,
        a: u32,
        pos: u32,
        k: u32,
        st: &mut SpecStats,
        pol: &mut dyn Policy,
    ) -> VkResult<Round> {
        let (mut emit, _) = Self::verify(m, a, pos, k, st)?;
        for i in 0..emit.len() {
            // die Token davor sind noch nicht angenommen: der Wächter prüft nach ihnen
            if pol.allows_after(&emit[..i], emit[i]) {
                continue;
            }
            // der zweistufige Kopf laesst nur Naeherungen zurueck
            m.full_head(k + 1)?;
            // Spalte i hat die Logits für die Stelle von emit[i]
            let logits = m.logits(i as u32)?;
            emit.truncate(i);
            return Ok(match pol.choose_after(&emit, &logits) {
                Some(t) => {
                    emit.push(t);
                    Round { emit, dead: false }
                }
                None => Round { emit, dead: true },
            });
        }
        Ok(Round { emit, dead: false })
    }

    /// Nach einer Runde mit `kept` behaltenen Token (Spalten 0..kept eingespeist, das letzte ausgegebene noch
    /// nicht): Zustände auf Spalte kept-1 zurück, MTP-Block über die behaltenen Positionen und neue Entwürfe.
    /// Liefert die Zahl der Entwürfe für die nächste Runde.
    pub(crate) fn advance(
        &mut self,
        m: &mut GpuModel,
        emit: &[u32],
        p_old: u32,
        k: u32,
        ema: &mut f64,
    ) -> VkResult<u32> {
        let acc = emit.len() as u32 - 1;
        self.mtok.write(0, emit)?;
        m.b.io.st.write(8, &[p_old + 1])?;
        let rb = (acc < k).then_some(acc);
        Ok(self.next_drafts(m, acc + 1, rb, (k, ema))?.0)
    }

    /// Nur zurückspringen (Ende der Erzeugung mitten in einer Runde): Zustände auf Spalte `c`
    pub(crate) fn rollback_to(&self, m: &mut GpuModel, c: u32) -> VkResult<()> {
        let mut r = m.ctx.recorder()?;
        r.begin()?;
        self.rec_rollback(m, &mut r, c)?;
        r.run()
    }
}
