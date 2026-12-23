//! Kommandozeile der Grafik-Rechnung (von `main.rs` aufgerufen):
//!   gen <modell> <prompt|@datei> <n> [--chat] [--q8] [--reps K] [--bs N] [--ctx C]
//!   bench <modell> [--q8] [--reps K] [--bs N] [--runs R] [--profile] [--pos P,..]
//!   gcheck <modell> <prompt|@datei> --ref <logits.bin> --force <ids|@datei> [--chat] [--q8] [--bs N] [-v]
//!   spec <modell> <prompt|@datei> <n> [--chat] [--q8] [--k K]  (MTP-Entwurf, siehe `spec.rs`)
//! `ULTAR_Q8=1` entspricht `--q8`.

use std::path::Path;
use std::time::Instant;

use super::model::{GpuModel, Opts};
use super::run;
use crate::gguf::Gguf;
use crate::tokenizer::{chatml, chatml_qwen4, ChatMsg, Tokenizer};
use crate::vk::{self, Ctx, Weights};

pub type Res = Result<(), Box<dyn std::error::Error>>;

pub fn flag(args: &[String], name: &str) -> bool {
    args.iter().any(|a| a == name)
}

pub fn value<T: std::str::FromStr>(args: &[String], name: &str, def: T) -> T {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .and_then(|s| s.parse().ok())
        .unwrap_or(def)
}

/// Text direkt oder `@pfad` (Dateiinhalt unveraendert)
fn text_arg(a: &str) -> std::io::Result<String> {
    match a.strip_prefix('@') {
        Some(p) => std::fs::read_to_string(p),
        None => Ok(a.to_string()),
    }
}

/// Token-IDs aus `[1, 2, 3]` oder `ids=[...]` (Ausgabe von `cpu-gen`/llama-tokenize)
pub fn token_ids(text: &str) -> Result<Vec<u32>, std::num::ParseIntError> {
    text.trim()
        .trim_start_matches("ids=")
        .trim_matches(|c| c == '[' || c == ']' || c == '\n')
        .split(',')
        .filter(|t| !t.trim().is_empty())
        .map(|t| t.trim().parse())
        .collect()
}

pub fn opts(args: &[String]) -> Opts {
    let q8moe = flag(args, "--q8moe")
        || std::env::var("ULTAR_Q8")
            .map(|v| v == "moe")
            .unwrap_or(false);
    Opts {
        q8moe,
        q8: q8moe
            || flag(args, "--q8")
            || std::env::var("ULTAR_Q8").map(|v| v == "1").unwrap_or(false),
        ctx: value(args, "--ctx", 4096u32),
        profile: flag(args, "--profile"),
        snapshots: false,
        kv32: flag(args, "--kv32")
            || std::env::var("ULTAR_KV32")
                .map(|v| v == "1")
                .unwrap_or(false),
    }
}

/// Modell laden (Gewichte auf die Grafik), Ladezeit in s
pub fn load(p: &Path) -> Result<(Ctx, Gguf, Weights, f64), Box<dyn std::error::Error>> {
    let t0 = Instant::now();
    let ctx = vk::open()?;
    let g = Gguf::open(p)?;
    let w = Weights::load(&ctx, &g, p)?;
    let touch = vk::bench::touch_weights(&ctx, &w)?;
    let t = t0.elapsed().as_secs_f64();
    println!(
        "Laden: {:.2} GB Gewichte ({:?}) in {t:.2} s (davon erster Grafikzugriff {touch:.2} s)",
        w.bytes as f64 / 1e9,
        w.mode
    );
    Ok((ctx, g, w, t))
}

pub(crate) fn prompt_ids(
    g: &Gguf,
    tok: &Tokenizer,
    a: &str,
    chat: bool,
) -> std::io::Result<Vec<u32>> {
    let mut p = text_arg(a)?;
    if chat {
        let msgs = [ChatMsg {
            role: "user",
            content: &p,
        }];
        p = match g.arch() {
            "qwen4exp" => chatml_qwen4(&msgs, true, false),
            _ => chatml(&msgs, true, false),
        };
    }
    Ok(tok.encode(&p, true))
}

pub fn gen(args: &[String]) -> Res {
    let (ctx, g, w, _) = load(Path::new(&args[0]))?;
    let tok = Tokenizer::from_gguf(&g)?;
    let ids = prompt_ids(&g, &tok, &args[1], flag(args, "--chat"))?;
    let n: u32 = args[2].parse()?;
    let mut o = opts(args);
    // --k K: MTP-Spekulation (greedy-identisch), --subset datei: Entwurfskopf ueber Teilvokabular
    let k: u32 = value(args, "--k", 0u32);
    o.snapshots = k > 0;
    let mut m = GpuModel::new(&ctx, &g, &w, o)?;
    let eos = run::eos_ids(&g, &tok);
    let (bs, reps) = (value(args, "--bs", 16u32), value(args, "--reps", 1u32));
    let (out, tp, tg) = if k > 0 {
        let mut mtp = super::spec::Mtp::new(&m, &w, k, m.n_vocab)?;
        let sub: String = value(args, "--subset", String::new());
        if !sub.is_empty() {
            mtp.set_subset(&m, &super::spec::read_subset(&sub)?)?;
        }
        mtp.adaptive = flag(args, "--adaptive");
        let (out, tp, tg, st) = mtp.generate(&mut m, &ids, n, &eos)?;
        println!(
            "MTP k={k}: {} Runden, angenommen {}/{}",
            st.rounds, st.accepted, st.drafted
        );
        (out, tp, tg)
    } else {
        run::generate(&mut m, &ids, n, bs, reps, &eos)?
    };
    println!("prompt_tokens={}", ids.len());
    println!("ids={out:?}");
    println!("text={:?}", tok.decode(&out, true));
    let ng = out.len().saturating_sub(1).max(1);
    println!(
        "Prompt {} Token in {tp:.3} s ({:.1} t/s), erzeugt {} Token, {} Decode-Schritte in {tg:.3} s ({:.2} t/s), q8={}",
        ids.len(),
        ids.len() as f64 / tp,
        out.len(),
        ng,
        ng as f64 / tg,
        o.q8
    );
    Ok(())
}

pub fn bench(args: &[String]) -> Res {
    let p = Path::new(&args[0]);
    let (ctx, g, w, tl) = load(p)?;
    let o = opts(args);
    let name = p.file_name().unwrap_or(p.as_os_str()).to_string_lossy();
    let label = format!("{name} q8={}", o.q8);
    // --pos p1,p2,..: Tempo tief im Kontext, ohne den Prompt davor
    let pos: String = value(args, "--pos", String::new());
    let pos: Vec<u32> = pos.split(',').filter_map(|p| p.parse().ok()).collect();
    if o.profile {
        let at = pos.first().copied().unwrap_or(0);
        run::profile(&ctx, &g, &w, o, value(args, "--steps", 10u32), at)?;
        return Ok(());
    }
    let mut m = GpuModel::new(&ctx, &g, &w, o)?;
    if !pos.is_empty() {
        run::bench_at(&mut m, &pos, value(args, "--runs", 2usize))?;
        return Ok(());
    }
    run::bench(
        &mut m,
        &label,
        value(args, "--runs", 2usize),
        value(args, "--bs", 16u32),
        value(args, "--reps", 1u32),
    )?;
    println!("Ladezeit {tl:.2} s");
    Ok(())
}

pub fn gcheck(args: &[String]) -> Res {
    if Path::new(&args[1]).is_dir() {
        return gcheck_dir(args);
    }
    let (ctx, g, w, _) = load(Path::new(&args[0]))?;
    let tok = Tokenizer::from_gguf(&g)?;
    let ids = prompt_ids(&g, &tok, &args[1], flag(args, "--chat"))?;
    let rp: String = value(args, "--ref", String::new());
    let raw = std::fs::read(&rp)?;
    let refl: Vec<f32> = raw
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect();
    let forced = token_ids(&text_arg(&value(args, "--force", String::new()))?)?;
    let o = opts(args);
    let mut m = GpuModel::new(&ctx, &g, &w, o)?;
    let r = run::check(
        &mut m,
        &ids,
        &forced,
        &refl,
        value(args, "--bs", 16u32),
        flag(args, "-v"),
    )?;
    println!(
        "gcheck q8={} bs={}: {} Schritte, Top-1 gleich {}/{}, max. rel. Logit-Fehler {:.3e}, Mittel {:.3e}",
        o.q8,
        value(args, "--bs", 16u32),
        r.steps,
        r.top1_same,
        r.steps,
        r.max_rel,
        r.mean_rel
    );
    Ok(())
}

pub fn spec(args: &[String]) -> Res {
    super::spec::cli(args)
}

/// gcheck mit Referenzordner (`ref.sh`): `gcheck <modell> <ordner> [--bs 16,1] [--q8] [--both] [-v]`
/// prueft en/ar/code je Blockgroesse; `--both` prueft f32- und 8-Bit-Weg in einem Lauf.
pub fn gcheck_dir(args: &[String]) -> Res {
    let (ctx, g, w, _) = load(Path::new(&args[0]))?;
    let tok = Tokenizer::from_gguf(&g)?;
    let dir = Path::new(&args[1]);
    let bss: Vec<u32> = value(args, "--bs", String::from("16"))
        .split(',')
        .filter_map(|s| s.parse().ok())
        .collect();
    let base = opts(args);
    // --both: f32, 8-Bit dicht, 8-Bit dicht + MoE
    let ways: Vec<(bool, bool)> = if flag(args, "--both") {
        vec![(false, false), (true, false), (true, true)]
    } else {
        vec![(base.q8, base.q8moe)]
    };
    for (q8a, q8moe) in ways {
        let q8 = if q8moe {
            "moe".to_string()
        } else {
            q8a.to_string()
        };
        let mut m = GpuModel::new(
            &ctx,
            &g,
            &w,
            Opts {
                q8: q8a,
                q8moe,
                ..base
            },
        )?;
        for &bs in &bss {
            let (mut worst, mut tot_same, mut tot) = (0f64, 0, 0);
            for p in ["en", "ar", "code"] {
                let prompt = std::fs::read_to_string(dir.join(format!("prompt_{p}.txt")))?;
                let ids = tok.encode(&prompt, true);
                let raw = std::fs::read(dir.join(format!("logits_{p}.bin")))?;
                let refl: Vec<f32> = raw
                    .chunks_exact(4)
                    .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                    .collect();
                let fs = std::fs::read_to_string(dir.join(format!("ids_{p}.txt")))?;
                let forced = token_ids(&fs)?;
                let r = run::check(&mut m, &ids, &forced, &refl, bs, flag(args, "-v"))?;
                println!("  q8={q8} bs={bs} {p}: Top-1 gleich {}/{}, max. rel. Fehler {:.3e}, Mittel {:.3e}", r.top1_same, r.steps, r.max_rel, r.mean_rel);
                worst = worst.max(r.max_rel);
                tot_same += r.top1_same;
                tot += r.steps;
            }
            println!("gcheck q8={q8} bs={bs}: Top-1 gleich {tot_same}/{tot}, max. rel. Logit-Fehler {worst:.3e}");
        }
    }
    Ok(())
}

/// `ppl <modell> <text|@datei> [--n N] [--q8|--q8moe] [--kv32]`: Perplexitaet und KL-Divergenz des gewaehlten
/// Weges gegen den f32-Weg (gleicher KV-Typ) auf demselben Text, Position fuer Position.
pub fn ppl(args: &[String]) -> Res {
    let (ctx, g, w, _) = load(Path::new(&args[0]))?;
    let tok = Tokenizer::from_gguf(&g)?;
    let mut ids = tok.encode(&text_arg(&args[1])?, true);
    ids.truncate(value(args, "--n", 1024usize));
    let ob = opts(args);
    let oa = Opts {
        q8: false,
        q8moe: false,
        ..ob
    };
    let o = Opts {
        ctx: (ids.len() as u32 + 64).max(256),
        ..ob
    };
    let mut a = GpuModel::new(&ctx, &g, &w, Opts { ctx: o.ctx, ..oa })?;
    let mut b = GpuModel::new(&ctx, &g, &w, o)?;
    let r = run::ppl_kl(&mut a, &mut b, &ids, value(args, "--bs", 16u32))?;
    let se = r.dnll_sd / (r.n as f64).sqrt();
    println!(
        "ppl {} Positionen: f32 PPL {:.4} (NLL {:.5}), Weg q8={} q8moe={} kv32={} PPL {:.4} (NLL {:.5}), ΔNLL {:+.5} ± {:.5} (Standardfehler), KL Mittel {:.3e} max {:.3e}, Top-1 gleich {}/{}",
        r.n,
        r.nll_a.exp(),
        r.nll_a,
        o.q8,
        o.q8moe,
        o.kv32,
        r.nll_b.exp(),
        r.nll_b,
        r.nll_b - r.nll_a,
        se,
        r.kl_mean,
        r.kl_max,
        r.top1_same,
        r.n
    );
    Ok(())
}
