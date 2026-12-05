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

use std::collections::HashMap;
use std::time::Instant;

use super::cli::{self, Res};
use super::model::{
    GpuModel, Key, LayerW, Out, ADV_HM, ADV_POS, ADV_SKIP, ADV_SNAP, ADV_VOUT, MAXN, SNAPN,
};
use crate::tokenizer::Tokenizer;
use crate::vk::{Buffer, CopyRegion, MemKind, Recorder, VkError, VkResult, WRef, Weights};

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
    /// Profil der Pruefbloecke (ms je Abschnitt, Summe; nur mit --profile)
    pub prof: Vec<(&'static str, f64)>,
}

pub struct Mtp {
    layer: LayerW,
    eh: WRef,
    enorm: WRef,
    hnorm: WRef,
    shn: WRef,
    pub k: u32,
    /// Zeilen des Ausgabekopfs fuer Entwuerfe (Teilvokabular moeglich, Pruefung immer voll)
    pub head_rows: u32,
    mtok: Buffer,
    recs: HashMap<(u32, u32, Option<u32>), Recorder>,
    /// Entwurfskopf ueber ein Teilvokabular: kompakte Zeilen, Index → Token-ID, Matrix
    sub: Option<(Buffer, Buffer, WRef)>,
    /// k je Runde anpassen (1..=k), Start 2
    pub adaptive: bool,
}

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
        Ok(Mtp {
            layer: m.mtp_layer(w, il)?,
            eh: wget(m, w, &format!("{p}eh_proj.weight"))?,
            enorm: wget(m, w, &format!("{p}enorm.weight"))?,
            hnorm: wget(m, w, &format!("{p}hnorm.weight"))?,
            shn: wget(m, w, &format!("{p}shared_head_norm.weight"))?,
            k,
            head_rows: head_rows.clamp(1, m.n_vocab),
            mtok: m.ctx.buffer(MAXN as u64 * 4, MemKind::Device)?,
            recs: HashMap::new(),
            sub: None,
            adaptive: false,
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
        let (k, b, eps) = (&m.k, &m.b, m.eps);
        let mpos = b.io.st.addr + 8;
        rec.mark("MTP");
        k.embed(rec, &m.io.emb, ids, b.act.x.addr, D, n)?;
        rec.barrier();
        let cat = b.act.o.addr;
        k.rmsnorm(
            rec,
            b.act.x.addr,
            D,
            Some((self.enorm.addr, D)),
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
            Some((self.hnorm.addr, D)),
            cat + D as u64 * 4,
            2 * D,
            D,
            n,
            eps,
        )?;
        rec.barrier();
        m.mv(rec, &self.eh, cat, 2 * D, None, b.act.x.addr, D, n, false)?;
        rec.barrier();
        m.rec_layer(rec, &self.layer, n, mpos, false)?;
        rec.mark("MTP");
        let xl = b.act.x.addr + ((n - 1) * D) as u64 * 4;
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
                Some((self.shn.addr, D)),
                b.io.hmtp.addr,
                D,
                D,
                1,
                eps,
            )?;
        }
        match &self.sub {
            Some((_, table, w)) => {
                m.rec_head_ex(rec, xl, &self.shn, w, 1, w.ne[1] as u32, dst)?;
                m.s.map_id(rec, dst, table.addr)?;
                rec.barrier();
            }
            None => m.rec_head_ex(rec, xl, &self.shn, &m.output, 1, self.head_rows, dst)?,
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

    /// Conv-/DeltaNet-Zustaende aller linearen Schichten auf die Sicherung der Spalte c setzen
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
        rec.barrier();
        Ok(())
    }

    /// Befehlspuffer: [Ruecksprung] + MTP-Block (n Spalten aus mtok/hm) + `ndraft` Einzelschritte
    fn run(&mut self, m: &mut GpuModel, n: u32, ndraft: u32, rb: Option<u32>) -> VkResult<()> {
        let key = (n, ndraft, rb);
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
                for j in 1..=ndraft {
                    self.rec_block(
                        m,
                        &mut r,
                        tok + 4 * j as u64,
                        m.b.io.hmtp.addr,
                        1,
                        tok + 4 * (j as u64 + 1),
                    )?;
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
        // Prefill: Hauptblock (Endzustaende → hm), dann MTP-Block ueber dieselben Positionen um eins versetzt
        let nb = prompt.len().div_ceil(MAXN as usize);
        let mut first = 0;
        for (i, ch) in prompt.chunks(MAXN as usize).enumerate() {
            let p0 = (i * MAXN as usize) as u32;
            let last = i + 1 == nb;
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
                prompt[p0 as usize + ch.len()]
            };
            first = next;
            let mut mt: Vec<u32> = ch[1..].to_vec();
            mt.push(next);
            self.mtok.write(0, &mt)?;
            m.b.io.st.write(8, &[p0 + 1])?;
            self.run(m, ch.len() as u32, if last { k - 1 } else { 0 }, None)?;
        }
        let tp = t0.elapsed().as_secs_f64();
        let t1 = Instant::now();
        let mut out = vec![first];
        let mut pos = prompt.len() as u32;
        let mut a = first;
        while (out.len() as u32) < n && !eos.contains(&a) {
            if pos + k + 1 >= m.opts.ctx {
                return Err(VkError("Kontext zu lang".into()));
            }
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
            let drafts: Vec<u32> = m.b.io.tok.read(4, k as usize)?;
            let ver: Vec<u32> = m.b.io.vout.read(0, k as usize + 1)?;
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
            let p_old = pos;
            pos += acc as u32 + 1;
            a = ver[acc];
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
            // anpassbares k (verlustfrei, nur die Zahl der Entwuerfe aendert sich): alles angenommen → k+1,
            // sonst gleitendes Mittel der angenommenen Entwuerfe + 1
            ema = 0.5 * ema + 0.5 * acc as f64;
            let knext = if !self.adaptive {
                k
            } else if acc as u32 == k {
                (k + 1).min(kmax)
            } else {
                ((ema.floor() as u32) + 1).clamp(1, kmax)
            };
            self.run(m, acc as u32 + 1, knext - 1, rb)?;
            k = knext;
            st.ms_mtp += m.last_gpu_ms;
        }
        let tg = t1.elapsed().as_secs_f64();
        if let Some(p) = out.iter().position(|t| eos.contains(t)) {
            out.truncate(p + 1);
        }
        out.truncate(n as usize);
        Ok((out, tp, tg, st))
    }
}

/// `spec <modell> <prompt|@datei> <n> [--chat] [--k 1,2,3] [--vocab R] [--runs R]`: MTP-Spekulation, Vergleich mit
/// dem Verfahren ohne Entwurf (Token muessen gleich sein), t/s und Annahmequote je k
pub fn cli(args: &[String]) -> Res {
    let (ctx, g, w, _) = cli::load(std::path::Path::new(&args[0]))?;
    let tok = Tokenizer::from_gguf(&g)?;
    let mut text = match args[1].strip_prefix('@') {
        Some(p) => std::fs::read_to_string(p)?,
        None => args[1].clone(),
    };
    if cli::flag(args, "--chat") {
        text = crate::tokenizer::chatml(
            &[crate::tokenizer::ChatMsg {
                role: "user",
                content: &text,
            }],
            true,
            false,
        );
    }
    let ids = tok.encode(&text, true);
    let n: u32 = args[2].parse()?;
    let mut o = cli::opts(args);
    o.snapshots = true;
    let mut m = GpuModel::new(&ctx, &g, &w, o)?;
    let eos = super::run::eos_ids(&g, &tok);
    let runs: usize = cli::value(args, "--runs", 1usize);
    // Bezug ohne Entwurf
    let mut base = vec![];
    let mut tbase = vec![];
    for _ in 0..runs.max(1) {
        let (out, _, tg) = super::run::generate(&mut m, &ids, n, 16, 1, &eos)?;
        tbase.push((out.len().max(2) - 1) as f64 / tg);
        base = out;
    }
    let (mb, _) = super::run::mean_sd(&tbase);
    println!("ohne Entwurf: {} Token, {mb:.2} t/s", base.len());
    let ks: Vec<u32> = cli::value(args, "--k", String::from("1,2,3,4"))
        .split(',')
        .filter_map(|s| s.parse().ok())
        .collect();
    let mut rows: u32 = cli::value(args, "--vocab", m.n_vocab);
    let subset: String = cli::value(args, "--subset", String::new());
    let sub_ids = if subset.is_empty() {
        None
    } else {
        Some(read_subset(&subset)?)
    };
    if let Some(s) = &sub_ids {
        rows = s.len() as u32;
    }
    for k in ks {
        let mut mtp = Mtp::new(&m, &w, k, rows)?;
        if let Some(s) = &sub_ids {
            mtp.set_subset(&m, s)?;
        }
        mtp.adaptive = cli::flag(args, "--adaptive");
        if mtp.adaptive {
            print!("(anpassbar, kmax) ");
        }
        let mut tps = vec![];
        let mut last = (vec![], SpecStats::default());
        for _ in 0..runs.max(1) {
            let (out, _, tg, st) = mtp.generate(&mut m, &ids, n, &eos)?;
            tps.push((out.len().max(2) - 1) as f64 / tg);
            last = (out, st);
        }
        let (out, st) = last;
        let same = out == base;
        let diff = out.iter().zip(&base).position(|(a, b)| a != b);
        let (mu, sd) = super::run::mean_sd(&tps);
        println!(
            "k={k} vocab={rows}: {mu:.2} ± {sd:.2} t/s, Runden {}, angenommen {}/{} ({:.1} %), Token je Runde {:.2}, Verteilung {:?}, Grafik je Runde Pruefung {:.1} ms + MTP {:.1} ms, gleich ohne Entwurf: {same}{}",
            st.rounds,
            st.accepted,
            st.drafted,
            100.0 * st.accepted as f64 / st.drafted.max(1) as f64,
            (st.accepted + st.rounds) as f64 / st.rounds.max(1) as f64,
            st.hist,
            st.ms_verify / st.rounds.max(1) as f64,
            st.ms_mtp / st.rounds.max(1) as f64,
            diff.map(|p| format!(" (erste Abweichung bei Token {p}, Laengen {}/{})", out.len(), base.len())).unwrap_or_default()
        );
        // Annahme je Entwurfsposition j: Anteil der Runden mit mindestens j angenommenen Entwuerfen,
        // bedingt auf j-1 angenommene
        let r = st.rounds.max(1) as f64;
        let ge = |j: usize| st.hist[j..].iter().sum::<u64>() as f64;
        let pos: Vec<String> = (1..=k as usize)
            .map(|j| format!("{:.0} %", 100.0 * ge(j) / ge(j - 1).max(1.0)))
            .collect();
        println!(
            "  Annahme je Position (bedingt): {}, mindestens j angenommen: {:?}",
            pos.join(" / "),
            (1..=k as usize)
                .map(|j| format!("{:.0} %", 100.0 * ge(j) / r))
                .collect::<Vec<_>>()
        );
        for (l, t) in &st.prof {
            println!(
                "  Pruefblock {l:<40} {:8.2} ms je Runde",
                t / st.rounds.max(1) as f64
            );
        }
        if !same && cli::flag(args, "-v") {
            println!("  spec: {:?}\n  base: {:?}", out, base);
        }
    }
    Ok(())
}

/// `vocab <modell> <ausgabe> <n> <dateien...>`: Token-Haeufigkeit ueber Textdateien, die n haeufigsten IDs
/// (u32 LE) fuer den Entwurfskopf (`spec --subset`); Abdeckung je Datei wird ausgegeben.
pub fn vocab_cli(args: &[String]) -> Res {
    let g = crate::gguf::Gguf::open(std::path::Path::new(&args[0]))?;
    let tok = Tokenizer::from_gguf(&g)?;
    let nv = g
        .tensor("token_embd.weight")
        .map(|t| t.dims[1] as usize)
        .unwrap_or(248_320);
    let n: usize = args[2].parse()?;
    let mut cnt = vec![0u64; nv];
    let mut per_file: Vec<(String, Vec<u32>)> = vec![];
    for f in &args[3..] {
        let Ok(t) = std::fs::read_to_string(f) else {
            continue;
        };
        let ids = tok.encode(&t, false);
        for &i in &ids {
            cnt[i as usize] += 1;
        }
        per_file.push((f.clone(), ids));
    }
    let mut order: Vec<usize> = (0..nv).collect();
    order.sort_by(|&a, &b| cnt[b].cmp(&cnt[a]).then(a.cmp(&b)));
    let mut sel: Vec<u32> = order[..n.min(nv)].iter().map(|&i| i as u32).collect();
    sel.sort_unstable();
    let total: u64 = cnt.iter().sum();
    let distinct = cnt.iter().filter(|&&c| c > 0).count();
    println!(
        "{} Dateien, {total} Token, {distinct} verschiedene; Auswahl {} IDs",
        per_file.len(),
        sel.len()
    );
    let bytes: Vec<u8> = sel.iter().flat_map(|v| v.to_le_bytes()).collect();
    std::fs::write(&args[1], bytes)?;
    Ok(())
}
