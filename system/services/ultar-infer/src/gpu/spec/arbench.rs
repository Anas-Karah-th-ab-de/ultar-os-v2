//! `arbench`: wiederholbare Messung der Erzeugung über einen Ordner mit Prompts (arabischer Satz:
//! `tools/prompts/arabisch`). Prefill und Erzeugen getrennt, gezählt werden nur echte Modell-Token; jede Ausgabe mit
//! Entwurf wird mit der ohne Entwurf verglichen.

use super::*;

/// Messwerte eines Laufs
struct Lauf {
    tg_tps: f64,
    pp_tps: f64,
    ttft: f64,
    gen_s: f64,
    gpu: f64,
}

/// Median, Minimum, Maximum, Standardabweichung
fn stats(v: &[f64]) -> (f64, f64, f64, f64) {
    let mut s = v.to_vec();
    s.sort_by(f64::total_cmp);
    let n = s.len();
    let med = if n % 2 == 1 {
        s[n / 2]
    } else {
        0.5 * (s[n / 2 - 1] + s[n / 2])
    };
    (med, s[0], s[n - 1], crate::gpu::run::mean_sd(v).1)
}

/// Verfahren: `ohne`, `mittel` (gleitendes Mittel) oder `d/v` (Schwellen [`Gate`]), jeweils `:k` für das höchste k
fn parse_mode(s: &str) -> Option<(u32, Option<Gate>)> {
    let (name, k) = s.split_once(':').unwrap_or((s, "4"));
    let k = k.parse().ok()?;
    match name.split_once('/') {
        Some((d, v)) => {
            let (draft, verify) = (d.parse().ok()?, v.parse().ok()?);
            Some((k, Some(Gate { draft, verify })))
        }
        None if name == "mittel" => Some((k, None)),
        _ => None,
    }
}

fn row(name: &str, mode: &str, n: usize, ls: &[Lauf], extra: &str) {
    let col = |f: fn(&Lauf) -> f64| stats(&ls.iter().map(f).collect::<Vec<_>>());
    let (d, lo, hi, sd) = col(|l| l.tg_tps);
    println!(
        "| {name} | {mode} | {n} | {d:.2} | {lo:.2} | {hi:.2} | {sd:.2} | {:.1} | {:.0} | {:.2} | {:.0} | {extra} |",
        col(|l| l.pp_tps).0,
        col(|l| l.ttft * 1e3).0,
        col(|l| l.gen_s).0,
        col(|l| l.gpu * 100.0).0,
    );
}

/// Klartext prüfen: Ersatzzeichen (beschädigtes UTF-8) und Anteil arabischer Buchstaben
fn text_check(t: &str) -> String {
    let bad = t.chars().filter(|&c| c == '\u{FFFD}').count();
    let al = t.chars().filter(|c| c.is_alphabetic()).count().max(1);
    let ar = t
        .chars()
        .filter(|&c| c.is_alphabetic() && ('\u{0600}'..='\u{06FF}').contains(&c))
        .count();
    format!("U+FFFD {bad}, arabisch {} %", 100 * ar / al)
}

/// Was ueber alle Prompts gleich bleibt
struct Bank<'a> {
    m: GpuModel<'a>,
    mtp: Mtp,
    eos: Vec<u32>,
    n: u32,
    runs: usize,
    /// Pause vor jedem gewerteten Lauf: unter Dauerlast bricht am GTi15 Ultra die Speicherbandbreite ein (gemessen
    /// 23.12.2026: 56 statt 80 GB/s), ohne Pause haengt das Ergebnis von der Reihenfolge ab
    pause: std::time::Duration,
}

/// Messung eines Verfahrens an einem Prompt
#[derive(Default)]
struct Reihe {
    laeufe: Vec<Lauf>,
    same: bool,
    last: SpecStats,
}

impl Reihe {
    /// Letzte Spalte der Tabelle
    fn extra(&self, entwurf: bool) -> String {
        let (same, st) = (self.same, &self.last);
        if !entwurf {
            return format!("gleich: {same}");
        }
        let rd = st.rounds.max(1) as f64;
        format!(
            "gleich: {same}; {:.2} Token/Runde, angenommen {}/{}, Pruefblock {:.1} + Entwurf {:.1} ms, voller Kopf {}x, {:?}",
            (st.accepted + st.rounds) as f64 / rd,
            st.accepted,
            st.drafted,
            st.ms_verify / rd,
            st.ms_mtp / rd,
            st.full_heads,
            st.hist
        )
    }
}

impl Bank<'_> {
    /// Die Ausgabe ohne Entwurf, an der jeder Lauf gemessen wird; `texte`: Ordner dafuer, leer: keiner
    fn plain(
        &mut self,
        name: &str,
        ids: &[u32],
        tok: &Tokenizer,
        texte: &str,
    ) -> Result<Vec<u32>, Box<dyn std::error::Error>> {
        let (base, _, _) = crate::gpu::run::generate(&mut self.m, ids, self.n, 16, 1, &self.eos)?;
        let text = tok.decode(&base, true);
        if !texte.is_empty() {
            std::fs::write(format!("{texte}/{name}.txt"), &text)?;
        }
        println!(
            "Prompt {name}: {} Token ein, {} Token / {} Zeichen aus, {}",
            ids.len(),
            base.len(),
            text.chars().count(),
            text_check(&text)
        );
        Ok(base)
    }

    /// Ein Vorlauf und `runs` gewertete Laeufe; `base` ist die Ausgabe ohne Entwurf
    fn measure(
        &mut self,
        ids: &[u32],
        base: &[u32],
        mode: &str,
    ) -> Result<Reihe, Box<dyn std::error::Error>> {
        let par = parse_mode(mode);
        if par.is_none() && mode != "ohne" {
            return Err(format!("unbekanntes Verfahren {mode}").into());
        }
        if let Some((k, gate)) = par {
            // Aufzeichnungen mit und ohne Sicherheit unterscheiden sich
            if gate.is_some() != self.mtp.gate.is_some() {
                self.mtp.recs.clear();
            }
            (self.mtp.k, self.mtp.gate) = (k.clamp(1, SNAPN - 1), gate);
        }
        let mut out = Reihe {
            same: true,
            ..Reihe::default()
        };
        for r in 0..=self.runs {
            std::thread::sleep(self.pause);
            let (toks, tp, tg) = if par.is_some() {
                let (toks, tp, tg, st) = self.mtp.generate(&mut self.m, ids, self.n, &self.eos)?;
                out.last = st;
                (toks, tp, tg)
            } else {
                crate::gpu::run::generate(&mut self.m, ids, self.n, 16, 1, &self.eos)?
            };
            out.same &= toks == base;
            // Lauf 0 ist der Vorlauf
            if r > 0 {
                out.laeufe.push(Lauf {
                    tg_tps: (toks.len().max(2) - 1) as f64 / tg,
                    pp_tps: ids.len() as f64 / tp,
                    ttft: tp,
                    gen_s: tg,
                    gpu: match par {
                        Some(_) => (out.last.ms_verify + out.last.ms_mtp) / 1e3 / tg,
                        None => f64::NAN,
                    },
                });
            }
        }
        Ok(out)
    }
}

/// Die Prompts des Ordners, nach Namen
fn prompts(dir: &str) -> std::io::Result<Vec<std::path::PathBuf>> {
    let mut files: Vec<_> = std::fs::read_dir(dir)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "txt"))
        .collect();
    files.sort();
    Ok(files)
}

/// `arbench <modell> <ordner> <n> [--runs 5] [--subset f] [--modes ohne,mittel:4,0.45/0.3:6] [--texte ordner]
/// [--pause s]`. Speicher und Prozessorzeit misst `/usr/bin/time -v` von aussen.
pub fn arbench_cli(args: &[String]) -> Res {
    let (ctx, g, w, _) = cli::load(std::path::Path::new(&args[0]))?;
    let tok = Tokenizer::from_gguf(&g)?;
    let modes = cli::value(args, "--modes", String::from("ohne,mittel:4"));
    let subset = cli::value(args, "--subset", String::new());
    let texte = cli::value(args, "--texte", String::new());
    let mut o = cli::opts(args);
    o.snapshots = true;
    let m = GpuModel::new(&ctx, &g, &w, o)?;
    let mut mtp = Mtp::new(&m, &w, 1, m.n_vocab)?;
    if !subset.is_empty() {
        mtp.set_subset(&m, &read_subset(&subset)?)?;
    }
    mtp.adaptive = true;
    let mut bank = Bank {
        m,
        mtp,
        eos: crate::gpu::run::eos_ids(&g, &tok),
        n: args[2].parse()?,
        runs: cli::value(args, "--runs", 5usize).max(1),
        pause: std::time::Duration::from_secs(cli::value(args, "--pause", 0u64)),
    };
    println!("| Prompt | Verfahren | Token | Median t/s | Min | Max | s | Prefill t/s | TTFT ms | Dauer s | Grafik % | Befund |");
    println!("|---|---|--:|--:|--:|--:|--:|--:|--:|--:|--:|---|");
    let mut all: Vec<(String, Vec<f64>)> = vec![];
    for f in prompts(&args[1])? {
        let ids = cli::prompt_ids(&g, &tok, &format!("@{}", f.display()), true)?;
        let name = f
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let base = bank.plain(&name, &ids, &tok, &texte)?;
        for mode in modes.split(',') {
            let r = bank.measure(&ids, &base, mode)?;
            row(&name, mode, base.len(), &r.laeufe, &r.extra(mode != "ohne"));
            let med = stats(&r.laeufe.iter().map(|l| l.tg_tps).collect::<Vec<_>>()).0;
            match all.iter_mut().find(|(a, _)| a == mode) {
                Some((_, v)) => v.push(med),
                None => all.push((mode.to_string(), vec![med])),
            }
        }
    }
    summary(&all);
    println!("Gewichte auf der Grafik {:.2} GB", w.bytes as f64 / 1e9);
    Ok(())
}

/// Je Verfahren der Median ueber alle Prompts
fn summary(all: &[(String, Vec<f64>)]) {
    for (mode, v) in all {
        let (med, lo, hi, _) = stats(v);
        println!(
            "GESAMT {mode}: Median der {} Prompts {med:.2} t/s (Min {lo:.2}, Max {hi:.2})",
            v.len()
        );
    }
}
