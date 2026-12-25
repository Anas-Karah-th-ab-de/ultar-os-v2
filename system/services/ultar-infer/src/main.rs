//! `ultar-infer` – Kommandozeile. Unterbefehle:
//!   info <modell.gguf>          Metadaten, Bytes pro Token
//!   desc <modell.gguf>          Modellbeschreibung (Hyperparameter, Schichttypen)
//!   tokenize <modell.gguf> <text|@datei> [--no-parse-special]   Token-IDs wie llama-tokenize --ids
//!   cpu-gen <modell.gguf> <prompt|@datei> <n> [--threads N] [--dump-logits datei] [--chat]
//!                               [--force <ids|@datei>]
//!                               greedy mit der CPU-Referenz; je Schritt Top-10 (ID:Wahrscheinlichkeit);
//!                               --force speist eine vorgegebene Tokenfolge ein (Lehrerzwang fuer Vergleiche)
//!   tensors <modell.gguf>       Tensorliste (Name, Format, Form)
//!   vkinfo                      Vulkan-Geraet und Faehigkeiten
//!   bw [modell.gguf]            R0: Bandbreitentest Grafik/Prozessor (mit Modell: Lesen der importierten Gewichte)
//!   peak                        Spitzenleistung der Grafik je Einheit (FP32/FP16/dp4a/Wandlung/Cache/geteilter Speicher)
//!   kbench <modell.gguf> [N..]  Mikro-Bench aller Grafik-Kerne (N = Spaltenzahlen, Standard 1 4 16)
//!   mmbench [N..]               Kerne fuer breite Prompt-Bloecke gegen die je Spalte, ohne Modell (Standard 16 64 128)
//!   kcheck <modell.gguf>        Grafik-Kerne gegen die CPU-Referenz pruefen
//!   tokbench <modell.gguf> [N] [Token]  Geruest-Token (alle Gewichtszugriffe eines Decode-Schritts, ein Befehlspuffer)
//!   gen <modell> <prompt|@datei> <n> [--chat] [--q8] [--reps K]   Grafik-Rechnung, greedy (Agent C)
//!   bench <modell> [--q8] [--profile]   pp64/pp512/tg128 wie llama-bench (Agent C)
//!   gcheck <modell> <prompt> --ref <logits> --force <ids>   Grafik gegen CPU-Referenz (Agent C)
//!   spec <modell> <prompt> <n> [--k K]   MTP-Spekulation (Agent C)
#![forbid(unsafe_code)]

use std::io::Write;
use std::path::Path;
use std::time::Instant;

use ultar_infer::cpu::{top_k, CpuModel};
use ultar_infer::gguf::Gguf;
use ultar_infer::model::ModelDesc;
use ultar_infer::tokenizer::{chatml, ChatMsg, Tokenizer};
use ultar_infer::vk;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let r: Res = match args.get(1).map(|s| s.as_str()) {
        Some("info") => info(Path::new(&args[2])),
        Some("desc") => desc(Path::new(&args[2])),
        Some("tokenize") if args.len() >= 4 => tokenize(&args[2..]),
        Some("cpu-gen") if args.len() >= 5 => cpu_gen(&args[2..]),
        Some("tensors") => tensors(Path::new(&args[2])),
        Some("vkinfo") => vkinfo(),
        Some("bw") => bw(args.get(2).map(Path::new)),
        Some("peak") => peak(),
        Some("disp") => disp(),
        Some("kbench") => kbench(Path::new(&args[2]), &args[3..]),
        Some("mmbench") => mmbench(&args[2..]),
        Some("kcheck") => kcheck(Path::new(&args[2])),
        Some("tokbench") => tokbench(Path::new(&args[2]), &args[3..]),
        Some("gen") if args.len() >= 5 => ultar_infer::gpu::cli::gen(&args[2..]),
        Some("bench") if args.len() >= 3 => ultar_infer::gpu::cli::bench(&args[2..]),
        Some("gcheck") if args.len() >= 4 => ultar_infer::gpu::cli::gcheck(&args[2..]),
        Some("spec") if args.len() >= 5 => ultar_infer::gpu::cli::spec(&args[2..]),
        Some("ppl") if args.len() >= 4 => ultar_infer::gpu::cli::ppl(&args[2..]),
        Some("vocab") if args.len() >= 6 => ultar_infer::gpu::spec::vocab_cli(&args[2..]),
        Some("arbench") if args.len() >= 5 => ultar_infer::gpu::spec::arbench_cli(&args[2..]),
        _ => {
            eprintln!("Aufruf: ultar-infer info|desc|tensors <modell.gguf>");
            eprintln!(
                "        ultar-infer tokenize <modell.gguf> <text|@datei> [--no-parse-special]"
            );
            eprintln!("        ultar-infer cpu-gen <modell.gguf> <prompt|@datei> <n> [--threads N] [--dump-logits datei] [--chat] [--force ids]");
            eprintln!("        ultar-infer vkinfo | bw [modell] | kbench <modell> [N..] | kcheck <modell> | tokbench <modell> [N,N..] [Token]");
            std::process::exit(2);
        }
    };
    if let Err(e) = r {
        eprintln!("Fehler: {e}");
        std::process::exit(1);
    }
}

fn info(p: &Path) -> Res {
    let g = Gguf::open(p).map_err(ctx("Modell oeffnen"))?;
    println!(
        "arch={} tensors={} data_offset={} alignment={}",
        g.arch(),
        g.tensors.len(),
        g.data_offset,
        g.alignment
    );
    let total: usize = g.tensors.iter().map(|t| t.n_bytes).sum();
    println!("bytes={:.2} GB", total as f64 / 1e9);
    Ok(())
}

fn desc(p: &Path) -> Res {
    let g = Gguf::open(p).map_err(ctx("Modell oeffnen"))?;
    let d = ModelDesc::from_gguf(&g).map_err(ctx("Modellbeschreibung"))?;
    println!("{}", d.summary());
    for l in &d.layers {
        println!("blk.{} {:?}", l.index, l.kind);
    }
    for m in &d.mtp {
        println!("blk.{} MTP ({:?})", m.layer.index, m.layer.kind);
    }
    Ok(())
}

/// Text direkt oder `@pfad` (Dateiinhalt unveraendert)
fn text_arg(a: &str) -> Result<String, String> {
    match a.strip_prefix('@') {
        Some(p) => std::fs::read_to_string(p).map_err(ctx("Textdatei lesen")),
        None => Ok(a.to_string()),
    }
}

fn flag_value<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .map(|s| s.as_str())
}

fn tokenize(args: &[String]) -> Res {
    let g = Gguf::open(Path::new(&args[0])).map_err(ctx("Modell oeffnen"))?;
    let tok = Tokenizer::from_gguf(&g).map_err(ctx("Tokenizer"))?;
    let parse_special = !args.iter().any(|a| a == "--no-parse-special");
    let ids = tok.encode(&text_arg(&args[1])?, parse_special);
    let s: Vec<String> = ids.iter().map(|i| i.to_string()).collect();
    println!("[{}]", s.join(", "));
    Ok(())
}

fn cpu_gen(args: &[String]) -> Res {
    let g = Gguf::open(Path::new(&args[0])).map_err(ctx("Modell oeffnen"))?;
    let tok = Tokenizer::from_gguf(&g).map_err(ctx("Tokenizer"))?;
    let desc = ModelDesc::from_gguf(&g).map_err(ctx("Modellbeschreibung"))?;
    let n_gen: usize = args[2].parse().map_err(ctx("n"))?;
    let threads = threads_arg(args)?;
    let prompt = prompt_arg(args)?;
    let mut dump = match flag_value(args, "--dump-logits") {
        Some(p) => Some(std::fs::File::create(p).map_err(ctx("Logit-Datei anlegen"))?),
        None => None,
    };
    let forced = forced_arg(args)?;
    let ids = tok.encode(&prompt, true);
    println!("prompt_tokens={:?}", ids);
    let mut m = CpuModel::new(&g, desc, threads);
    let t0 = Instant::now();
    let mut logits = Vec::new();
    for &t in &ids {
        logits = m.forward(t);
    }
    let t_prompt = t0.elapsed().as_secs_f64();
    let t1 = Instant::now();
    let mut out = Vec::new();
    for step in 0..n_gen {
        let mut probs = logits.clone();
        ultar_infer::cpu::ops::softmax_inplace(&mut probs);
        let top = top_k(&probs, 10);
        // --force: vorgegebene Folge einspeisen (Vergleich ohne Auseinanderlaufen), sonst greedy
        let next = forced
            .as_ref()
            .and_then(|f| f.get(step).copied())
            .unwrap_or(top[0] as u32);
        if let Some(f) = dump.as_mut() {
            let bytes: Vec<u8> = logits.iter().flat_map(|v| v.to_le_bytes()).collect();
            f.write_all(&bytes).map_err(ctx("Logits schreiben"))?;
        }
        print_step(&tok, step, next, &top, &probs);
        out.push(next);
        if step + 1 < n_gen {
            logits = m.forward(next);
        }
    }
    let t_gen = t1.elapsed().as_secs_f64();
    println!("ids={:?}", out);
    println!("text={:?}", tok.decode(&out, true));
    println!(
        "zeit: prompt {} Token {:.2} s ({:.3} s/Token), erzeugen {} Token {:.2} s ({:.3} s/Token), threads={}",
        ids.len(),
        t_prompt,
        t_prompt / ids.len().max(1) as f64,
        n_gen,
        t_gen,
        t_gen / (n_gen.max(2) - 1) as f64,
        threads
    );
    Ok(())
}

/// `--threads N`, sonst alle Kerne
fn threads_arg(args: &[String]) -> Result<usize, String> {
    Ok(match flag_value(args, "--threads") {
        Some(v) => v.parse().map_err(ctx("--threads"))?,
        None => std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1),
    })
}

/// Prompt (Text oder `@datei`), mit `--chat` in der ChatML-Vorlage
fn prompt_arg(args: &[String]) -> Result<String, String> {
    let mut prompt = text_arg(&args[1])?;
    if args.iter().any(|a| a == "--chat") {
        prompt = chatml(
            &[ChatMsg {
                role: "user",
                content: &prompt,
            }],
            true,
            false,
        );
    }
    Ok(prompt)
}

/// `--force <ids|@datei>`: vorgegebene Tokenfolge
fn forced_arg(args: &[String]) -> Result<Option<Vec<u32>>, String> {
    Ok(match flag_value(args, "--force") {
        Some(s) => Some(
            text_arg(s)?
                .trim()
                .trim_matches(|c| c == '[' || c == ']')
                .split(',')
                .filter(|t| !t.trim().is_empty())
                .map(|t| t.trim().parse())
                .collect::<Result<_, _>>()
                .map_err(ctx("--force Token-ID"))?,
        ),
        None => None,
    })
}

/// Eine Zeile je Schritt: gewaehltes Token, Argmax, Stueck, Top-10 mit Wahrscheinlichkeit
fn print_step(tok: &Tokenizer, step: usize, next: u32, top: &[usize], probs: &[f32]) {
    let tops: Vec<String> = top
        .iter()
        .map(|&i| format!("{}:{:.6}", i, probs[i]))
        .collect();
    println!(
        "step={} id={} argmax={} piece={:?} top={}",
        step,
        next,
        top[0],
        tok.decode(&[next], true),
        tops.join(",")
    );
}

fn tensors(p: &Path) -> Res {
    let g = Gguf::open(p).map_err(ctx("Modell oeffnen"))?;
    for t in &g.tensors {
        println!(
            "{:<40} {:>6?} {:?} off={} bytes={}",
            t.name, t.ty, t.dims, t.offset, t.n_bytes
        );
    }
    Ok(())
}

type Res = Result<(), Box<dyn std::error::Error>>;

/// Fehler mit dem, was gerade geschah (`Modell oeffnen: …`)
fn ctx<E: std::fmt::Display>(what: &'static str) -> impl FnOnce(E) -> String {
    move |e| format!("{what}: {e}")
}

fn vkinfo() -> Res {
    let ctx = vk::open()?;
    println!("{:#?}", ctx.info());
    Ok(())
}

/// Modell oeffnen und Gewichte auf die Grafik bringen (mit Zeitmessung)
fn load(p: &Path) -> Result<(vk::Ctx, Gguf, vk::Weights), Box<dyn std::error::Error>> {
    let t0 = Instant::now();
    let ctx = vk::open()?;
    let t1 = Instant::now();
    let g = Gguf::open(p)?;
    let t2 = Instant::now();
    let w = vk::Weights::load(&ctx, &g, p)?;
    let t3 = Instant::now();
    let touch = vk::bench::touch_weights(&ctx, &w)?;
    println!(
        "Laden: Vulkan {:.2} s, GGUF {:.2} s, Gewichte {:?} {:.2} GB in {} Fenstern {:.2} s, erster Grafikzugriff auf alles {:.2} s, gesamt {:.2} s",
        (t1 - t0).as_secs_f64(),
        (t2 - t1).as_secs_f64(),
        w.mode,
        w.bytes as f64 / 1e9,
        w.n_windows(),
        (t3 - t2).as_secs_f64(),
        touch,
        t0.elapsed().as_secs_f64()
    );
    Ok((ctx, g, w))
}

fn peak() -> Res {
    let ctx = vk::open()?;
    vk::bench::peak(&ctx)?;
    Ok(())
}

fn disp() -> Res {
    let ctx = vk::open()?;
    vk::bench::disp(&ctx)?;
    Ok(())
}

fn bw(p: Option<&Path>) -> Res {
    match p {
        Some(p) => {
            let (ctx, g, w) = load(p)?;
            vk::bench::bw(&ctx, Some((&g, &w)))?;
        }
        None => {
            let ctx = vk::open()?;
            vk::bench::bw(&ctx, None)?;
        }
    }
    Ok(())
}

fn mmbench(rest: &[String]) -> Res {
    let mut cols: Vec<u32> = rest.iter().filter_map(|s| s.parse().ok()).collect();
    if cols.is_empty() {
        cols = vec![16, 64, 128];
    }
    vk::bench::mmbench(&vk::open()?, &cols)?;
    Ok(())
}

fn kbench(p: &Path, rest: &[String]) -> Res {
    let (ctx, g, w) = load(p)?;
    let mut cols: Vec<u32> = rest.iter().filter_map(|s| s.parse().ok()).collect();
    if cols.is_empty() {
        cols = vec![1, 4, 16];
    }
    let ceiling = std::env::var("ULTAR_CEILING")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0.0);
    let ceiling = if ceiling > 0.0 {
        ceiling
    } else {
        vk::bench::bw(&ctx, Some((&g, &w)))?
    };
    vk::bench::kbench(&ctx, &g, &w, ceiling, &cols)?;
    Ok(())
}

fn tokbench(p: &Path, rest: &[String]) -> Res {
    let (ctx, g, w) = load(p)?;
    let ns: Vec<u32> = rest
        .first()
        .map(|s| s.split(',').filter_map(|v| v.parse().ok()).collect())
        .unwrap_or_else(|| vec![1]);
    let tokens = rest.get(1).and_then(|s| s.parse().ok()).unwrap_or(20);
    for n in ns {
        vk::tokbench::tokbench(&ctx, &g, &w, n, tokens)?;
    }
    Ok(())
}

fn kcheck(p: &Path) -> Res {
    let (ctx, g, w) = load(p)?;
    let res = vk::check::run_all(&ctx, &g, &w)?;
    let bad = res.iter().filter(|r| !r.ok).count();
    println!("{} Pruefungen, {} fehlerhaft", res.len(), bad);
    if bad > 0 {
        std::process::exit(1);
    }
    Ok(())
}
