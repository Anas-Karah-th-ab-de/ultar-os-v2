//! MTP-Spekulation (Agent C, Stufe 2): der MTP-Block blk.40 (`nextn.*`) entwirft k Token, das Hauptmodell
//! prueft sie als ein Block mit k+1 Spalten; Ausgabe ist greedy-identisch zum Verfahren ohne Entwurf.
//!
//! Rechnung des MTP-Blocks an Position q (Token t_q, normierter Endzustand h_{q-1} des Hauptmodells bzw. des
//! vorigen MTP-Schritts):  x = eh_proj · [enorm(emb(t_q)) | hnorm(h_{q-1})];  x = Schicht(x) (volle Attention mit
//! eigenem KV-Platz + MoE);  h_q = shared_head_norm(x);  Entwurf t_{q+1} = argmax(output · h_q).
//! (Reihenfolge [Embedding | Zustand] wie Qwen3-Next-MTP; die Normgewichte liegen in der GGUF wie alle anderen
//! Normen schon mit +1 vor.)
//!
//! Ablauf je Runde (Hauptposition P, letzter ausgegebener Token a, Entwuerfe d1..dk in tok[1..k]):
//! 1. Pruefblock tok[0..k] = [a, d1..dk] an P..P+k: Zustaende je Spalte sichern, Argmax je Spalte → vout,
//!    normierte Endzustaende → hm.
//! 2. Prozessor: m = Anzahl fuehrender Treffer d_j == vout[j-1]; Ausgabe d1..dm, vout[m]; P' = P + m + 1.
//! 3. Ein Befehlspuffer: Ruecksprung der Conv-/DeltaNet-Zustaende auf Spalte m (falls m < k), MTP-Block ueber die
//!    m+1 angenommenen Positionen P+1..P' (Token d1..dm, vout[m]; Zustaende hm[0..m]) → d1' nach tok[1], dann
//!    k-1 Einzelschritte → tok[2..k].
//!
//! Qwen4 (`qwen4exp`): eigener Block mit Hyper-Connections (`model::q4::mtp`); h ist dort der breite
//! Residualstrom (4·D je Spalte), der Kopf geht ueber den HC-Mischer `nextn.hc_head_*`.

use std::collections::HashMap;
use std::time::Instant;

use super::cli::{self, Res};
use super::model::{
    GpuModel, Key, LayerW, Out, Q4Mtp, ADV_HM, ADV_POS, ADV_SKIP, ADV_SNAP, ADV_VOUT, MAXN, SNAPN,
    WIDE,
    VOLL,
};
use crate::tokenizer::Tokenizer;
use crate::vk::{Buffer, CopyRegion, MemKind, Recorder, VkError, VkResult, WRef, Weights};

mod arbench;
mod serve;
mod tool;
pub use arbench::arbench_cli;
pub use tool::{cli, vocab_cli};

const D: u32 = 2048;

/// Zaehler einer Spekulationsfolge
#[derive(Default, Debug, Clone)]
pub struct SpecStats {
    pub rounds: u64,
    pub drafted: u64,
    pub accepted: u64,
    /// Haeufigkeit je Anzahl angenommener Entwuerfe (0..=k)
    pub hist: Vec<u64>,
    /// Grafikzeit Pruefbloecke / MTP-Befehlspuffer (ms, Summe)
    pub ms_verify: f64,
    pub ms_mtp: f64,
    /// Pruefbloecke, bei denen der zweistufige Kopf nicht reichte (voller Kopf nachgerechnet)
    pub full_heads: u64,
    /// Profil der Pruefbloecke (ms je Abschnitt, Summe; nur mit --profile)
    pub prof: Vec<(&'static str, f64)>,
}

/// MTP-Block mit einer Schicht und `shared_head_norm` (Qwen3.5/3-Next)
struct StdBlock {
    layer: LayerW,
    eh: WRef,
    enorm: WRef,
    hnorm: WRef,
    shn: WRef,
}

/// Gewichte des MTP-Blocks je Modellart
enum Block {
    Std(Box<StdBlock>),
    Q4(Box<Q4Mtp>),
}

pub struct Mtp {
    blk: Block,
    pub k: u32,
    /// Zeilen des Ausgabekopfs fuer Entwuerfe (Teilvokabular moeglich, Pruefung immer voll)
    pub head_rows: u32,
    mtok: Buffer,
    /// breiteste Prompt-Bloecke, die auch durch den MTP-Block gehen
    cols: u32,
    recs: HashMap<(u32, u32, Option<u32>), Recorder>,
    /// Entwurfskopf ueber ein Teilvokabular: kompakte Zeilen, Index → Token-ID, Matrix
    sub: Option<(Buffer, Buffer, WRef)>,
    /// k je Runde anpassen (1..=k), Start 2
    pub adaptive: bool,
    /// Entwurfslaenge nach der Sicherheit der Entwuerfe (0..=k) statt nach dem gleitenden Mittel; nur mit `adaptive`
    pub gate: Option<Gate>,
    /// Sicherheit je Entwurf der laufenden Runde (f32)
    conf: Buffer,
}

/// Schwellen fuer das Produkt der Entwurfs-Sicherheiten (geschaetzte Wahrscheinlichkeit, dass alle Entwuerfe bis
/// hier angenommen werden). Verlustfrei: sie aendern nur, wie viele Entwuerfe geprueft werden.
#[derive(Clone, Copy, Debug)]
pub struct Gate {
    /// weiter entwerfen, solange das Produkt mindestens so gross ist
    pub draft: f32,
    /// einen vorhandenen Entwurf pruefen lassen, wenn das Produkt mindestens so gross ist
    pub verify: f32,
}

/// Schwellen im Dienst (gemessen 23.12.2026, GTi15 Ultra, sieben arabische Texte; `arbench`)
pub const GATE: Gate = Gate {
    draft: 0.45,
    verify: 0.3,
};

/// Teilvokabular-Datei (u32 LE Token-IDs) lesen
pub fn read_subset(path: &str) -> std::io::Result<Vec<u32>> {
    let raw = std::fs::read(path)?;
    Ok(raw
        .chunks_exact(4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect())
}

fn wget(m: &GpuModel, w: &Weights, name: &str) -> VkResult<WRef> {
    w.get(m.g, name)
        .ok_or_else(|| VkError(format!("Tensor {name} fehlt")))
}

impl Mtp {
    pub fn new(m: &GpuModel, w: &Weights, k: u32, head_rows: u32) -> VkResult<Mtp> {
        if k == 0 || k + 1 > SNAPN {
            return Err(VkError(format!("k muss in 1..{} liegen", SNAPN - 1)));
        }
        let il = m.layers.len();
        let p = format!("blk.{il}.nextn.");
        let blk = match m.io.q4 {
            Some(_) => Block::Q4(Box::new(Q4Mtp::new(m, w)?)),
            None => Block::Std(Box::new(StdBlock {
                layer: m.mtp_layer(w, il)?,
                eh: wget(m, w, &format!("{p}eh_proj.weight"))?,
                enorm: wget(m, w, &format!("{p}enorm.weight"))?,
                hnorm: wget(m, w, &format!("{p}hnorm.weight"))?,
                shn: wget(m, w, &format!("{p}shared_head_norm.weight"))?,
            })),
        };
        let cols = match &blk {
            Block::Std(b) => m.cols_with(&b.layer),
            Block::Q4(q) => m.cols_with(q.layer()),
        };
        Ok(Mtp {
            blk,
            k,
            head_rows: head_rows.clamp(1, m.n_vocab),
            mtok: m.ctx.buffer(cols as u64 * 4, MemKind::Device)?,
            cols,
            recs: HashMap::new(),
            sub: None,
            adaptive: false,
            gate: None,
            conf: m.ctx.buffer(MAXN as u64 * 4, MemKind::Device)?,
        })
    }

    /// Entwurfskopf auf die Zeilen `ids` beschraenken (kompakte Kopie der Ausgabematrix, ~ids·Zeilenbytes).
    /// Die Pruefung rechnet weiter mit dem vollen Kopf → Ausgabe unveraendert.
    pub fn set_subset(&mut self, m: &GpuModel, ids: &[u32]) -> VkResult<()> {
        let t =
            m.g.tensor("output.weight")
                .ok_or_else(|| VkError("output.weight fehlt".into()))?;
        let data = m.g.data(t);
        let rb = m.output.row_bytes as usize;
        let mut rows = Vec::with_capacity(ids.len() * rb);
        for &id in ids {
            let o = id as usize * rb;
            rows.extend_from_slice(&data[o..o + rb]);
        }
        let rbuf = m.ctx.buffer(rows.len() as u64, MemKind::Device)?;
        rbuf.write(0, &rows)?;
        let tbuf = m.ctx.buffer(ids.len() as u64 * 4, MemKind::Device)?;
        tbuf.write(0, ids)?;
        let w = WRef {
            addr: rbuf.addr,
            ty: m.output.ty,
            ne: [m.output.ne[0], ids.len() as u64, 1],
            row_bytes: rb as u64,
            n_bytes: rows.len() as u64,
        };
        self.sub = Some((rbuf, tbuf, w));
        self.recs.clear();
        Ok(())
    }

    /// MTP-Block ueber n Spalten: Token aus `ids`, Zustaende h (Abstand D), Position st[2]; Entwurf → `dst`,
    /// normierter Ausgang der letzten Spalte → hmtp; st[2] += n
    fn rec_block(
        &self,
        m: &GpuModel,
        rec: &mut Recorder,
        ids: u64,
        h: u64,
        n: u32,
        dst: u64,
    ) -> VkResult<()> {
        let sb = match &self.blk {
            Block::Std(sb) => sb,
            Block::Q4(q) => {
                let sub = self.sub.as_ref().map(|(_, t, w)| (w, t.addr));
                return m.rec_q4_mtp(rec, q, ids, h, n, dst, sub, self.head_rows);
            }
        };
        let mpos = m.b.io.st.addr + 8;
        Self::rec_input(sb, m, rec, ids, h, n)?;
        m.rec_layer(rec, &sb.layer, n, mpos, false)?;
        self.rec_output(sb, m, rec, n, dst, mpos)
    }

    /// Eingang des MTP-Blocks: Embedding, beide Normen nebeneinander, Projektion eh → x
    fn rec_input(
        sb: &StdBlock,
        m: &GpuModel,
        rec: &mut Recorder,
        ids: u64,
        h: u64,
        n: u32,
    ) -> VkResult<()> {
        let (k, b, eps) = (&m.k, &m.b, m.eps);
        rec.mark("MTP");
        k.embed(rec, &m.io.emb, ids, b.act.x.addr, D, n)?;
        rec.barrier();
        let cat = b.act.o.addr;
        k.rmsnorm(
            rec,
            b.act.x.addr,
            D,
            Some((sb.enorm.addr, D)),
            cat,
            2 * D,
            D,
            n,
            eps,
        )?;
        k.rmsnorm(
            rec,
            h,
            D,
            Some((sb.hnorm.addr, D)),
            cat + D as u64 * 4,
            2 * D,
            D,
            n,
            eps,
        )?;
        rec.barrier();
        m.mv(rec, &sb.eh, cat, 2 * D, None, b.act.x.addr, D, n, false)?;
        rec.barrier();
        Ok(())
    }

    /// Ausgang des MTP-Blocks: hmtp aus der letzten Spalte, Entwurfskopf → `dst`, Positionszaehler
    fn rec_output(
        &self,
        sb: &StdBlock,
        m: &GpuModel,
        rec: &mut Recorder,
        n: u32,
        dst: u64,
        mpos: u64,
    ) -> VkResult<()> {
        let b = &m.b;
        rec.mark("MTP");
        let xl = b.act.x.addr + ((n - 1) * D) as u64 * 4;
        Self::rec_hmtp(sb, m, rec, xl)?;
        match &self.sub {
            Some((_, table, w)) => {
                m.rec_head_ex(rec, xl, &sb.shn, w, 1, w.ne[1] as u32, dst)?;
                m.s.map_id(rec, dst, table.addr)?;
                rec.barrier();
            }
            None => m.rec_head_ex(rec, xl, &sb.shn, &m.output, 1, self.head_rows, dst)?,
        }
        rec.mark("MTP");
        m.s.advance(
            rec,
            mpos,
            b.io.tok.addr,
            b.io.out_ids.addr,
            b.io.acc.addr,
            n,
            0,
        )?;
        rec.barrier();
        Ok(())
    }

    /// normierter (oder roher) Ausgang der letzten Spalte → hmtp
    fn rec_hmtp(sb: &StdBlock, m: &GpuModel, rec: &mut Recorder, xl: u64) -> VkResult<()> {
        let (k, b, eps) = (&m.k, &m.b, m.eps);
        if super::model::mtp_h_raw() {
            k.eltwise(
                rec,
                crate::vk::EltOp::Copy,
                xl,
                D,
                0,
                0,
                0,
                b.io.hmtp.addr,
                D,
                D,
                1,
                0.0,
            )?;
        } else {
            k.rmsnorm(
                rec,
                xl,
                D,
                Some((sb.shn.addr, D)),
                b.io.hmtp.addr,
                D,
                D,
                1,
                eps,
            )?;
        }
        Ok(())
    }

    /// Conv-/DeltaNet-Zustaende aller linearen Schichten (bei Qwen4 auch den Verlauf der N-Gramm-Conv) auf
    /// die Sicherung der Spalte c setzen
    fn rec_rollback(&self, m: &GpuModel, rec: &mut Recorder, c: u32) -> VkResult<()> {
        let b = &m.b;
        let (Some(ch), Some(sh)) = (b.mem.conv_hist.as_ref(), b.mem.ssm_hist.as_ref()) else {
            return Err(VkError("Sicherung der Zustaende fehlt".into()));
        };
        let (n_lin, _) = m.n_layers();
        let cb = (b.mem.conv.size / n_lin).min(8192 * 12);
        let sb = b.mem.ssm.size / n_lin;
        let mut regs_c = vec![];
        let mut regs_s = vec![];
        for s in 0..n_lin {
            regs_c.push(CopyRegion {
                src_offset: GpuModel::hist_off(s, c, true),
                dst_offset: s * cb,
                size: cb,
            });
            regs_s.push(CopyRegion {
                src_offset: GpuModel::hist_off(s, c, false),
                dst_offset: s * sb,
                size: sb,
            });
        }
        rec.mark("Ruecksprung");
        rec.copy(ch, &b.mem.conv, &regs_c)?;
        rec.copy(sh, &b.mem.ssm, &regs_s)?;
        m.rec_ple_rollback(rec, c)?;
        rec.barrier();
        Ok(())
    }

    /// Befehlspuffer: [Ruecksprung] + MTP-Block (n Spalten aus mtok/hm) + `ndraft` Einzelschritte
    fn run(&mut self, m: &mut GpuModel, n: u32, ndraft: u32, rb: Option<u32>) -> VkResult<()> {
        let key = (n, ndraft, rb);
        // Reste eines Prompts haben fast jedes Mal eine andere Breite: nur die letzte bleibt aufgehoben
        let keep = |w: u32| w <= SNAPN || w == WIDE || w == n;
        self.recs.retain(|k, _| keep(k.0));
        let mut rec = match self.recs.remove(&key) {
            Some(r) => r,
            None => {
                let mut r = m.ctx.recorder()?;
                r.begin()?;
                r.timestamp();
                if let Some(c) = rb {
                    self.rec_rollback(m, &mut r, c)?;
                }
                let tok = m.b.io.tok.addr;
                self.rec_block(m, &mut r, self.mtok.addr, m.b.act.hm.addr, n, tok + 4)?;
                if self.gate.is_some() {
                    self.rec_conf(m, &mut r, 0)?;
                }
                for j in 1..=ndraft {
                    self.rec_step(m, &mut r, j)?;
                }
                r.timestamp();
                r.end()?;
                r
            }
        };
        let res = m.submit_wait(&mut rec);
        self.recs.insert(key, rec);
        res
    }

    /// Einzelschritt des MTP-Blocks: Entwurf j (tok[j]) → Entwurf j+1
    fn rec_step(&self, m: &GpuModel, rec: &mut Recorder, j: u32) -> VkResult<()> {
        let t = m.b.io.tok.addr + 4 * j as u64;
        self.rec_block(m, rec, t, m.b.io.hmtp.addr, 1, t + 4)?;
        if self.gate.is_some() {
            self.rec_conf(m, rec, j)?;
        }
        Ok(())
    }

    /// Sicherheit des letzten Entwurfs (Logits des Entwurfskopfs liegen noch in `logits`) → conf[j]
    fn rec_conf(&self, m: &GpuModel, rec: &mut Recorder, j: u32) -> VkResult<()> {
        let rows = match &self.sub {
            Some((_, _, w)) => w.ne[1] as u32,
            None => self.head_rows,
        };
        let io = &m.b.io;
        let dst = self.conf.addr + 4 * j as u64;
        m.k.confidence(rec, io.logits.addr, rows, io.scratch.addr, dst)?;
        rec.barrier();
        Ok(())
    }

    /// Entwurf j+1 als eigener Befehlspuffer (Schluessel n = 0)
    fn run_step(&mut self, m: &mut GpuModel, j: u32) -> VkResult<()> {
        let key = (0, j, None);
        let mut rec = match self.recs.remove(&key) {
            Some(r) => r,
            None => {
                let mut r = m.ctx.recorder()?;
                r.begin()?;
                r.timestamp();
                self.rec_step(m, &mut r, j)?;
                r.timestamp();
                r.end()?;
                r
            }
        };
        let res = m.submit_wait(&mut rec);
        self.recs.insert(key, rec);
        res
    }

    /// Nach einer Pruefrunde: Ruecksprung, MTP-Block ueber die n behaltenen Spalten und neue Entwuerfe. Liefert die
    /// Zahl der Entwuerfe fuer die naechste Runde und die Grafikzeit (ms).
    fn next_drafts(
        &mut self,
        m: &mut GpuModel,
        n: u32,
        rb: Option<u32>,
        (k, ema): (u32, &mut f64),
    ) -> VkResult<(u32, f64)> {
        let Some(g) = self.gate.filter(|_| self.adaptive) else {
            let knext = self.next_k(k, n - 1, ema);
            self.run(m, n, knext - 1, rb)?;
            return Ok((knext, m.last_gpu_ms));
        };
        self.run(m, n, 0, rb)?;
        let mut ms = m.last_gpu_ms;
        let mut p = self.conf.read::<f32>(0, 1)?[0];
        let mut keep = 0;
        for j in 1..=self.k {
            if p < g.verify {
                break;
            }
            keep = j;
            if j == self.k || p < g.draft {
                break;
            }
            self.run_step(m, j)?;
            ms += m.last_gpu_ms;
            p *= self.conf.read::<f32>(j as usize * 4, 1)?[0];
        }
        Ok((keep, ms))
    }

    /// Greedy erzeugen mit Entwurf: Prompt → n Token (inkl. erstem), Zeiten (Prompt s, Erzeugen s)
    pub fn generate(
        &mut self,
        m: &mut GpuModel,
        prompt: &[u32],
        n: u32,
        eos: &[u32],
    ) -> VkResult<(Vec<u32>, f64, f64, SpecStats)> {
        let kmax = self.k;
        let mut k = if self.adaptive { kmax.min(2) } else { kmax };
        let mut ema = 1.0f64;
        let mut st = SpecStats {
            hist: vec![0; kmax as usize + 1],
            ..Default::default()
        };
        m.reset()?;
        let t0 = Instant::now();
        let first = self.prefill(m, prompt, k)?;
        let tp = t0.elapsed().as_secs_f64();
        let t1 = Instant::now();
        let mut out = vec![first];
        let mut pos = prompt.len() as u32;
        let mut a = first;
        while (out.len() as u32) < n && !eos.contains(&a) {
            if pos + k + 1 >= m.opts.ctx {
                return Err(VkError("Kontext zu lang".into()));
            }
            let (emit, acc) = Self::verify(m, a, pos, k, &mut st)?;
            let p_old = pos;
            pos += acc as u32 + 1;
            a = emit[acc];
            out.extend_from_slice(&emit);
            if emit.iter().any(|t| eos.contains(t)) || out.len() as u32 >= n {
                break;
            }
            self.mtok.write(0, &emit)?;
            m.b.io.st.write(8, &[p_old + 1])?;
            let rb = if (acc as u32) < k {
                Some(acc as u32)
            } else {
                None
            };
            let (knext, ms) = self.next_drafts(m, acc as u32 + 1, rb, (k, &mut ema))?;
            k = knext;
            st.ms_mtp += ms;
        }
        let tg = t1.elapsed().as_secs_f64();
        if let Some(p) = out.iter().position(|t| eos.contains(t)) {
            out.truncate(p + 1);
        }
        out.truncate(n as usize);
        Ok((out, tp, tg, st))
    }

    /// Prefill: Hauptblock (Endzustaende → hm), dann MTP-Block ueber dieselben Positionen um eins versetzt;
    /// liefert den ersten erzeugten Token
    fn prefill(&mut self, m: &mut GpuModel, prompt: &[u32], k: u32) -> VkResult<u32> {
        let (mut first, mut p0) = (0, 0u32);
        for ch in m.blocks(prompt, self.cols) {
            let n = ch.len() as u32;
            let last = (p0 + n) as usize == prompt.len();
            m.b.io.tok.write(0, ch)?;
            m.run(Key {
                n,
                out: if last { Out::Last } else { Out::None },
                adv: ADV_POS | ADV_HM | ADV_VOUT,
                reps: 1,
            })?;
            let next = if last {
                m.b.io.vout.read::<u32>(0, 1)?[0]
            } else {
                prompt[(p0 + n) as usize]
            };
            first = next;
            self.mtok.write(0, &[&ch[1..], &[next]].concat())?;
            m.b.io.st.write(8, &[p0 + 1])?;
            self.run(m, n, if last { k - 1 } else { 0 }, None)?;
            p0 += n;
        }
        Ok(first)
    }

    /// Pruefschritt: Token a und k Entwuerfe durch das Hauptmodell; liefert die ausgegebenen Token
    /// (angenommene Entwuerfe + Pruefergebnis) und die Zahl der angenommenen Entwuerfe
    fn verify(
        m: &mut GpuModel,
        a: u32,
        pos: u32,
        k: u32,
        st: &mut SpecStats,
    ) -> VkResult<(Vec<u32>, usize)> {
        m.b.io.tok.write(0, &[a])?;
        m.b.io.st.write(0, &[pos])?;
        m.run(Key {
            n: k + 1,
            out: Out::All,
            adv: ADV_SKIP | ADV_VOUT | ADV_SNAP | ADV_HM,
            reps: 1,
        })?;
        st.ms_verify += m.last_gpu_ms;
        for (l, t) in &m.last_profile {
            match st.prof.iter_mut().find(|(a, _)| a == l) {
                Some(e) => e.1 += t,
                None => st.prof.push((l, *t)),
            }
        }
        let drafts: Vec<u32> = match k {
            0 => vec![],
            _ => m.b.io.tok.read(4, k as usize)?,
        };
        let mut ver: Vec<u32> = m.b.io.vout.read(0, k as usize + 1)?;
        if ver.contains(&VOLL) {
            st.full_heads += 1;
            m.full_head(k + 1)?;
            ver = m.b.io.vout.read(0, k as usize + 1)?;
        }
        let mut acc = 0usize;
        while acc < k as usize && drafts[acc] == ver[acc] {
            acc += 1;
        }
        st.rounds += 1;
        st.drafted += k as u64;
        st.accepted += acc as u64;
        st.hist[acc] += 1;
        let mut emit: Vec<u32> = drafts[..acc].to_vec();
        emit.push(ver[acc]);
        Ok((emit, acc))
    }

    /// anpassbares k (verlustfrei, nur die Zahl der Entwuerfe aendert sich): alles angenommen → k+1,
    /// sonst gleitendes Mittel der angenommenen Entwuerfe + 1
    fn next_k(&self, k: u32, acc: u32, ema: &mut f64) -> u32 {
        *ema = 0.5 * *ema + 0.5 * acc as f64;
        if !self.adaptive {
            k
        } else if acc == k {
            (k + 1).min(self.k)
        } else {
            ((ema.floor() as u32) + 1).clamp(1, self.k)
        }
    }
}
