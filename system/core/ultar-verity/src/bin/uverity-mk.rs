//! uverity-mk – the verity area of a system image (build and release server; never on a device).
//!
//! ```text
//! uverity-mk format --image <system.ext4> --rollback-index <n> --salt <hex>     hash tree + unsigned verity.conf
//! uverity-mk root   --image <file> [--offset <bytes>]                           prints the root hash (hex)
//! uverity-mk conf   --image <file> [--offset <bytes>] --out <verity.conf>       the verity.conf to sign
//! uverity-mk embed  --image <file> [--offset <bytes>] --sig <verity.sig>        puts the signature into the header
//! uverity-mk check  --image <file> [--offset <bytes>] [--length <bytes>] [--lab] [--record-root <hex>] [--floor <n>]
//!                   [--root <hex>: this root of the start chain instead of the built-in ones, for tests]
//!                   the kernel's start decision, then every data block against the tree
//! uverity-mk sign-lab --image <file> [--offset <bytes>] --key <secret>          laboratory: seal + embed in one step
//! uverity-mk sign   --image <file> [--offset <bytes>] --key <secret|ext:name> [--cert <file>]
//!                   signs the verity.conf and puts the signature into the header: with --cert the form UVR2 (--key is the
//!                   subkey the certificate of the offline root names, role system), without it the form UVR1
//! uverity-mk kern-sign  --image <file> [--part <name>] --role kernel|rescue --version <n> --key <secret|ext:name> [--cert <file>]
//!                   start-image signature (kernsig, UKS2) behind the PE image; a plain file is cut to image + trailer.
//!                   With --cert, --key is the subkey that certificate names; without, the key certifies itself
//!                   (root = subkey, the role asked for, every version: laboratory, or the root itself)
//! uverity-mk kern-cert --root <secret|ext:name> --sub <64 hex | secret file | ext:name> --roles kernel,rescue|system --from <n> --until <n> --out <file>
//!                   (ext:<name>: a key of the signer program in ULTAR_SIGNER – a key service, docs/archiv/integration/delivery.md)
//!                   the 128-byte certificate (UKC1) by which a root allows a subkey roles and versions
//! uverity-mk kern-keygen --out <secret file>                                   a new key (0600); prints public key and id
//! uverity-mk part --image <disk image> --part <name>                            prints "<byte offset> <bytes>"
//! uverity-mk kern-check --image <file> [--part <name>] --role kernel|rescue [--lab]
//!                   the loader's check with the built-in roots (boot-root.ed25519; --lab adds the development key)
//! uverity-mk kern-len --image <file> [--part <name>]
//!                   prints "<image bytes> authenticode=yes|no after=end|zero|data": the PE image's length (with
//!                   its certificate table), whether it carries Authenticode, and what the 256 bytes behind it hold
//!                   (end of file or partition, zeros = the place of the start-image trailer, data = a trailer or
//!                   anything else). The release server's Authenticode step (tools/release/vps/authenticode.sh)
//!                   signs only an image with after=end|zero: Authenticode before the trailer, never after.
//! ```
//! `--offset <bytes>` or `--part <GPT name>` (in place of `--offset`) addresses a partition inside a
//! disk image (installation medium: `--part ultar-compat`). `format` cuts the
//! file to the end of the file system first, so running it twice gives the same layout.
//! Signing a release happens on the release server (`tools/release/vps/sign-verity.sh`).

use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::process::ExitCode;
use std::time::Instant;
use ultar_verity::area::{self, HEADER};
use ultar_verity::conf::{self, Conf};
use ultar_verity::policy::{self, Decision, Facts};
use ultar_verity::tree::{self, Geometry, Verifier, BLOCK};
use ultar_verity::{hex, kernsig, sign};

#[path = "uverity-mk/kern.rs"]
mod kern;
use kern::{kern_cert, kern_cert_for, kern_check, kern_keygen, kern_len, kern_sign};

struct Args {
    cmd: String,
    rest: Vec<String>,
}

impl Args {
    fn get(&self, name: &str) -> Option<&str> {
        self.rest
            .iter()
            .position(|a| a == name)
            .and_then(|i| self.rest.get(i + 1))
            .map(String::as_str)
    }
    fn flag(&self, name: &str) -> bool {
        self.rest.iter().any(|a| a == name)
    }
    fn num(&self, name: &str) -> Result<Option<u64>, String> {
        self.get(name)
            .map(|v| {
                v.parse::<u64>()
                    .map_err(|_| format!("{name}: not a number"))
            })
            .transpose()
    }
}

fn read_at(f: &mut File, at: u64, len: usize) -> Result<Vec<u8>, String> {
    let mut b = vec![0u8; len];
    f.seek(SeekFrom::Start(at)).map_err(|e| e.to_string())?;
    f.read_exact(&mut b)
        .map_err(|e| format!("read at {at}: {e}"))?;
    Ok(b)
}

fn write_at(f: &mut File, at: u64, data: &[u8]) -> Result<(), String> {
    f.seek(SeekFrom::Start(at)).map_err(|e| e.to_string())?;
    f.write_all(data).map_err(|e| format!("write at {at}: {e}"))
}

/// Byte offset and length of the GPT partition `name` in a disk image (512-byte sectors, as the
/// installation medium is written).
fn gpt_part(f: &mut File, name: &str) -> Result<(u64, u64), String> {
    let h = read_at(f, 512, 512)?;
    if &h[..8] != b"EFI PART" {
        return Err("no GPT in the image".into());
    }
    let le32 = |b: &[u8], o: usize| u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
    let le64 = |b: &[u8], o: usize| {
        let mut x = [0u8; 8];
        x.copy_from_slice(&b[o..o + 8]);
        u64::from_le_bytes(x)
    };
    let (lba, count, size) = (le64(&h, 72), le32(&h, 80) as usize, le32(&h, 84) as usize);
    if !(128..=4096).contains(&size) || count > 1024 {
        return Err("GPT header unusable".into());
    }
    let ents = read_at(f, lba * 512, count * size)?;
    let want: Vec<u16> = name.encode_utf16().collect();
    let mut found = None;
    for e in ents.chunks(size) {
        let n: Vec<u16> = e[56..128]
            .chunks(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .take_while(|c| *c != 0)
            .collect();
        if e[..16].iter().any(|b| *b != 0) && n == want {
            if found.is_some() {
                return Err(format!("partition {name} named twice"));
            }
            let (first, last) = (le64(e, 32), le64(e, 40));
            found = Some((first * 512, (last + 1 - first) * 512));
        }
    }
    found.ok_or_else(|| format!("no partition {name} in the image"))
}

/// The image and the byte offset of the system partition in it: `--offset`, or `--part <name>`
/// (a GPT partition of a disk image, e.g. `ultar-compat` of the installation medium), else 0.
fn open(a: &Args, write: bool) -> Result<(File, u64), String> {
    let path = a.get("--image").ok_or("--image missing")?;
    let mut f = OpenOptions::new()
        .read(true)
        .write(write)
        .open(path)
        .map_err(|e| format!("{path}: {e}"))?;
    let off = match a.get("--part") {
        Some(name) => gpt_part(&mut f, name)?.0,
        None => a.num("--offset")?.unwrap_or(0),
    };
    Ok((f, off))
}

/// End of the file system and the parsed header bytes of the image at `off`.
fn locate(f: &mut File, off: u64) -> Result<(u64, Vec<u8>), String> {
    let sb = read_at(f, off + area::EXT4_SB_OFFSET, area::EXT4_SB_LEN)?;
    let d = area::data_bytes(&sb).ok_or("no ext4 file system")?;
    let region = read_at(f, off + d, HEADER as usize)
        .map_err(|_| "no verity area behind the file system".to_string())?;
    Ok((d, region))
}

fn header_conf(region: &[u8]) -> Result<(Vec<u8>, Option<Vec<u8>>), String> {
    match area::parse(region) {
        Ok(Some(h)) => Ok((h.conf.to_vec(), h.sig.map(<[u8]>::to_vec))),
        Ok(None) => Err("no verity area behind the file system".into()),
        Err(_) => Err("verity header damaged".into()),
    }
}

fn format(a: &Args) -> Result<(), String> {
    let (mut f, off) = open(a, true)?;
    if off != 0 {
        return Err("format works on a system image file, not inside a disk image".into());
    }
    let index = a
        .num("--rollback-index")?
        .ok_or("--rollback-index missing")?;
    // the salt comes from the caller (tools/release/mkverity.sh: 32 random bytes): no device access here
    let h = a.get("--salt").ok_or("--salt missing")?;
    let mut salt = vec![0u8; h.len() / 2];
    if !h.len().is_multiple_of(2) || salt.len() > tree::MAX_SALT || !hex::decode_into(h, &mut salt)
    {
        return Err("--salt: hex, at most 64 bytes".into());
    }
    let sb = read_at(&mut f, area::EXT4_SB_OFFSET, area::EXT4_SB_LEN)?;
    let d = area::data_bytes(&sb).ok_or("no ext4 file system")?;
    // a shorter file is padded with zero blocks, a longer one (formatted before) cut back
    f.set_len(d).map_err(|e| e.to_string())?;
    let geo = Geometry::new(d / BLOCK as u64).ok_or("file system too small or too large")?;
    let t0 = Instant::now();
    let (tree, root) = tree::build(&geo, &salt, |b, buf| {
        f.seek(SeekFrom::Start(b * BLOCK as u64))
            .and_then(|_| f.read_exact(buf))
            .map_err(|e| e.to_string())
    })?;
    let c = Conf {
        root,
        salt,
        data_blocks: geo.data_blocks(),
        hash_offset: d + HEADER,
        rollback_index: index,
    };
    let text = conf::render(&c);
    let header = area::encode(text.as_bytes(), None).ok_or("verity.conf too long")?;
    write_at(&mut f, d, &header)?;
    write_at(&mut f, d + HEADER, &tree)?;
    f.sync_all().map_err(|e| e.to_string())?;
    let secs = t0.elapsed().as_secs_f64();
    eprintln!(
        "uverity-mk: {} data blocks, {} hash blocks, {} levels, {:.0} MB/s",
        geo.data_blocks(),
        geo.hash_blocks(),
        geo.levels(),
        d as f64 / 1e6 / secs.max(1e-9)
    );
    println!("roothash={}", hex::encode(&root));
    Ok(())
}

fn root(a: &Args) -> Result<(), String> {
    let (mut f, off) = open(a, false)?;
    let (_, region) = locate(&mut f, off)?;
    let (c, _) = header_conf(&region)?;
    let c = conf::parse(&c).ok_or("verity.conf unusable")?;
    println!("{}", hex::encode(&c.root));
    Ok(())
}

fn conf_out(a: &Args) -> Result<(), String> {
    let (mut f, off) = open(a, false)?;
    let (_, region) = locate(&mut f, off)?;
    let (c, _) = header_conf(&region)?;
    let out = a.get("--out").ok_or("--out missing")?;
    std::fs::write(out, c).map_err(|e| format!("{out}: {e}"))
}

fn put_sig(f: &mut File, off: u64, sig: &[u8]) -> Result<(), String> {
    let (d, region) = locate(f, off)?;
    let (c, _) = header_conf(&region)?;
    if sign::body(sig) != Some(&c[..]) {
        return Err("the signature is not over this image's verity.conf".into());
    }
    let header = area::encode(&c, Some(sig)).ok_or("signature too long")?;
    write_at(f, off + d, &header)?;
    f.sync_all().map_err(|e| e.to_string())
}

fn embed(a: &Args) -> Result<(), String> {
    let (mut f, off) = open(a, true)?;
    let path = a.get("--sig").ok_or("--sig missing")?;
    let sig = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    put_sig(&mut f, off, &sig)
}

fn read_secret(path: &str) -> Result<[u8; 32], String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let mut secret = [0u8; 32];
    let line = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with('#'))
        .unwrap_or("");
    if !hex::decode_into(line, &mut secret) {
        return Err(format!("{path}: not a key"));
    }
    Ok(secret)
}

/// A signing key: a secret key file, or `ext:<name>` – a key of the signer program in `ULTAR_SIGNER`
/// (a key service: AWS KMS in the GitHub delivery, docs/archiv/integration/delivery.md; the secret never passes here).
fn signing_key(spec: &str) -> Result<ultar_signer::Ed25519Key, String> {
    ultar_signer::Ed25519Key::open(spec, read_secret)
}

fn sign_lab(a: &Args) -> Result<(), String> {
    let (mut f, off) = open(a, true)?;
    let secret = read_secret(a.get("--key").ok_or("--key missing")?)?;
    let (_, region) = locate(&mut f, off)?;
    let (c, _) = header_conf(&region)?;
    let sig = sign::seal(&c, &secret).ok_or("verity.conf too long")?;
    put_sig(&mut f, off, &sig)
}

/// `sign`: the release's signature over the image's `verity.conf`, embedded.
fn sign_conf(a: &Args) -> Result<String, String> {
    let (mut f, off) = open(a, true)?;
    let key = signing_key(a.get("--key").ok_or("--key missing")?)?;
    let (_, region) = locate(&mut f, off)?;
    let (c, _) = header_conf(&region)?;
    let version = conf::parse(&c)
        .ok_or("verity.conf unusable")?
        .rollback_index;
    let (sig, form) = if a.get("--cert").is_some() {
        let cert = kern_cert_for(a, kernsig::Role::System, version, &key)?;
        (sign::seal_cert_with(&c, &cert, |m| key.sign(m)), "UVR2")
    } else {
        (sign::seal_with(&c, &key.public(), |m| key.sign(m)), "UVR1")
    };
    let sig = sig
        .map_err(|e| e.to_string())?
        .ok_or("verity.conf too long")?;
    put_sig(&mut f, off, &sig)?;
    Ok(format!(
        "verity.conf signed: {form}, version {version}, key {}",
        hex::encode(&kernsig::key_id(&key.public()))
    ))
}

fn check(a: &Args) -> Result<String, String> {
    let (mut f, off) = open(a, false)?;
    let len = match a.num("--length")? {
        Some(l) => l,
        None if a.get("--part").is_some() => {
            gpt_part(&mut f, a.get("--part").unwrap_or_default())?.1
        }
        None => f
            .metadata()
            .map_err(|e| e.to_string())?
            .len()
            .saturating_sub(off),
    };
    let sb = read_at(&mut f, off + area::EXT4_SB_OFFSET, area::EXT4_SB_LEN)?;
    let d = area::data_bytes(&sb);
    let region = d
        .and_then(|d| read_at(&mut f, off + d, HEADER as usize).ok())
        .unwrap_or_else(|| vec![0u8; HEADER as usize]);
    let record_root = match a.get("--record-root") {
        Some(h) => {
            let mut r = [0u8; 32];
            if !hex::decode_into(h, &mut r) {
                return Err("--record-root: 64 hex digits".into());
            }
            Some(r)
        }
        None => None,
    };
    let keys = sign::trusted_keys(a.flag("--lab"));
    let mut roots = kernsig::Keys::builtin(a.flag("--lab"));
    // the chain test with throw-away keys (tools/release/test-wurzel.sh): another root than the built-in ones
    if let Some(root) = a.get("--root") {
        roots = kernsig::Keys::empty();
        if !roots.add_text(root) {
            return Err("--root: 64 hex digits".into());
        }
    }
    let facts = Facts {
        lab: a.flag("--lab"),
        data_bytes: d,
        part_bytes: len,
        header: area::parse(&region),
        record_root,
        floor: Ok(a.num("--floor")?.unwrap_or(0)),
        keys: &keys,
        roots: roots.as_slice(),
    };
    let c = match policy::decide(&facts) {
        Decision::Refused(r) => return Err(format!("start refused: {}", r.text())),
        Decision::Unverified(why) => return Ok(format!("unverified ({why})")),
        Decision::Verified(c) => c,
    };
    verify_all(a, &mut f, off, &c)
}

/// Every data block of the verified image against the tree; the summary line of `check`.
fn verify_all(a: &Args, f: &mut File, off: u64, c: &Conf) -> Result<String, String> {
    let geo = Geometry::new(c.data_blocks).ok_or("geometry")?;
    let mut v = Verifier::new(geo, &c.salt, c.root, 4096);
    let mut buf = vec![0u8; BLOCK];
    let mut hash = File::open(a.get("--image").unwrap_or_default()).map_err(|e| e.to_string())?;
    let base = off + c.hash_offset;
    let t0 = Instant::now();
    f.seek(SeekFrom::Start(off)).map_err(|e| e.to_string())?;
    for b in 0..c.data_blocks {
        f.read_exact(&mut buf).map_err(|e| e.to_string())?;
        let mut read = |pos: u64, out: &mut [u8]| {
            hash.seek(SeekFrom::Start(base + pos * BLOCK as u64))
                .and_then(|_| hash.read_exact(out))
                .is_ok()
        };
        v.verify(b, &buf, &mut read)
            .map_err(|e| format!("block {b}: {e:?}"))?;
    }
    let secs = t0.elapsed().as_secs_f64();
    let s = v.stats();
    Ok(format!(
        "verified, version {}, {} blocks, {} hash blocks read, {:.0} MB/s",
        c.rollback_index,
        s.blocks,
        s.hash_reads,
        (c.data_blocks * BLOCK as u64) as f64 / 1e6 / secs.max(1e-9)
    ))
}

fn main() -> ExitCode {
    let mut it = std::env::args().skip(1);
    let a = Args {
        cmd: it.next().unwrap_or_default(),
        rest: it.collect(),
    };
    let r = match a.cmd.as_str() {
        "format" => format(&a),
        "root" => root(&a),
        "conf" => conf_out(&a),
        "embed" => embed(&a),
        "sign-lab" => sign_lab(&a),
        "sign" => sign_conf(&a).map(|s| println!("{s}")),
        "part" => (|| {
            let path = a.get("--image").ok_or("--image missing")?;
            let mut f = File::open(path).map_err(|e| format!("{path}: {e}"))?;
            let (off, len) = gpt_part(&mut f, a.get("--part").ok_or("--part missing")?)?;
            println!("{off} {len}");
            Ok::<(), String>(())
        })(),
        "kern-sign" | "kern-check" | "kern-cert" | "kern-keygen" | "kern-len" => {
            let r = match a.cmd.as_str() {
                "kern-sign" => kern_sign(&a),
                "kern-len" => kern_len(&a),
                "kern-cert" => kern_cert(&a),
                "kern-keygen" => kern_keygen(&a),
                _ => kern_check(&a),
            };
            match r {
                Ok(text) => {
                    println!("{text}");
                    Ok(())
                }
                Err(e) => Err(format!("{}: {e}", a.cmd)),
            }
        }
        "check" => match check(&a) {
            Ok(text) => {
                println!("VERITY-CHECK: OK ({text})");
                return ExitCode::SUCCESS;
            }
            Err(e) => {
                println!("VERITY-CHECK: FEHLER ({e})");
                return ExitCode::FAILURE;
            }
        },
        _ => Err("usage: uverity-mk format|root|conf|embed|sign-lab|check|part|kern-sign|kern-check|kern-len|kern-cert|kern-keygen --image <file> ... (see the source header)".into()),
    };
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("uverity-mk: {e}");
            ExitCode::FAILURE
        }
    }
}
