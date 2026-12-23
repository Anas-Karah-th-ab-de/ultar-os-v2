//! `lebenslauf` – the person and the administrator of the life cycle test (`tools/kern-test/lebenszyklus.sh`).
//!
//! ```text
//! lebenslauf --stick                                  in the machine, a oneshot service of ultar-init (root)
//! lebenslauf entschluesseln IMAGE BYTE-OFFSET BYTES KEY-FILE OUT    on the build computer
//! ```
//! The orders stand in `auftrag.txt` on the test's stick (a drive below `/media`), one per line (`#` and empty
//! lines skipped):
//! - `schreiben` – the person's data: files of several sizes below [`DATA`], synced; `LEBEN SUMME <sha-256>`;
//! - `pruefen` – reads them back: `LEBEN SUMME <sha-256> <files>`;
//! - `update <words …>` – `uupdate <words …>` over the system's own bus, as an administrator's tool
//!   (`stick:NAME` is that file on the stick);
//! - `warten <text>` – `uupdate status` until it says `<text>` (at most 240 s);
//! - `warten-bestaetigt` – a trial start until it is confirmed (at most 240 s);
//! - `neustart` – ends every service in order and restarts (`init.power`).
//!
//! Every line starts with `LEBEN`. `entschluesseln` writes the plain file system out of an encrypted
//! `ultar-data` (every checksum of a block checked) with the master key: for `e2fsck` and the sums on the
//! host. A block that does not match stays a hole, and its number (4 KiB blocks, `FIRST-LAST` per line) stands in
//! `OUT.unlesbar`: on a used disk every block Ultar never wrote is one of them, only the caller knows which blocks
//! the file system uses. Test tooling only.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{Read, Write};
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::{Duration, Instant};
use ultar_bus::messages::init::{Power, PowerAction};
use ultar_bus::{Client, ClientOptions};

/// Where the person's files lie.
const DATA: &str = "/data/lebenslauf";
/// The administrator's socket of the system's bus (`rootfs/etc/ultar/services/bus.toml`).
const BUS: &str = "/run/ultar/bus/system.sock";
const UPDATE: &str = "/usr/bin/uupdate";
/// Sectors decrypted at a time (a multiple of the 16 data sectors of a checksum group).
const PIECE: u64 = 4096;
/// Files written, and their sizes in turn (bytes).
const FILES: usize = 48;
const SIZES: [usize; 6] = [0, 1, 4095, 65_536, 262_147, 1_500_001];

fn content(n: usize) -> Vec<u8> {
    let mut x = 0x9E37_79B9_7F4A_7C15_u64 ^ ((n as u64 + 1) << 20);
    let mut out = Vec::with_capacity(SIZES[n % SIZES.len()] + 8);
    while out.len() < SIZES[n % SIZES.len()] {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        out.extend_from_slice(&x.to_le_bytes());
    }
    out.truncate(SIZES[n % SIZES.len()]);
    out
}

fn write_all() -> std::io::Result<()> {
    for n in 0..FILES {
        let dir = Path::new(DATA).join(format!("ordner-{}", n % 5));
        std::fs::create_dir_all(&dir)?;
        let mut f = File::create(dir.join(format!("datei-{n:02}")))?;
        f.write_all(&content(n))?;
        f.sync_all()?;
    }
    Ok(())
}

fn files_below(dir: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            files_below(&path, out)?;
        } else {
            out.push(path);
        }
    }
    Ok(())
}

/// The sum over every file's path (below `root`) and content, and how many there are.
fn sum(root: &Path) -> std::io::Result<(String, usize)> {
    let mut files = Vec::new();
    files_below(root, &mut files)?;
    files.sort();
    let mut h = Sha256::new();
    for path in &files {
        let name = path.strip_prefix(root).unwrap_or(path);
        let mut data = Vec::new();
        File::open(path)?.read_to_end(&mut data)?;
        h.update(format!("{}\0{}\0", name.display(), data.len()));
        h.update(&data);
    }
    let hex = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
    Ok((hex, files.len()))
}

fn say_sum() -> bool {
    match sum(Path::new(DATA)) {
        Ok((hex, n)) => println!("LEBEN SUMME {hex} {n}"),
        Err(e) => println!("LEBEN FEHLER lesen: {e}"),
    }
    true
}

fn update(stick: &Path, words: &[&str]) -> bool {
    let words: Vec<String> = words
        .iter()
        .map(|w| match w.strip_prefix("stick:") {
            Some(name) => stick.join(name).display().to_string(),
            None => (*w).to_owned(),
        })
        .collect();
    let status = Command::new(UPDATE)
        .args(&words)
        .args(["--socket", BUS, "--lang", "en"])
        .status();
    let code = status.map_or(-1, |s| s.code().unwrap_or(-1));
    println!("LEBEN ENDE {} {code}", words.join(" "));
    true
}

fn status_says(text: &str) -> bool {
    let end = Instant::now() + Duration::from_secs(240);
    loop {
        let out = Command::new(UPDATE)
            .args(["status", "--socket", BUS, "--lang", "en"])
            .stderr(Stdio::null())
            .output();
        let said = out.map_or_else(
            |_| String::new(),
            |o| String::from_utf8_lossy(&o.stdout).into_owned(),
        );
        let found = said.contains(text);
        if found || Instant::now() > end {
            for line in said.lines() {
                println!("LEBEN STATUS {line}");
            }
            println!("LEBEN {} {text}", if found { "ERREICHT" } else { "NICHT" });
            return true;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// A trial start: until the kernel says that it is confirmed (`/proc/ultar/boot_trial`).
fn confirmed() -> bool {
    let end = Instant::now() + Duration::from_secs(240);
    let kernel = ultar_hal_system::SystemSource::running();
    loop {
        let said = kernel.boot_trial().unwrap_or_default();
        if said.trim() == "bestaetigt" || Instant::now() > end {
            println!("LEBEN PROBE {}", said.trim());
            return true;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

fn restart() -> bool {
    println!("LEBEN NEUSTART");
    let action = PowerAction::Reboot;
    let asked = Client::connect(Path::new(BUS), ClientOptions::named("system.admin"))
        .map_err(|e| format!("{e:?}"))
        .and_then(|c| {
            c.call(&Power { action }, Duration::from_secs(10))
                .map_err(|e| format!("{e:?}"))
        });
    if let Err(e) = asked {
        println!("LEBEN FEHLER neustart: {e}");
    }
    true
}

/// The stick: the drive below `/media` with the orders.
fn stick() -> Option<PathBuf> {
    let drives = std::fs::read_dir("/media").ok()?;
    drives
        .filter_map(|d| Some(d.ok()?.path()))
        .find(|d| d.join("auftrag.txt").is_file())
}

fn orders(stick: &Path, text: &str) -> bool {
    let mut ok = true;
    for line in text.lines().map(str::trim) {
        let words: Vec<&str> = line.split_whitespace().collect();
        ok &= match &words[..] {
            [] => true,
            [first, ..] if first.starts_with('#') => true,
            ["schreiben"] => match write_all() {
                Ok(()) => say_sum(),
                Err(e) => {
                    println!("LEBEN FEHLER schreiben: {e}");
                    false
                }
            },
            ["pruefen"] => say_sum(),
            ["update", rest @ ..] => update(stick, rest),
            ["warten", ..] => status_says(line.trim_start_matches("warten").trim()),
            ["warten-bestaetigt"] => confirmed(),
            ["neustart"] => restart(),
            _ => {
                println!("LEBEN FEHLER unbekannt: {line}");
                false
            }
        };
    }
    println!("LEBEN FERTIG");
    ok
}

/// The data segment of the partition at `base` of an image file, in sectors.
struct Segment<'a>(&'a File, u64);

impl ultar_integritaet::Platte for Segment<'_> {
    fn lesen(
        &mut self,
        sektor: u64,
        buf: &mut [u8],
    ) -> Result<(), ultar_integritaet::Plattenfehler> {
        self.0
            .read_exact_at(buf, self.1 + sektor * 512)
            .map_err(|_| ultar_integritaet::Plattenfehler)
    }
    fn schreiben(&mut self, _: u64, _: &[u8]) -> Result<(), ultar_integritaet::Plattenfehler> {
        Err(ultar_integritaet::Plattenfehler)
    }
    fn sichern(&mut self) -> Result<(), ultar_integritaet::Plattenfehler> {
        Ok(()) // only read
    }
}

/// A piece of the segment read in one go: checking its blocks one by one costs no command each.
struct Piece<'a> {
    first: u64,
    bytes: &'a [u8],
}

impl ultar_integritaet::Platte for Piece<'_> {
    fn lesen(
        &mut self,
        sektor: u64,
        buf: &mut [u8],
    ) -> Result<(), ultar_integritaet::Plattenfehler> {
        let at = (sektor - self.first) as usize * 512;
        let from = self.bytes.get(at..at + buf.len());
        buf.copy_from_slice(from.ok_or(ultar_integritaet::Plattenfehler)?);
        Ok(())
    }
    fn schreiben(&mut self, _: u64, _: &[u8]) -> Result<(), ultar_integritaet::Plattenfehler> {
        Err(ultar_integritaet::Plattenfehler)
    }
    fn sichern(&mut self) -> Result<(), ultar_integritaet::Plattenfehler> {
        Ok(()) // only read
    }
}

/// Block numbers as `FIRST-LAST` per line, neighbours joined.
fn ranges(mut blocks: Vec<u64>) -> String {
    blocks.sort_unstable();
    let mut runs: Vec<(u64, u64)> = Vec::new();
    for b in blocks {
        match runs.last_mut() {
            Some((_, last)) if *last + 1 == b => *last = b,
            _ => runs.push((b, b)),
        }
    }
    runs.iter().map(|(a, b)| format!("{a}-{b}\n")).collect()
}

/// The piece `part` from sector `lba` on, one of whose blocks does not match: each block for itself. Those that do
/// not match are zeros afterwards; their numbers.
fn block_by_block(
    integ: &ultar_integritaet::Integritaet,
    image: &File,
    base: u64,
    xts: &ultar_luks::pruefsumme::Xts<'_>,
    lba: u64,
    part: &mut [u8],
) -> std::io::Result<Vec<u64>> {
    let first = ultar_integritaet::daten_sektor(lba);
    let mut bytes = vec![0u8; part.len() / 512 / 16 * 17 * 512];
    image.read_exact_at(&mut bytes, base + first * 512)?;
    let mut bad = Vec::new();
    for (i, block) in part.chunks_mut(4096).enumerate() {
        let mut seg = Piece {
            first,
            bytes: &bytes,
        };
        let at = lba + i as u64 * 8;
        if integ.lesen(&mut seg, xts, at, block, &mut []).is_err() {
            block.fill(0);
            bad.push(at / 8);
        }
    }
    Ok(bad)
}

fn decrypt(image: &str, at: &str, bytes: &str, key: &str, out: &str) -> Result<(), String> {
    let text = |e: std::io::Error| e.to_string();
    let base = at.parse::<u64>().map_err(|e| e.to_string())? + ultar_luks::DATA_OFFSET;
    let bytes = bytes.parse::<u64>().map_err(|e| e.to_string())?;
    let key: [u8; 64] = std::fs::read(key)
        .map_err(text)?
        .try_into()
        .map_err(|_| "key: 64 bytes")?;
    let key: ultar_luks::Key = key.into();
    let image = File::open(image).map_err(text)?;
    let mut head = [0u8; 512];
    image.read_exact_at(&mut head, base).map_err(text)?;
    let integ = ultar_luks::pruefsumme::oeffnen(&key, &head).ok_or("no head for this key")?;
    let sectors = ultar_luks::Sectors::from_key(&key);
    let end = integ.sektoren().min(bytes / 512);
    let bad_file = format!("{out}.unlesbar");
    let out = File::create(out).map_err(text)?;
    out.set_len(end * 512).map_err(text)?;
    // a device's partition has hundreds of GiB, most of them never written: several readers, and zeros
    // stay holes in the file
    let next = std::sync::atomic::AtomicU64::new(0);
    let reader = || -> Result<Vec<u64>, String> {
        let mut bad = Vec::new();
        let mut buf = vec![0u8; PIECE as usize * 512];
        let mut scratch = vec![0u8; ultar_integritaet::platz_lesen(0, PIECE)];
        loop {
            let lba = next.fetch_add(PIECE, std::sync::atomic::Ordering::Relaxed);
            if lba >= end {
                return Ok(bad);
            }
            let part = &mut buf[..(end - lba).min(PIECE) as usize * 512];
            let xts = ultar_luks::pruefsumme::Xts(&sectors);
            let whole = integ.lesen(&mut Segment(&image, base), &xts, lba, part, &mut scratch);
            match whole {
                Ok(()) => {}
                Err(ultar_integritaet::Fehler::Manipuliert(_)) => {
                    bad.extend(
                        block_by_block(&integ, &image, base, &xts, lba, part).map_err(text)?,
                    );
                }
                Err(e) => return Err(format!("sector {lba}: {e:?}")),
            }
            if part.iter().any(|b| *b != 0) {
                out.write_all_at(part, lba * 512).map_err(text)?;
            }
        }
    };
    let bad = std::thread::scope(|s| {
        let readers: Vec<_> = (0..8).map(|_| s.spawn(reader)).collect();
        readers
            .into_iter()
            .map(|r| r.join().unwrap_or_else(|_| Err("reader ended".to_owned())))
            .collect::<Result<Vec<_>, String>>()
    })?;
    std::fs::write(bad_file, ranges(bad.concat())).map_err(text)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let ok = match &words[..] {
        ["entschluesseln", image, at, bytes, key, out] => decrypt(image, at, bytes, key, out)
            .inspect_err(|e| eprintln!("lebenslauf: {e}"))
            .is_ok(),
        ["summe", dir] => sum(Path::new(dir))
            .inspect(|(hex, n)| println!("{hex} {n}"))
            .is_ok(),
        ["--stick"] => match stick() {
            Some(dir) => std::fs::read_to_string(dir.join("auftrag.txt"))
                .is_ok_and(|text| orders(&dir, &text)),
            // no stick in this start: nothing to do
            None => {
                println!("LEBEN KEIN AUFTRAG");
                true
            }
        },
        _ => false,
    };
    ExitCode::from(u8::from(!ok))
}
