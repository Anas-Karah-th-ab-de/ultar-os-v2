//! Building and testing a code project with the toolchain of the package (`/app/rust`):
//! `cargo` from the toolchain, offline, with the vendored crates of the app SDK only. The
//! toolchain's host is `x86_64-unknown-linux-musl`, so the app, the SDK's build scripts and proc
//! macros are all built for it (no `--target`: then cargo gives the flags to all of them) and
//! linked by the toolchain's own `rust-lld` with musl's start files – no C compiler, no system
//! library; the app is static like every app. The build folder lies in the service's data
//! area, never in the documents.
//!
//! What a build tells the model is short: the first errors in the compiler's short form
//! (`src/lib.rs:12:5: error[E0308]: mismatched types`), how many warnings, and on success where
//! the program now lies. `code_test` builds the tests the same way and runs each test program
//! itself – in a cell that reaches no file and no network ([`crate::cell`]), with a cleared
//! environment, in an empty folder, with a time limit.

use crate::project::{self, Code, PAYLOAD, PROGRAM};
use crate::run::{run, Ran};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

/// The target every app is built for.
pub const TARGET: &str = "x86_64-unknown-linux-musl";
/// Longest build.
pub const BUILD_LIMIT: Duration = Duration::from_secs(15 * 60);
/// Longest run of one test program.
pub const TEST_LIMIT: Duration = Duration::from_secs(60);
/// Most errors told.
const MAX_ERRORS: usize = 12;

/// The toolchain: `bin/cargo`, `bin/rustc`, its `lib/rustlib`, and the app SDK in `sdk/`
/// (`sdk/vendor` the vendored crates).
#[derive(Debug, Clone)]
pub struct Toolchain {
    /// Its folder.
    pub root: PathBuf,
    /// The program a test runs in ([`crate::cell`]).
    pub cell: PathBuf,
}

/// What the compiler said.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Said {
    /// Errors in the short form.
    pub errors: Vec<String>,
    /// Warnings in the short form.
    pub warnings: Vec<String>,
    /// The programs it made (`executable` of an artifact).
    pub programs: Vec<(String, PathBuf)>,
}

/// Reads cargo's `--message-format=json-diagnostic-short` lines.
pub fn read_messages(stdout: &str) -> Said {
    let mut said = Said::default();
    for line in stdout.lines().filter(|l| l.starts_with('{')) {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        match v["reason"].as_str() {
            Some("compiler-message") => {
                let m = &v["message"];
                let text = m["rendered"].as_str().unwrap_or("").trim().to_owned();
                match m["level"].as_str() {
                    Some("error") if !text.starts_with("error: aborting") => said.errors.push(text),
                    Some("warning")
                        if !text.contains("warning emitted")
                            && !text.contains("warnings emitted") =>
                    {
                        said.warnings.push(text);
                    }
                    _ => {}
                }
            }
            Some("compiler-artifact") => {
                if let Some(exe) = v["executable"].as_str() {
                    let kind = v["target"]["name"].as_str().unwrap_or("").to_owned();
                    said.programs.push((kind, PathBuf::from(exe)));
                }
            }
            _ => {}
        }
    }
    said
}

impl Toolchain {
    /// Whether the toolchain is there.
    pub fn present(&self) -> bool {
        self.root.join("bin/cargo").is_file() && self.root.join("sdk/vendor").is_dir()
    }

    fn lld(&self) -> PathBuf {
        self.root
            .join("lib/rustlib/x86_64-unknown-linux-musl/bin/rust-lld")
    }

    /// `cargo <verb>` for the project `dir`, its build folder in `data`.
    fn cargo(&self, verb: &[&str], dir: &Path, data: &Path, word: &str) -> Command {
        let quote = |p: &Path| toml::Value::String(p.to_string_lossy().into_owned()).to_string();
        // the cell's own /tmp is small (128 MiB): the compilers' scratch goes to the data area
        let _ = std::fs::create_dir_all(data.join("tmp"));
        let mut c = Command::new(self.root.join("bin/cargo"));
        c.env_clear()
            .env("TMPDIR", data.join("tmp"))
            .env("PATH", self.root.join("bin"))
            .env("LD_LIBRARY_PATH", self.root.join("lib"))
            .env("HOME", data.join("home"))
            .env("CARGO_HOME", data.join("cargo"))
            .env("CARGO_TARGET_DIR", data.join("bau").join(word))
            .env("RUSTC", self.root.join("bin/rustc"))
            .env("CARGO_TERM_COLOR", "never")
            .current_dir(dir)
            .args(verb)
            // four compilers at most: a first build of the SDK stays below 2 GiB (13.12.2026,
            // 1.5 GiB measured on Linux with four), whatever the number of cores
            .args(["--offline", "--release", "--jobs", "4"])
            .args(["--message-format=json-diagnostic-short", "--manifest-path"])
            .arg(dir.join("Cargo.toml"))
            .args(["--config", "source.crates-io.replace-with=\"vendored\""])
            .arg("--config")
            .arg(format!("source.vendored.directory={}", quote(&self.root.join("sdk/vendor"))))
            .arg("--config")
            .arg(format!("target.{TARGET}.linker={}", quote(&self.lld())))
            .arg("--config")
            .arg(format!(
                "target.{TARGET}.rustflags=[\"-C\",\"linker-flavor=ld.lld\",\"-C\",\"link-self-contained=yes\",\"-L\",{}]",
                quote(&self.root.join("lib"))
            ));
        c
    }

    fn prepare(&self, dir: &Path, data: &Path) -> Result<Code, String> {
        if !self.present() {
            return Err("the Rust toolchain of the Code-Werkstatt is missing on this device; it comes with the app's package".to_owned());
        }
        let code = project::load(dir).ok_or("this folder is not a code project of code_start")?;
        let findings = strangers(dir)
            .into_iter()
            .chain(crate::files::judge_all(dir));
        let findings: Vec<String> = findings.map(|f| f.to_string()).collect();
        if !findings.is_empty() {
            return Err(format!(
                "not built; the judge found:\n{}",
                findings.join("\n")
            ));
        }
        for sub in ["home", "cargo", "bau"] {
            std::fs::create_dir_all(data.join(sub))
                .map_err(|_| "the data area cannot be written")?;
        }
        let toml = project::cargo_toml(&code, &self.root.join("sdk"));
        project::write_whole(&dir.join("Cargo.toml"), toml.as_bytes())
            .map_err(|_| "Cargo.toml could not be written")?;
        Ok(code)
    }

    /// `code_build`: builds the program and puts it into the payload; the version goes up.
    pub fn build(&self, dir: &Path, data: &Path) -> Result<String, String> {
        let mut code = self.prepare(dir, data)?;
        let word = code.id.rsplit('.').next().unwrap_or("app").to_owned();
        let ran = run(
            self.cargo(&["build", "--bins"], dir, data, &word),
            BUILD_LIMIT,
        )
        .map_err(|_| "cargo of the toolchain could not be started")?;
        let said = read_messages(&ran.stdout);
        if !ran.passed() {
            return Err(failed("build", &ran, &said));
        }
        let built = data.join("bau").join(&word).join("release").join(PROGRAM);
        let program = dir.join(PAYLOAD).join(PROGRAM);
        std::fs::create_dir_all(dir.join(PAYLOAD)).map_err(|_| "payload cannot be made")?;
        std::fs::copy(&built, &program).map_err(|_| "the built program was not found")?;
        set_executable(&program)?;
        code.version = project::next_version(&code.version);
        project::save(dir, &code).map_err(|_| "the manifest could not be written")?;
        let mut text = format!(
            "built: the program is in payload/{PROGRAM}, app {} version {}; build_package packs it",
            code.id, code.version
        );
        warnings(&mut text, &said);
        Ok(text)
    }

    /// `code_test`: builds the logic's tests and runs every test program.
    pub fn test(&self, dir: &Path, data: &Path) -> Result<String, String> {
        let code = self.prepare(dir, data)?;
        let word = code.id.rsplit('.').next().unwrap_or("app").to_owned();
        let verb = ["test", "--no-run", "--lib", "--tests"];
        let ran = run(self.cargo(&verb, dir, data, &word), BUILD_LIMIT)
            .map_err(|_| "cargo of the toolchain could not be started")?;
        let said = read_messages(&ran.stdout);
        if !ran.passed() {
            return Err(failed("test build", &ran, &said));
        }
        if !self.cell.is_file() {
            return Err("no test was run: the cell the tests run in (ultar-codewerk-zelle) is missing in this package".to_owned());
        }
        let empty = data.join("leer");
        let _ = std::fs::remove_dir_all(&empty);
        std::fs::create_dir_all(&empty).map_err(|_| "the data area cannot be written")?;
        let mut report = String::new();
        let mut all_passed = true;
        for (name, exe) in &said.programs {
            let mut c = Command::new(&self.cell);
            c.arg(exe)
                .env_clear()
                .env("RUST_TEST_THREADS", "1")
                .current_dir(&empty);
            let ran = run(c, TEST_LIMIT).map_err(|_| "a test program could not be started")?;
            all_passed &= ran.passed();
            report.push_str(&test_summary(name, &ran));
        }
        if said.programs.is_empty() {
            report.push_str("no test programs were built\n");
        }
        warnings(&mut report, &said);
        if all_passed {
            Ok(report)
        } else {
            Err(report)
        }
    }
}

fn set_executable(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
        .map_err(|_| "the program could not be made executable".to_owned())
}

fn warnings(text: &mut String, said: &Said) {
    if !said.warnings.is_empty() {
        text.push_str(&format!(
            "\n{} warnings, first: {}",
            said.warnings.len(),
            said.warnings[0]
        ));
    }
}

fn failed(what: &str, ran: &Ran, said: &Said) -> String {
    if ran.timed_out {
        return format!("the {what} took longer than its limit and was stopped");
    }
    if said.errors.is_empty() {
        let tail: Vec<&str> = ran.stderr.lines().rev().take(12).collect();
        let tail: Vec<&str> = tail.into_iter().rev().collect();
        return format!("the {what} failed:\n{}", tail.join("\n"));
    }
    let mut text = format!("the {what} failed with {} errors:\n", said.errors.len());
    for e in said.errors.iter().take(MAX_ERRORS) {
        text.push_str(e);
        text.push('\n');
    }
    text
}

/// What one test program reported: its result line and the output of failed tests.
pub fn test_summary(name: &str, ran: &Ran) -> String {
    let mut out = String::new();
    if ran.timed_out {
        return format!(
            "{name}: stopped after {} s (a test does not end)\n",
            TEST_LIMIT.as_secs()
        );
    }
    let mut keep = false;
    for line in ran.stdout.lines() {
        if line.starts_with("---- ") || line == "failures:" {
            keep = true;
        }
        if line.starts_with("test result:") {
            out.push_str(&format!("{name}: {line}\n"));
            keep = false;
        } else if keep && out.len() < 4000 {
            out.push_str(line);
            out.push('\n');
        }
    }
    if out.is_empty() {
        out = format!("{name}: ended with {:?} without a result line\n", ran.code);
    }
    out
}

/// Files in `src/` and `tests/` the helper could not have written (the build would take them).
fn strangers(dir: &Path) -> Vec<crate::rules::Finding> {
    let mut out = Vec::new();
    for top in ["src", "tests"] {
        let mut open = vec![(dir.join(top), top.to_owned())];
        while let Some((folder, rel)) = open.pop() {
            let Ok(entries) = std::fs::read_dir(&folder) else {
                continue;
            };
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                let rel = format!("{rel}/{name}");
                let kind = e.file_type().ok();
                if kind.is_some_and(|k| k.is_dir())
                    && out.len() < 32
                    && rel.matches('/').count() < 3
                {
                    open.push((e.path(), rel));
                } else if !kind.is_some_and(|k| k.is_file()) || !crate::rules::path_ok(&rel) {
                    out.push(crate::rules::Finding {
                        file: rel,
                        line: 1,
                        what: "a file or link the workshop does not build from; remove it"
                            .to_owned(),
                    });
                }
            }
        }
    }
    out
}
