//! `ultar-i18n` – language pack tools.
//!
//! * `new <tag> [--name NAME] [--rtl] [--script SCRIPT] [--root REPO] [--out DIR]` lays out a pack
//!   (`lang.toml` and one `<part>.ftl` per part with every key of the Arabic reference to fill in).
//! * `check [--root REPO] [PACK-DIR …]` prints the coverage per language in percent: the languages
//!   kept in the source tree (`<crate>/locales/<tag>.ftl`) and the given pack folders.
//! * `test-langs [--root REPO] [--out DIR]` writes the test packs `xx-long` and `xx-rtl`.
//!
//! Exit codes: 0 = done, 2 = wrong usage or failure. Output language follows `ULTAR_LANG`.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use ultar_i18n::tooling::{find_parts, new_info, pack_coverage, test_pack, tree_coverage};
use ultar_i18n::tooling::{scaffold, Coverage, PartSource};
use ultar_i18n::{Arg, Direction, Lang, Translator};

const EXIT_USAGE: u8 = 2;
const BUILT_IN_FILES: [&str; 2] = ["ar", "en"];

/// Parsed command line: command, positional arguments and `--flag value` options.
struct Args {
    command: String,
    positional: Vec<String>,
    name: Option<String>,
    script: Option<String>,
    root: PathBuf,
    out: Option<PathBuf>,
    rtl: bool,
}

fn parse(mut list: impl Iterator<Item = String>) -> Option<Args> {
    let mut args = Args {
        command: list.next()?,
        positional: Vec::new(),
        name: None,
        script: None,
        root: PathBuf::from("."),
        out: None,
        rtl: false,
    };
    while let Some(arg) = list.next() {
        match arg.as_str() {
            "--rtl" => args.rtl = true,
            "--name" => args.name = Some(list.next()?),
            "--script" => args.script = Some(list.next()?),
            "--root" => args.root = PathBuf::from(list.next()?),
            "--out" => args.out = Some(PathBuf::from(list.next()?)),
            flag if flag.starts_with("--") => return None,
            _ => args.positional.push(arg),
        }
    }
    Some(args)
}

fn print_coverage(tr: &Translator, coverage: &Coverage) {
    let count = |n: usize| Arg::Int(i64::try_from(n).unwrap_or(i64::MAX));
    let percent = count(coverage.percent());
    println!(
        "{}",
        tr.t_args(
            "i18n.tool.coverage",
            &[
                ("tag", Arg::Str(&coverage.tag)),
                ("percent", percent),
                ("present", count(coverage.present)),
                ("total", count(coverage.total)),
            ],
        )
    );
    for (part, present, total) in &coverage.parts {
        let args = [
            ("part", Arg::Str(part)),
            ("present", count(*present)),
            ("total", count(*total)),
        ];
        println!("  {}", tr.t_args("i18n.tool.coverage_part", &args));
    }
}

/// Pack folders: a folder with `lang.toml` itself, or a root holding such folders.
fn pack_dirs(given: &[String]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for dir in given.iter().map(PathBuf::from) {
        if dir.join("lang.toml").is_file() {
            out.push(dir);
        } else if let Ok(list) = std::fs::read_dir(&dir) {
            let mut found: Vec<PathBuf> = list
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.join("lang.toml").is_file())
                .collect();
            found.sort();
            out.extend(found);
        }
    }
    out
}

fn tree_tags(parts: &[PartSource]) -> BTreeSet<String> {
    let mut tags = BTreeSet::new();
    for part in parts {
        let Ok(list) = std::fs::read_dir(&part.dir) else {
            continue;
        };
        for entry in list.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if let Some(tag) = name.strip_suffix(".ftl") {
                if !BUILT_IN_FILES.contains(&tag) {
                    tags.insert(tag.to_string());
                }
            }
        }
    }
    tags
}

fn check(tr: &Translator, parts: &[PartSource], args: &Args) {
    for tag in tree_tags(parts) {
        print_coverage(tr, &tree_coverage(parts, &tag));
    }
    for dir in pack_dirs(&args.positional) {
        print_coverage(tr, &pack_coverage(parts, &dir));
    }
}

fn report(tr: &Translator, result: std::io::Result<PathBuf>) -> ExitCode {
    match result {
        Ok(dir) => {
            let dir = dir.display().to_string();
            println!(
                "{}",
                tr.t_args("i18n.tool.created", &[("dir", Arg::Str(&dir))])
            );
            ExitCode::SUCCESS
        }
        Err(error) => {
            let reason = error.to_string();
            eprintln!(
                "{}",
                tr.t_args("i18n.tool.failed", &[("reason", Arg::Str(&reason))])
            );
            ExitCode::from(EXIT_USAGE)
        }
    }
}

fn run(tr: &Translator, args: &Args, parts: &[PartSource]) -> ExitCode {
    let out = args.out.clone().unwrap_or_else(|| PathBuf::from("."));
    match (args.command.as_str(), args.positional.as_slice()) {
        ("new", [tag]) => {
            let direction = if args.rtl {
                Direction::Rtl
            } else {
                Direction::Ltr
            };
            let script = args.script.clone().unwrap_or_else(|| String::from("Latn"));
            let name = args.name.clone().unwrap_or_else(|| tag.clone());
            let info = new_info(tag, &name, direction, script.leak());
            report(tr, scaffold(parts, &info, &out))
        }
        ("check", _) => {
            check(tr, parts, args);
            ExitCode::SUCCESS
        }
        ("test-langs", []) => {
            let long = test_pack(parts, "xx-long", &out);
            let code = report(tr, long);
            if code != ExitCode::SUCCESS {
                return code;
            }
            report(tr, test_pack(parts, "xx-rtl", &out))
        }
        _ => {
            eprintln!("{}", tr.t("i18n.tool.usage"));
            ExitCode::from(EXIT_USAGE)
        }
    }
}

fn main() -> ExitCode {
    let tr = Translator::new(Lang::from_env());
    let Some(args) = parse(std::env::args().skip(1)) else {
        eprintln!("{}", tr.t("i18n.tool.usage"));
        return ExitCode::from(EXIT_USAGE);
    };
    let parts = find_parts(Path::new(&args.root));
    if parts.is_empty() {
        let dir = args.root.display().to_string();
        eprintln!(
            "{}",
            tr.t_args("i18n.tool.no_parts", &[("dir", Arg::Str(&dir))])
        );
        return ExitCode::from(EXIT_USAGE);
    }
    run(&tr, &args, &parts)
}
