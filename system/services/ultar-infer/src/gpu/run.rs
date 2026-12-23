//! Unterbefehle der Grafik-Rechnung: Erzeugen, Bench (Format wie llama-bench), Pruefung gegen die CPU-Referenz.

use std::time::Instant;

use super::model::{GpuModel, Opts};
use crate::gguf::Gguf;
use crate::tokenizer::Tokenizer;
use crate::vk::{Ctx, VkResult, Weights};

/// Mittelwert und Standardabweichung (Stichprobe)
pub fn mean_sd(v: &[f64]) -> (f64, f64) {
    let n = v.len() as f64;
    let m = v.iter().sum::<f64>() / n;
    let var = if v.len() > 1 {
        v.iter().map(|x| (x - m) * (x - m)).sum::<f64>() / (n - 1.0)
    } else {
        0.0
    };
    (m, var.sqrt())
}

/// Greedy erzeugen: Prompt-IDs → Ausgabe-IDs, Zeiten (Prompt s, Erzeugen s)
pub fn generate(
    m: &mut GpuModel,
    ids: &[u32],
    n: u32,
    bs: u32,
    reps: u32,
    eos: &[u32],
) -> VkResult<(Vec<u32>, f64, f64)> {
    m.reset()?;
    let t0 = Instant::now();
    let first = m.prefill(ids, bs)?;
    let tp = t0.elapsed().as_secs_f64();
    let mut out = vec![first];
    let t1 = Instant::now();
    if n > 1 && !eos.contains(&first) {
        let rest = m.decode(n - 1, reps, &|t| eos.contains(&t))?;
        out.extend(rest);
    }
    let tg = t1.elapsed().as_secs_f64();
    if let Some(p) = out.iter().position(|t| eos.contains(t)) {
        out.truncate(p + 1);
    }
    Ok((out, tp, tg))
}

/// Pseudo-zufaellige Token-IDs (fest), wie llama-bench zufaellige Prompts nutzt
pub fn bench_ids(n: usize, seed: u64) -> Vec<u32> {
    let mut s = seed
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    (0..n)
        .map(|_| {
            s = s
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            1000 + ((s >> 33) % 150_000) as u32
        })
        .collect()
}

/// Bench im Format von llama-bench: pp64, pp512, tg128, je `runs` Laeufe (nach einem Vorlauf)
pub fn bench(m: &mut GpuModel, label: &str, runs: usize, bs: u32, reps: u32) -> VkResult<()> {
    let gb = m.bytes_per_token() as f64 / 1e9;
    println!("| Modell | Test | t/s | Laeufe |");
    println!("|---|---|---|---|");
    for &pp in &[64usize, 512] {
        let ids = bench_ids(pp, pp as u64);
        let mut v = vec![];
        for r in 0..=runs {
            m.reset()?;
            let t0 = Instant::now();
            m.prefill(&ids, bs)?;
            let t = t0.elapsed().as_secs_f64();
            if r > 0 {
                v.push(pp as f64 / t);
            }
        }
        let (mu, sd) = mean_sd(&v);
        println!("| {label} | pp{pp} | {mu:.2} ± {sd:.2} | {v:.2?} |");
    }
    let mut v = vec![];
    for r in 0..=runs {
        m.reset()?;
        m.b.io.tok.write(0, &[bench_ids(1, 7)[0]])?;
        let t0 = Instant::now();
        m.decode(128, reps, &|_| false)?;
        let t = t0.elapsed().as_secs_f64();
        if r > 0 {
            v.push(128.0 / t);
        }
    }
    let (mu, sd) = mean_sd(&v);
    println!("| {label} | tg128 | {mu:.2} ± {sd:.2} | {v:.2?} |");
    println!(
        "Gewichtsbytes je Token {gb:.3} GB → beim Erzeugen {:.1} GB/s (Mittel)",
        gb * mu
    );
    Ok(())
}

/// Tempo an einer tiefen Stelle, ohne den Prompt davor zu lesen: Zaehler auf `pos`, Indexer mit Zufallswerten,
/// KV-Cache leer. Gelesen wird so viel wie nach einem echten Prompt; der Text ist ohne Sinn.
pub fn bench_at(m: &mut GpuModel, pos: &[u32], runs: usize) -> VkResult<()> {
    if let Some(s) = m.io.q4.as_ref().and_then(|q| q.qsa.as_ref()) {
        s.fill()?;
    }
    println!("| Position | Einlesen t/s (256 Token) | Erzeugen t/s (64 Token) |");
    println!("|--:|--:|--:|");
    let ids = bench_ids(256, 5);
    for &p in pos {
        let (mut pp, mut tg) = (vec![], vec![]);
        for r in 0..=runs {
            m.reset()?;
            m.b.io.st.write(0, &[p])?;
            let t0 = Instant::now();
            m.prefill(&ids, 16)?;
            let t1 = Instant::now();
            m.decode(64, 1, &|_| false)?;
            if r > 0 {
                pp.push(256.0 / (t1 - t0).as_secs_f64());
                tg.push(64.0 / t1.elapsed().as_secs_f64());
            }
        }
        let ((a, sa), (b, sb)) = (mean_sd(&pp), mean_sd(&tg));
        println!("| {p} | {a:.2} ± {sa:.2} | {b:.2} ± {sb:.2} |");
    }
    Ok(())
}

/// Profil eines Decode-Schritts (Marken je Abschnitt) ab Position `at`, Mittel ueber `steps` Schritte
pub fn profile(ctx: &Ctx, g: &Gguf, w: &Weights, opts: Opts, steps: u32, at: u32) -> VkResult<()> {
    let mut o = opts;
    o.profile = true;
    let mut m = GpuModel::new(ctx, g, w, o)?;
    m.reset()?;
    if at > 0 {
        if let Some(s) = m.io.q4.as_ref().and_then(|q| q.qsa.as_ref()) {
            s.fill()?;
        }
        m.b.io.st.write(0, &[at])?;
    }
    m.prefill(&bench_ids(32, 3), 16)?;
    let mut acc: Vec<(&'static str, f64)> = vec![];
    let mut tot = 0.0;
    for _ in 0..steps {
        m.decode(1, 1, &|_| false)?;
        tot += m.last_gpu_ms;
        for (l, t) in &m.last_profile {
            match acc.iter_mut().find(|(a, _)| a == l) {
                Some(e) => e.1 += t,
                None => acc.push((l, *t)),
            }
        }
    }
    let s = steps as f64;
    println!(
        "Profil Decode-Schritt (Mittel ueber {steps} Schritte, Grafikzeit {:.2} ms):",
        tot / s
    );
    for (l, t) in acc {
        println!("  {l:<40} {:8.2} ms  {:5.1} %", t / s, 100.0 * t / tot);
    }
    Ok(())
}

/// Ergebnis der Pruefung gegen die CPU-Referenz
pub struct CheckRes {
    pub steps: usize,
    pub top1_same: usize,
    pub max_rel: f64,
    pub mean_rel: f64,
}

/// Lehrerzwang: Prompt, dann die Folge `forced`; Logits je Schritt gegen `refl` (n_vocab je Schritt)
pub fn check(
    m: &mut GpuModel,
    prompt: &[u32],
    forced: &[u32],
    refl: &[f32],
    bs: u32,
    verbose: bool,
) -> VkResult<CheckRes> {
    let nv = m.n_vocab as usize;
    let steps = (refl.len() / nv).min(forced.len());
    m.reset()?;
    m.prefill(prompt, bs)?;
    let mut res = CheckRes {
        steps,
        top1_same: 0,
        max_rel: 0.0,
        mean_rel: 0.0,
    };
    for i in 0..steps {
        let gl = if i == 0 {
            m.logits(0)?
        } else {
            m.step_logits(forced[i - 1])?
        };
        dump_logits(&gl);
        let r = &refl[i * nv..(i + 1) * nv];
        let amax = |v: &[f32]| {
            v.iter()
                .enumerate()
                .fold(
                    (0usize, f32::MIN),
                    |b, (j, &x)| if x > b.1 { (j, x) } else { b },
                )
                .0
        };
        let (tg, tr) = (amax(&gl), amax(r));
        let mr = r.iter().fold(0f32, |a, &x| a.max(x.abs())) as f64;
        let md = gl
            .iter()
            .zip(r)
            .fold(0f32, |a, (&x, &y)| a.max((x - y).abs())) as f64;
        let rel = md / mr.max(1e-30);
        res.max_rel = res.max_rel.max(rel);
        res.mean_rel += rel / steps as f64;
        if tg == tr {
            res.top1_same += 1;
        }
        if verbose || tg != tr {
            let mut srt: Vec<usize> = (0..nv).collect();
            srt.sort_by(|&a, &b| r[b].total_cmp(&r[a]));
            println!("  Schritt {i:2}: top1 gpu {tg} ref {tr} (ref 2. {} Abstand {:.4}), rel. Fehler {rel:.2e}", srt[1], r[srt[0]] - r[srt[1]]);
        }
    }
    Ok(res)
}

/// Tokenizer-Hilfe: EOS-Token aus der GGUF (eos + <|im_end|>)
pub fn eos_ids(g: &Gguf, tok: &Tokenizer) -> Vec<u32> {
    let mut v = vec![];
    if let Some(e) = g
        .get("tokenizer.ggml.eos_token_id")
        .and_then(|x| x.as_u64())
    {
        v.push(e as u32);
    }
    for s in ["<|im_end|>", "<|endoftext|>"] {
        let ids = tok.encode(s, true);
        if ids.len() == 1 && !v.contains(&ids[0]) {
            v.push(ids[0]);
        }
    }
    v
}

/// Ergebnis des Vergleichs zweier Rechenwege auf demselben Text
#[derive(Default, Debug)]
pub struct PplRes {
    pub n: usize,
    /// mittlere negative Log-Wahrscheinlichkeit des naechsten Tokens (Weg A / Weg B)
    pub nll_a: f64,
    pub nll_b: f64,
    /// Standardabweichung der NLL-Differenz je Position
    pub dnll_sd: f64,
    /// KL(p_A || p_B) Mittel / Maximum je Position
    pub kl_mean: f64,
    pub kl_max: f64,
    /// Argmax gleich
    pub top1_same: usize,
}

fn log_softmax(v: &[f32]) -> Vec<f64> {
    let m = v.iter().fold(f32::MIN, |a, &b| a.max(b)) as f64;
    let z: f64 = v.iter().map(|&x| (x as f64 - m).exp()).sum::<f64>().ln() + m;
    v.iter().map(|&x| x as f64 - z).collect()
}

/// Perplexitaet und KL-Divergenz: Weg A (Bezug, z. B. f32) gegen Weg B (z. B. 8-Bit) Position fuer Position
/// (Prefill in Bloecken, Logits aller Spalten).
pub fn ppl_kl<'a>(
    a: &mut GpuModel<'a>,
    b: &mut GpuModel<'a>,
    ids: &[u32],
    bs: u32,
) -> VkResult<PplRes> {
    use super::model::{Key, Out, ADV_POS};
    a.reset()?;
    b.reset()?;
    let mut r = PplRes::default();
    let mut d = vec![];
    let bs = bs.clamp(1, super::MAXN) as usize;
    for (bi, ch) in ids.chunks(bs).enumerate() {
        for m in [&mut *a, &mut *b] {
            m.b.io.tok.write(0, ch)?;
            m.run(Key {
                n: ch.len() as u32,
                out: Out::All,
                adv: ADV_POS,
                reps: 1,
            })?;
        }
        for c in 0..ch.len() {
            let p = bi * bs + c;
            if p + 1 >= ids.len() {
                break;
            }
            let la = log_softmax(&a.logits(c as u32)?);
            let lb = log_softmax(&b.logits(c as u32)?);
            let next = ids[p + 1] as usize;
            r.nll_a -= la[next];
            r.nll_b -= lb[next];
            d.push(lb[next] - la[next]);
            let kl: f64 = la.iter().zip(&lb).map(|(&x, &y)| x.exp() * (x - y)).sum();
            r.kl_mean += kl;
            r.kl_max = r.kl_max.max(kl);
            let am = |v: &[f64]| {
                v.iter()
                    .enumerate()
                    .fold((0, f64::MIN), |q, (i, &x)| if x > q.1 { (i, x) } else { q })
                    .0
            };
            if am(&la) == am(&lb) {
                r.top1_same += 1;
            }
            r.n += 1;
        }
    }
    let n = r.n.max(1) as f64;
    r.nll_a /= n;
    r.nll_b /= n;
    r.kl_mean /= n;
    r.dnll_sd = mean_sd(&d).1;
    Ok(r)
}

/// Versuch (`ULTAR_DUMP_LOGITS=<datei>`): Logits der Grafik je Schritt anhaengen (f32, wie `cpu-gen --dump-logits`)
fn dump_logits(l: &[f32]) {
    use std::io::Write;
    let Ok(p) = std::env::var("ULTAR_DUMP_LOGITS") else {
        return;
    };
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(p)
    {
        let _ = f.write_all(bytemuck::cast_slice(l));
    }
}
