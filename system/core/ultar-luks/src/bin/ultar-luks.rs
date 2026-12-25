//! `ultar-luks` – the LUKS2 tool of Ultar OS.
//!
//! - `unlock`: start of the installed system (ultar-init runs it before the services). When the
//!   kernel reports the data partition as locked (`/sys/kernel/ultar/crypt` = `locked`), asks
//!   for the passphrase on the console (no echo), opens the header read from
//!   `/dev/ultar/part/ultar-data` and hands the master key to the kernel (`open <offset> <hex>`);
//!   the kernel then mounts `/data`. Asks again after a wrong passphrase.
//! - `format <image> <plain> [--test]`, `check <image>`, `decrypt <image> <out> <bytes>`:
//!   image files for the interoperability test with cryptsetup (`tools/kern-test/luks-interop.sh`).
//!   The passphrase is read from stdin (one line).

use std::fs::{File, OpenOptions};
use std::io::{BufRead, Read, Write};
use std::os::unix::fs::FileExt;
use std::process::ExitCode;
use ultar_hal_system::crypt;
use ultar_luks::{Error, Params, Sectors, DATA_OFFSET, SECTOR};
use zeroize::Zeroizing;

const CHUNK: usize = 1 << 20;

fn stdin_line() -> Zeroizing<String> {
    let mut s = Zeroizing::new(String::new());
    let _ = std::io::stdin().lock().read_line(&mut s);
    while s.ends_with('\n') || s.ends_with('\r') {
        s.pop();
    }
    s
}

fn reader(f: &File) -> impl FnMut(u64, &mut [u8]) -> Result<(), Error> + '_ {
    move |at, buf| f.read_exact_at(buf, at).map_err(Error::from)
}

fn text<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

fn format(image: &str, plain: &str, params: &Params, pruefsumme: bool) -> Result<(), String> {
    let pass = stdin_line();
    // with the start token, as the installer writes it (cryptsetup must keep accepting it)
    let start = ultar_luks::StartInfo {
        lang: "en".into(),
        keyboard: "us".into(),
    };
    let f = ultar_luks::format_with(pass.as_bytes(), params, Some(&start)).map_err(text)?;
    // read as well: with checksums the mark sector is read before it is written
    let out = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(image)
        .map_err(text)?;
    let mut meta = f.metadata.clone();
    meta.resize(DATA_OFFSET as usize, 0);
    out.write_all_at(&meta, 0).map_err(text)?;
    let mut src = File::open(plain).map_err(text)?;
    let s = Sectors::from_key(&f.key);
    if pruefsumme {
        return format_checked(&out, &mut src, &f.key, &s);
    }
    let mut buf = vec![0u8; CHUNK];
    let mut off = 0u64;
    loop {
        let got = src.read(&mut buf).map_err(text)?;
        if got == 0 {
            break;
        }
        let n = got.div_ceil(SECTOR as usize) * SECTOR as usize;
        buf[got..n].fill(0);
        s.encrypt(off / SECTOR, &mut buf[..n]);
        out.write_all_at(&buf[..n], DATA_OFFSET + off)
            .map_err(text)?;
        off += n as u64;
    }
    out.sync_all().map_err(text)
}

/// The data segment of an image file: crate sector `n` is at `DATA_OFFSET + n * 512`.
struct Segment<'a>(&'a File);

impl ultar_integritaet::Platte for Segment<'_> {
    fn lesen(
        &mut self,
        sektor: u64,
        buf: &mut [u8],
    ) -> Result<(), ultar_integritaet::Plattenfehler> {
        self.0
            .read_exact_at(buf, DATA_OFFSET + sektor * SECTOR)
            .map_err(|_| ultar_integritaet::Plattenfehler)
    }
    fn schreiben(
        &mut self,
        sektor: u64,
        buf: &[u8],
    ) -> Result<(), ultar_integritaet::Plattenfehler> {
        self.0
            .write_all_at(buf, DATA_OFFSET + sektor * SECTOR)
            .map_err(|_| ultar_integritaet::Plattenfehler)
    }
    /// An interrupted `format` is done again from the start: nothing to order here.
    fn sichern(&mut self) -> Result<(), ultar_integritaet::Plattenfehler> {
        Ok(())
    }
}

/// `format --pruefsumme`: head, then the plain image through `ultar-integritaet` (marks per sector,
/// P3.6); the segment is what the image file holds behind the metadata.
fn format_checked(
    out: &File,
    src: &mut File,
    key: &ultar_luks::Key,
    s: &Sectors,
) -> Result<(), String> {
    let seg = out
        .metadata()
        .map_err(text)?
        .len()
        .saturating_sub(DATA_OFFSET);
    let (head, integ) = ultar_luks::pruefsumme::anlegen(key, seg);
    let plain = src.metadata().map_err(text)?.len();
    if integ.sektoren() * SECTOR < plain {
        return Err(format!(
            "image too small: {} usable bytes, {plain} needed",
            integ.sektoren() * SECTOR
        ));
    }
    out.write_all_at(&head, DATA_OFFSET).map_err(text)?;
    let mut buf = vec![0u8; CHUNK];
    let mut scratch = Zeroizing::new(vec![0u8; CHUNK]);
    let mut off = 0u64;
    loop {
        let got = src.read(&mut buf).map_err(text)?;
        if got == 0 {
            break;
        }
        let n = got.div_ceil(SECTOR as usize) * SECTOR as usize;
        buf[got..n].fill(0);
        integ
            .schreiben(
                &mut Segment(out),
                &ultar_luks::pruefsumme::Xts(s),
                off / SECTOR,
                &buf[..n],
                &mut scratch,
                &mut ultar_integritaet::Stand::neu([]),
            )
            .map_err(|e| format!("{e:?}"))?;
        off += n as u64;
    }
    out.sync_all().map_err(text)
}

fn check(image: &str) -> Result<(), String> {
    let pass = stdin_line();
    let f = File::open(image).map_err(text)?;
    let o = ultar_luks::open(&mut reader(&f), pass.as_bytes()).map_err(text)?;
    println!("ok offset={}", o.offset);
    Ok(())
}

/// Sectors that cannot be read, as runs (first, last).
#[derive(Default)]
struct Unreadable(Vec<(u64, u64)>);

impl Unreadable {
    fn add(&mut self, sector: u64) {
        match self.0.last_mut() {
            Some(run) if run.1 + 1 == sector => run.1 = sector,
            _ => self.0.push((sector, sector)),
        }
    }
}

/// The segment with checksums per block (P3.6) from `f` to `dst`, every mark checked. A sector whose mark does not
/// fit ends it – or, with `go_on`, is written as zeros and listed (`unlesbar <first>-<last>`): after a power cut
/// that can be blocks of a file that was being written and belongs to nobody yet (`Integritaet::schreiben_neu`).
fn decrypt_checked(
    f: &File,
    (integ, s): (&ultar_integritaet::Integritaet, &Sectors),
    dst: &mut File,
    bytes: u64,
    go_on: bool,
) -> Result<(), String> {
    let mut lost = Unreadable::default();
    let mut buf = vec![0u8; CHUNK];
    let read = |at: u64, buf: &mut [u8]| {
        let xts = ultar_luks::pruefsumme::Xts(s);
        integ.lesen(&mut Segment(f), &xts, at / SECTOR, buf, &mut [])
    };
    let mut off = 0u64;
    while off < bytes {
        let n = ((bytes - off).min(CHUNK as u64).div_ceil(SECTOR) * SECTOR) as usize;
        match read(off, &mut buf[..n]) {
            Ok(()) => {}
            Err(ultar_integritaet::Fehler::Manipuliert(_)) if go_on => {
                for (i, one) in buf[..n].chunks_exact_mut(SECTOR as usize).enumerate() {
                    let at = off + i as u64 * SECTOR;
                    match read(at, one) {
                        Ok(()) => {}
                        Err(ultar_integritaet::Fehler::Manipuliert(_)) => {
                            one.fill(0);
                            lost.add(at / SECTOR);
                        }
                        Err(e) => return Err(format!("{e:?}")),
                    }
                }
            }
            Err(e @ ultar_integritaet::Fehler::Manipuliert(_)) => {
                return Err(format!("{e:?} (--weiter: zeros for such sectors)"));
            }
            Err(e) => return Err(format!("{e:?}")),
        }
        let keep = ((bytes - off) as usize).min(n);
        dst.write_all(&buf[..keep]).map_err(text)?;
        off += n as u64;
    }
    for (first, last) in lost.0 {
        println!("unlesbar {first}-{last}");
    }
    Ok(())
}

fn decrypt(image: &str, out: &str, bytes: u64, go_on: bool) -> Result<(), String> {
    let pass = stdin_line();
    let f = File::open(image).map_err(text)?;
    let o = ultar_luks::open(&mut reader(&f), pass.as_bytes()).map_err(text)?;
    let s = Sectors::from_key(&o.key);
    let mut dst = File::create(out).map_err(text)?;
    // a segment with checksums per block (P3.6): through the marks, every one checked
    let mut head = [0u8; 512];
    f.read_exact_at(&mut head, o.offset).map_err(text)?;
    if ultar_integritaet::hat_kennung(&head) {
        let integ =
            ultar_luks::pruefsumme::oeffnen(&o.key, &head).ok_or("checksum head invalid")?;
        return decrypt_checked(&f, (&integ, &s), &mut dst, bytes, go_on);
    }
    let mut buf = vec![0u8; CHUNK];
    let mut off = 0u64;
    while off < bytes {
        let n = ((bytes - off).min(CHUNK as u64).div_ceil(SECTOR) * SECTOR) as usize;
        f.read_exact_at(&mut buf[..n], o.offset + off)
            .map_err(text)?;
        s.decrypt(off / SECTOR, &mut buf[..n]);
        let keep = ((bytes - off) as usize).min(n);
        dst.write_all(&buf[..keep]).map_err(text)?;
        off += n as u64;
    }
    Ok(())
}

fn hex(key: &[u8]) -> Zeroizing<String> {
    const D: &[u8; 16] = b"0123456789abcdef";
    let mut s = Zeroizing::new(String::with_capacity(key.len() * 2));
    for b in key {
        s.push(char::from(D[usize::from(b >> 4)]));
        s.push(char::from(D[usize::from(b & 15)]));
    }
    s
}

/// VS-1: the key was sealed in the TPM but not readable this start; after the recovery key a new
/// PIN (twice) seals it again at the next start (enrolment record on `ULTAR-BOOTCTL`).
fn reseal(console: &mut std::fs::File, offset: u64, key: &[u8; 64]) {
    let _ = console.write_all(
        b"Geraetechip (TPM): neue PIN festlegen, 6-16 Ziffern / TPM: set a new PIN, 6-16 digits\n",
    );
    for _ in 0..3 {
        let (Some(a), Some(b)) = (
            crypt::read_hidden(console, b"Neue PIN / new PIN: "),
            crypt::read_hidden(console, b"PIN wiederholen / repeat PIN: "),
        ) else {
            return;
        };
        if a != b || !ultar_slots::seal::pin_ok(&a) {
            let _ =
                console.write_all(b"PINs verschieden oder ungueltig / PINs differ or invalid\n");
            continue;
        }
        match crypt::write_enrol(&a, offset, key) {
            Ok(()) => {
                let _ = console.write_all(
                    b"Wird beim naechsten Start im TPM versiegelt / sealed in the TPM at the next start\n",
                );
            }
            Err(e) => {
                let _ = console
                    .write_all(format!("PIN nicht gespeichert / not stored: {e}\n").as_bytes());
            }
        }
        return;
    }
}

fn unlock() -> Result<(), String> {
    if !crypt::locked() {
        return Ok(());
    }
    let data = crypt::open_header().map_err(|e| format!("{}: {e}", crypt::DATA_NODE))?;
    let mut console = crypt::console().map_err(|e| format!("{}: {e}", crypt::CONSOLE))?;
    let title = format!(
        "\n{}: Daten verschluesselt / data encrypted\n",
        ultar_brand::PRODUCT
    );
    let _ = console.write_all(title.as_bytes());
    loop {
        let Some(pass) = crypt::read_hidden(&mut console, b"Passwort / passphrase: ") else {
            return Err("no console input".into());
        };
        let typed = Zeroizing::new(String::from_utf8_lossy(&pass).into_owned());
        let mut opened = None;
        for form in crypt::recovery_forms(&typed) {
            match ultar_luks::open(&mut reader(&data), form.as_bytes()) {
                Ok(o) => {
                    opened = Some(o);
                    break;
                }
                Err(Error::Passphrase) => {}
                Err(e) => return Err(e.to_string()),
            }
        }
        match opened {
            Some(o) => {
                crypt::hand_key(o.offset, &hex(&o.key[..]))
                    .map_err(|e| format!("kernel refused the key: {e}"))?;
                let _ = console.write_all(b"Daten entsperrt / data unlocked\n");
                if crypt::needs_reseal() {
                    reseal(&mut console, o.offset, &o.key);
                }
                return Ok(());
            }
            None => {
                let _ = console.write_all(b"Falsches Passwort / wrong passphrase\n");
            }
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let params = if args.iter().any(|a| a == "--test") {
        Params::TEST
    } else {
        Params::INSTALL
    };
    let pruefsumme = args.iter().any(|a| a == "--pruefsumme");
    let go_on = args.iter().any(|a| a == "--weiter");
    let words: Vec<&str> = args
        .iter()
        .map(String::as_str)
        .filter(|a| !matches!(*a, "--test" | "--pruefsumme" | "--weiter"))
        .collect();
    let r = match words.as_slice() {
        ["unlock"] => unlock(),
        ["format", image, plain] => format(image, plain, &params, pruefsumme),
        ["check", image] => check(image),
        ["decrypt", image, out, bytes] => bytes.parse().map_err(|_| "bytes".to_string()).and_then(|b| decrypt(image, out, b, go_on)),
        _ => Err("usage: ultar-luks unlock | format <image> <plain> [--test] [--pruefsumme] | check <image> | decrypt <image> <out> <bytes> [--weiter]".into()),
    };
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("ultar-luks: {e}");
            ExitCode::FAILURE
        }
    }
}
