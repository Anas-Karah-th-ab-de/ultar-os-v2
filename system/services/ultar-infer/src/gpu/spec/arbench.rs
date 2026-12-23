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
    cpu: f64,
}

/// Prozessorzeit dieses Prozesses in s (utime + stime, 100 Takte je s)
fn cpu_s() -> f64 {
    let s = std::fs::read_to_string("/proc/self/stat").unwrap_or_default();
    let f: Vec<&str> = s
        .rsplit(')')
        .next()
        .unwrap_or("")
        .split_whitespace()
        .collect();
    let v = |i: usize| {
        f.get(i)
            .and_then(|x| x.parse::<f64>().ok())
            .unwrap_or(f64::NAN)
    };
    (v(11) + v(12)) / 100.0
}

/// Feld aus `/proc/self/status` in MiB
fn status_mib(key: &str) -> f64 {
    let s = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    s.lines()
        .find(|l| l.starts_with(key))
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|x| x.parse::<f64>().ok())
        .map_or(f64::NAN, |k| k / 1024.0)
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
        "| {name} | {mode} | {n} | {d:.2} | {lo:.2} | {hi:.2} | {sd:.2} | {:.1} | {:.0} | {:.2} | {:.0} | {:.0} | {extra} |",
        col(|l| l.pp_tps).0,
        col(|l| l.ttft * 1e3).0,
        col(|l| l.gen_s).0,
        col(|l| l.gpu * 100.0).0,
        col(|l| l.cpu * 100.0).0,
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

/// `arbench <modell> <ordner> <n> [--runs 5] [--subset f] [--modes ohne,mittel:4,0.45/0.3:6] [--texte ordner]
/// [--pause s]`
pub fn arbench_cli(args: &[String]) -> Res {
    let (ctx, g, w, _) = cli::load(std::path::Path::new(&args[0]))?;
    let tok = Tokenizer::from_gguf(&g)?;
    let n: u32 = args[2].parse()?;
    let runs = cli::value(args, "--runs", 5usize).max(1);
    let modes = cli::value(args, "--modes", String::from("ohne,mittel:4"));
    let subset = cli::value(args, "--subset", String::new());
    let texte = cli::value(args, "--texte", String::new());
    // Pause vor jedem gewerteten Lauf: unter Dauerlast bricht am GTi15 Ultra die Speicherbandbreite ein (gemessen
    // 23.12.2026: 56 statt 80 GB/s), ohne Pause haengt das Ergebnis von der Reihenfolge ab
    let pause = std::time::Duration::from_secs(cli::value(args, "--pause", 0u64));
    let mut files: Vec<_> = std::fs::read_dir(&args[1])?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "txt"))
        .collect();
    files.sort();
    let mut o = cli::opts(args);
    o.snapshots = true;
    let mut m = GpuModel::new(&ctx, &g, &w, o)?;
    let eos = crate::gpu::run::eos_ids(&g, &tok);
    let mut mtp = Mtp::new(&m, &w, 1, m.n_vocab)?;
    if !subset.is_empty() {
        mtp.set_subset(&m, &read_subset(&subset)?)?;
    }
    mtp.adaptive = true;
    println!("| Prompt | Verfahren | Token | Median t/s | Min | Max | s | Prefill t/s | TTFT ms | Dauer s | Grafik % | CPU % | Prüfung |");
    println!("|---|---|--:|--:|--:|--:|--:|--:|--:|--:|--:|--:|---|");
    let mut all: Vec<(String, Vec<f64>)> = vec![];
    for f in &files {
        let name = f
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let ids = cli::prompt_ids(&g, &tok, &format!("@{}", f.display()), true)?;
        let (base, _, _) = crate::gpu::run::generate(&mut m, &ids, n, 16, 1, &eos)?;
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
        for mode in modes.split(',') {
            let par = parse_mode(mode);
            if par.is_none() && mode != "ohne" {
                return Err(format!("unbekanntes Verfahren {mode}").into());
            }
            if let Some((k, gate)) = par {
                // Aufzeichnungen mit und ohne Sicherheit unterscheiden sich
                if gate.is_some() != mtp.gate.is_some() {
                    mtp.recs.clear();
                }
                (mtp.k, mtp.gate) = (k.clamp(1, SNAPN - 1), gate);
            }
            let (mut ls, mut same, mut last) = (vec![], true, SpecStats::default());
            for r in 0..=runs {
                std::thread::sleep(pause);
                let c0 = cpu_s();
                let t0 = Instant::now();
                let (out, tp, tg) = if par.is_some() {
                    let (out, tp, tg, st) = mtp.generate(&mut m, &ids, n, &eos)?;
                    last = st;
                    (out, tp, tg)
                } else {
                    crate::gpu::run::generate(&mut m, &ids, n, 16, 1, &eos)?
                };
                let wall = t0.elapsed().as_secs_f64();
                same &= out == base;
                // Lauf 0 ist der Vorlauf
                if r > 0 {
                    ls.push(Lauf {
                        tg_tps: (out.len().max(2) - 1) as f64 / tg,
                        pp_tps: ids.len() as f64 / tp,
                        ttft: tp,
                        gen_s: tg,
                        gpu: match par {
                            Some(_) => (last.ms_verify + last.ms_mtp) / 1e3 / tg,
                            None => f64::NAN,
                        },
                        cpu: (cpu_s() - c0) / wall,
                    });
                }
            }
            let rd = last.rounds.max(1) as f64;
            let extra = match par {
                Some(_) => format!(
                    "gleich: {same}; {:.2} Token/Runde, angenommen {}/{}, Prüfung {:.1} + Entwurf {:.1} ms, voller Kopf {}x, {:?}",
                    (last.accepted + last.rounds) as f64 / rd,
                    last.accepted,
                    last.drafted,
                    last.ms_verify / rd,
                    last.ms_mtp / rd,
                    last.full_heads,
                    last.hist
                ),
                None => format!("gleich: {same}"),
            };
            row(&name, mode, base.len(), &ls, &extra);
            let med = stats(&ls.iter().map(|l| l.tg_tps).collect::<Vec<_>>()).0;
            match all.iter_mut().find(|(a, _)| a == mode) {
                Some((_, v)) => v.push(med),
                None => all.push((mode.to_string(), vec![med])),
            }
        }
    }
    for (mode, v) in &all {
        let (med, lo, hi, _) = stats(v);
        println!(
            "GESAMT {mode}: Median der {} Prompts {med:.2} t/s (Min {lo:.2}, Max {hi:.2})",
            v.len()
        );
    }
    println!(
        "Prozess: VmRSS {:.0} MiB, VmHWM {:.0} MiB; Gewichte auf der Grafik {:.2} GB",
        status_mib("VmRSS:"),
        status_mib("VmHWM:"),
        w.bytes as f64 / 1e9
    );
    Ok(())
}
