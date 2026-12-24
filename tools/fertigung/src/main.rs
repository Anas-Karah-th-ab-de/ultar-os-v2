//! `ultar-fertigung` – the production line of KM devices (OFFEN-PLAN 7.17; `docs/DEVICE-IDENTITY.md` §12
//! "Manufacturer certificate").
//!
//! ```text
//! ultar-fertigung keygen --out <secret file>              a root or line key (0600, never overwritten); prints its public half
//! ultar-fertigung line --root <key> --key <public> --model KM1 --from 1 --until 500 --days 90 --out <line.cert>
//!                                                         offline: what the root allows this production line
//! ultar-fertigung device --line <key> --cert <line.cert> --roots <dir> --revision A0 --book <dir> --request <file>
//!                        --out <device.km>                at the line: the next number and the certificate for one
//!                                                         device (`ultar-ident request` on it, then `accept`)
//! ultar-fertigung check --roots <dir> --certificate <device.km> [--question <text> --proof <hex>]
//!                                                         a buyer: does it come from KM, is this the device
//!                                                         (`ultar-ident prove <text>` on it)
//! ultar-fertigung book --roots <dir> --book <dir>         every entry and every certificate of the book
//! ```
//! <key>: a secret file of `keygen`, or `ext:<name>` for a key service or token (`ultar-signer`). The root's steps
//! belong to a computer without a network: `tools/release/key-ceremony.sh geraete-wurzel`, `geraete-linie`.
//! Exit code 0 only when everything held; the last line says `FERTIGUNG: …`.

mod book;

use book::{hex, unhex, Book};
use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};
use ultar_ident::maker::{self, Certificate, Line};
use ultar_ident::SerialNumber;
use ultar_signer::Ed25519Key;

type Answer = Result<String, String>;

struct Options(BTreeMap<String, String>);

impl Options {
    fn read(args: &[String]) -> Result<Self, String> {
        let mut out = BTreeMap::new();
        for pair in args.chunks(2) {
            match pair {
                [name, value] if name.starts_with("--") => out.insert(name.clone(), value.clone()),
                _ => return Err(format!("{}: missing value", pair[0])),
            };
        }
        Ok(Self(out))
    }

    fn get(&self, name: &str) -> Result<&str, String> {
        let value = self.0.get(name).map(String::as_str);
        value.ok_or_else(|| format!("{name} missing"))
    }

    fn number<T: std::str::FromStr>(&self, name: &str) -> Result<T, String> {
        let text = self.get(name)?;
        text.parse().map_err(|_| format!("{name} {text}: not a number"))
    }

    fn text(&self, name: &str) -> Result<String, String> {
        let path = self.get(name)?;
        fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))
    }

    fn roots(&self) -> Result<Vec<maker::Key>, String> {
        let folder = self.get("--roots")?;
        let roots = maker::roots(Path::new(folder));
        if roots.is_empty() {
            return Err(format!("no *.ed25519 with a KM root in {folder}"));
        }
        Ok(roots)
    }

    /// A signing key; its file must be private.
    fn key(&self, name: &str) -> Result<Ed25519Key, String> {
        Ed25519Key::open(self.get(name)?, |path| {
            let mut file = fs::File::open(path).map_err(|e| format!("{path}: {e}"))?;
            let meta = file.metadata().map_err(|e| format!("{path}: {e}"))?;
            use std::os::unix::fs::PermissionsExt;
            if meta.permissions().mode() & 0o077 != 0 {
                return Err(format!("{path}: readable by others (chmod 600)"));
            }
            let mut text = String::new();
            file.read_to_string(&mut text).map_err(|e| format!("{path}: {e}"))?;
            unhex(text.trim()).ok_or_else(|| format!("{path}: not a key of keygen"))
        })
    }
}

fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map(|d| d.as_secs()).unwrap_or(0)
}

/// A new file; an existing one is never replaced.
fn write_new(path: &str, text: &str, mode: u32) -> Result<(), String> {
    let new = OpenOptions::new().write(true).create_new(true).mode(mode).open(path);
    new.and_then(|mut f| {
        f.write_all(text.as_bytes())?;
        f.sync_all()
    })
    .map_err(|e| format!("{path}: {e}"))
}

fn keygen(o: &Options) -> Answer {
    let mut secret = [0u8; 32];
    getrandom::getrandom(&mut secret).map_err(|e| e.to_string())?;
    write_new(o.get("--out")?, &format!("{}\n", hex(&secret)), 0o600)?;
    let public = Ed25519Key::from_secret(&secret).public();
    secret.fill(0);
    println!("public {}", hex(&public));
    Ok(format!("key in {}", o.get("--out")?))
}

fn line(o: &Options) -> Answer {
    let root = o.key("--root")?;
    let (from, until): (u32, u32) = (o.number("--from")?, o.number("--until")?);
    let model = o.get("--model")?.to_ascii_uppercase();
    if from > until || SerialNumber::new(&model, "A0", until).is_none() {
        return Err(format!("no serial numbers {model} {from}..{until}"));
    }
    let days: u64 = o.number("--days")?;
    let begins = now();
    let line = Line {
        key: unhex(o.get("--key")?).ok_or("--key: not a public key (64 hexadecimal digits)")?,
        model,
        numbers: (from, until),
        time: (begins, begins + days.min(3660) * 86400),
    };
    if line.key == root.public() {
        return Err("the line's key is the root itself".into());
    }
    let text = line.certify(|m| root.sign(m)).map_err(|e| e.to_string())?;
    write_new(o.get("--out")?, &format!("{text}\n"), 0o644)?;
    Ok(format!("{} {from}..{until} for {days} days", line.model))
}

fn device(o: &Options) -> Answer {
    let (roots, signer) = (o.roots()?, o.key("--line")?);
    let line_text = o.text("--cert")?;
    let line = Line::check(line_text.trim_end(), &roots).map_err(|e| e.to_string())?;
    if line.key != signer.public() {
        return Err("--cert is for another key than --line".into());
    }
    let key = maker::check_request(&o.text("--request")?).map_err(|e| e.to_string())?;
    let mut book = Book::open(Path::new(o.get("--book")?)).map_err(|e| e.to_string())?;
    let known = book.of(&key).cloned();
    if let Some(text) = known.as_ref().and_then(|c| fs::read_to_string(book.certificate(&c.serial)).ok()) {
        return hand_over(o, &roots, &text, "again");
    }
    let new = match known {
        Some(entry) => entry,
        None => {
            let next = book.next(&line).ok_or("the line has used up its numbers")?;
            let revision = o.get("--revision")?;
            let serial = SerialNumber::new(&line.model, revision, next);
            Certificate {
                serial: serial.ok_or_else(|| format!("--revision {revision}: two characters"))?,
                key,
                made: now(),
            }
        }
    };
    if !line.allows(&new.serial, new.made) {
        return Err(maker::Refusal::Range.to_string());
    }
    if book.of(&key).is_none() {
        book.add(new.clone()).map_err(|e| e.to_string())?;
    }
    let text = maker::issue(&line, &line_text, &new, |m| signer.sign(m)).map_err(|e| e.to_string())?;
    let kept = book.certificate(&new.serial);
    write_new(&kept.to_string_lossy(), &text, 0o644)?;
    hand_over(o, &roots, &text, "new")
}

/// Checks a certificate as the device will, then writes it out.
fn hand_over(o: &Options, roots: &[maker::Key], text: &str, how: &str) -> Answer {
    let found = maker::check(text, roots).map_err(|e| e.to_string())?;
    write_new(o.get("--out")?, text, 0o644)?;
    Ok(format!("{} ({how})", found.serial))
}

fn check(o: &Options) -> Answer {
    let found = maker::check(&o.text("--certificate")?, &o.roots()?).map_err(|e| e.to_string())?;
    let serial = &found.serial;
    if o.0.contains_key("--question") {
        maker::check_proof(&found, o.get("--question")?, o.get("--proof")?).map_err(|e| e.to_string())?;
        return Ok(format!("{serial}: from KM, and this is the device"));
    }
    Ok(format!("{serial}: certificate from KM; the device itself is not asked (--question)"))
}

fn whole_book(o: &Options) -> Answer {
    let roots = o.roots()?;
    let book = Book::open(Path::new(o.get("--book")?)).map_err(|e| e.to_string())?;
    for entry in &book.entries {
        let path = book.certificate(&entry.serial);
        let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        if maker::check(&text, &roots).as_ref() != Ok(entry) {
            return Err(format!("{}: does not match the book", path.display()));
        }
    }
    Ok(format!("{} devices in the book, every certificate holds", book.entries.len()))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let run = match args.first().map(String::as_str) {
        Some("keygen") => keygen,
        Some("line") => line,
        Some("device") => device,
        Some("check") => check,
        Some("book") => whole_book,
        _ => {
            eprintln!("usage: ultar-fertigung keygen|line|device|check|book --… (see the source header)");
            return ExitCode::from(2);
        }
    };
    match Options::read(&args[1..]).and_then(|o| run(&o)) {
        Ok(text) => {
            println!("FERTIGUNG: OK ({text})");
            ExitCode::SUCCESS
        }
        Err(e) => {
            println!("FERTIGUNG: FEHLER ({e})");
            ExitCode::FAILURE
        }
    }
}
