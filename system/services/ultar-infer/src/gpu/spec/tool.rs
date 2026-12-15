//! Befehle `spec` (Spekulation messen und mit dem Verfahren ohne Entwurf vergleichen) und `vocab`
//! (Teilvokabular fuer den Entwurfskopf)

use super::*;

/// Bezug ohne Entwurf: Token und mittlere t/s ueber `runs` Laeufe
fn baseline(
    m: &mut GpuModel,
    ids: &[u32],
    n: u32,
    eos: &[u32],
    runs: usize,
) -> VkResult<(Vec<u32>, f64)> {
    let mut base = vec![];
    let mut tbase = vec![];
    for _ in 0..runs.max(1) {
        let (out, _, tg) = crate::gpu::run::generate(m, ids, n, 16, 1, eos)?;
        tbase.push((out.len().max(2) - 1) as f64 / tg);
        base = out;
    }
    Ok((base, crate::gpu::run::mean_sd(&tbase).0))
}

/// Ergebnis eines k ausgeben (t/s, Annahme, Verteilung, Profil)
fn report(k: u32, rows: u32, st: &SpecStats, tps: &[f64], out: &[u32], base: &[u32], v: bool) {
    let same = out == base;
    let diff = out.iter().zip(base).position(|(a, b)| a != b);
    let (mu, sd) = crate::gpu::run::mean_sd(tps);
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
    if !same && v {
        println!("  spec: {:?}\n  base: {:?}", out, base);
    }
}

/// `spec <modell> <prompt|@datei> <n> [--chat] [--k 1,2,3] [--vocab R] [--runs R]`: MTP-Spekulation, Vergleich mit
/// dem Verfahren ohne Entwurf (Token muessen gleich sein), t/s und Annahmequote je k
pub fn cli(args: &[String]) -> Res {
    let (ctx, g, w, _) = cli::load(std::path::Path::new(&args[0]))?;
    let tok = Tokenizer::from_gguf(&g)?;
    let ids = cli::prompt_ids(&g, &tok, &args[1], cli::flag(args, "--chat"))?;
    let n: u32 = args[2].parse()?;
    let mut o = cli::opts(args);
    o.snapshots = true;
    let mut m = GpuModel::new(&ctx, &g, &w, o)?;
    let eos = crate::gpu::run::eos_ids(&g, &tok);
    let runs: usize = cli::value(args, "--runs", 1usize);
    let (base, mb) = baseline(&mut m, &ids, n, &eos, runs)?;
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
        report(
            k,
            rows,
            &last.1,
            &tps,
            &last.0,
            &base,
            cli::flag(args, "-v"),
        );
    }
    Ok(())
}

/// `vocab <modell> <ausgabe> <n> [--arabic] <dateien...>`: Token-Haeufigkeit ueber Textdateien, die n haeufigsten IDs
/// (u32 LE) fuer den Entwurfskopf (`spec --subset`); Abdeckung je Datei wird ausgegeben. `--arabic` nimmt dazu alle
/// Token mit arabischer Schrift (Qwen4: 8828) – ein kleiner arabischer Textbestand deckt sie nicht ab, und ein
/// fehlendes Token senkt die Annahme der Entwuerfe (gemessen 15.12.: ohne sie Arabisch 75 → 62 %).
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
    let arabic = args[3..].iter().any(|a| a == "--arabic");
    for f in args[3..].iter().filter(|a| !a.starts_with("--")) {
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
    if arabic {
        let n_tok = (tok.n_vocab() as usize).min(nv) as u32;
        sel.extend((0..n_tok).filter(|&t| arabic_script(&tok.token_bytes(t, false))));
    }
    sel.sort_unstable();
    sel.dedup();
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

/// Enthalten die Bytes eines Tokens arabische Schrift? (UTF-8 von U+0600..U+06FF, U+0750..U+077F: Lead-Bytes
/// D8..DB, DD; Darstellungsformen U+FB50..U+FDFF, U+FE70..U+FEFF: EF AD.., EF BB..; auch Teilstuecke)
fn arabic_script(b: &[u8]) -> bool {
    b.iter().any(|&c| (0xD8..=0xDB).contains(&c) || c == 0xDD)
        || b.windows(2).any(|w| w == [0xEF, 0xAD] || w == [0xEF, 0xBB])
}
