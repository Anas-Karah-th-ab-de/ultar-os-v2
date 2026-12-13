//! `ultar-modelpack` – make, sign, check and install model packs.
//!
//! ```text
//! ultar-modelpack make <out-dir> --id ID --tier T --version V --ram-mb N [--gpu vulkan]
//!                      --name-ar TEXT --name-en TEXT [--name-de TEXT] [--part-mb N]
//!                      --file ROLE=PATH=LICENCE ...       parts + unsigned manifest
//! ultar-modelpack sign <manifest> --key <file with 64 hex of the private key>
//! ultar-modelpack verify <manifest> [--trusted DIR]
//! ultar-modelpack find <media-dir> [--trusted DIR]       signed packs on sticks
//! ultar-modelpack install <manifest> --from DIR --to ROOT [--trusted DIR]
//! ```
//!
//! `make` and `sign` run on the publisher's side (the delivery signs with the Store key in
//! GitHub Actions); the device only verifies and installs.

use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use ultar_modelpack::manifest::{plain_name, Manifest, SUFFIX};
use ultar_modelpack::source::{find, FolderSource};
use ultar_modelpack::store::Store;

const TRUSTED: &str = "/etc/ultar/trusted-keys";

fn opt(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1).cloned())
}

fn opts(args: &[String], name: &str) -> Vec<String> {
    args.windows(2)
        .filter(|w| w[0] == name)
        .map(|w| w[1].clone())
        .collect()
}

fn trusted(args: &[String]) -> PathBuf {
    PathBuf::from(opt(args, "--trusted").unwrap_or_else(|| TRUSTED.into()))
}

fn quote(s: &str) -> String {
    toml::Value::String(s.to_owned()).to_string()
}

/// Cuts `path` into parts of `part` bytes named by their SHA-256 in `out`; answers the
/// whole file's size, its SHA-256 and the part hashes.
fn cut(path: &Path, out: &Path, part: u64) -> Result<(u64, String, Vec<String>), String> {
    let mut f = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut whole = Sha256::new();
    let mut parts = Vec::new();
    let mut size = 0u64;
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let tmp = out.join(".part.tmp");
        let mut w = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
        let mut h = Sha256::new();
        let mut n = 0u64;
        while n < part {
            let want = ((part - n) as usize).min(buf.len());
            let r = f.read(&mut buf[..want]).map_err(|e| e.to_string())?;
            if r == 0 {
                break;
            }
            h.update(&buf[..r]);
            whole.update(&buf[..r]);
            w.write_all(&buf[..r]).map_err(|e| e.to_string())?;
            n += r as u64;
        }
        drop(w);
        if n == 0 {
            let _ = std::fs::remove_file(&tmp);
            break;
        }
        let sha = hex::encode(h.finalize());
        std::fs::rename(&tmp, out.join(&sha)).map_err(|e| e.to_string())?;
        parts.push(sha);
        size += n;
        if n < part {
            break;
        }
    }
    Ok((size, hex::encode(whole.finalize()), parts))
}

fn make(args: &[String]) -> Result<(), String> {
    let out = PathBuf::from(args.first().ok_or("make: <out-dir> missing")?);
    let need = |n: &str| opt(args, n).ok_or(format!("make: {n} missing"));
    let id = need("--id")?;
    let part: u64 = opt(args, "--part-mb")
        .unwrap_or_else(|| "1024".into())
        .parse::<u64>()
        .map_err(|_| "--part-mb: number")?
        << 20;
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let mut body = format!(
        "format = \"ultar-modelpack-v1\"\nid = {}\ntier = {}\nversion = {}\npart_size = {part}\n\n[needs]\nram_mb = {}\n",
        quote(&id),
        quote(&need("--tier")?),
        quote(&need("--version")?),
        need("--ram-mb")?.parse::<u64>().map_err(|_| "--ram-mb: number")?
    );
    if let Some(g) = opt(args, "--gpu") {
        body += &format!("gpu = {}\n", quote(&g));
    }
    body += &format!(
        "\n[name]\nar = {}\nen = {}\n",
        quote(&need("--name-ar")?),
        quote(&need("--name-en")?)
    );
    if let Some(de) = opt(args, "--name-de") {
        body += &format!("de = {}\n", quote(&de));
    }
    for spec in opts(args, "--file") {
        let mut it = spec.splitn(3, '=');
        let (Some(role), Some(path), Some(licence)) = (it.next(), it.next(), it.next()) else {
            return Err(format!("--file {spec}: ROLE=PATH=LICENCE"));
        };
        let path = PathBuf::from(path);
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        eprintln!("cutting {}", path.display());
        let (size, sha, parts) = cut(&path, &out, part)?;
        let list: Vec<String> = parts.iter().map(|p| quote(p)).collect();
        body += &format!(
            "\n[[file]]\nrole = {}\nname = {}\nsize = {size}\nsha256 = {}\nlicence = {}\nparts = [{}]\n",
            quote(role),
            quote(&name),
            quote(&sha),
            quote(licence),
            list.join(", ")
        );
    }
    Manifest::parse(&body).map_err(|e| e.to_string())?;
    if !plain_name(&id) {
        return Err("--id: plain name".into());
    }
    let path = out.join(format!("{id}{SUFFIX}"));
    std::fs::write(&path, body).map_err(|e| e.to_string())?;
    println!("{}", path.display());
    Ok(())
}

fn sign(args: &[String]) -> Result<(), String> {
    let path = PathBuf::from(args.first().ok_or("sign: <manifest> missing")?);
    let key = std::fs::read_to_string(opt(args, "--key").ok_or("sign: --key missing")?)
        .map_err(|e| e.to_string())?;
    let bytes = hex::decode(key.trim()).map_err(|_| "key: 64 hex digits")?;
    let arr = <[u8; 32]>::try_from(bytes.as_slice()).map_err(|_| "key: 64 hex digits")?;
    let body = std::fs::read(&path).map_err(|e| e.to_string())?;
    let blob = ultar_modelpack::sign::sign(&body, &ed25519_dalek::SigningKey::from_bytes(&arr));
    let mut sig = path.into_os_string();
    sig.push(".sig");
    std::fs::write(&sig, blob).map_err(|e| e.to_string())
}

fn verify(args: &[String]) -> Result<(), String> {
    let path = PathBuf::from(args.first().ok_or("verify: <manifest> missing")?);
    let (m, signer) =
        ultar_modelpack::sign::load(&path, &trusted(args)).map_err(|e| e.to_string())?;
    println!(
        "ok {} {} tier={} files={} bytes={} signer={signer}",
        m.id,
        m.version,
        m.tier.id(),
        m.files.len(),
        m.total_size()
    );
    Ok(())
}

fn find_cmd(args: &[String]) -> Result<(), String> {
    let media = PathBuf::from(args.first().ok_or("find: <media-dir> missing")?);
    let (found, bad) = find(&media, &trusted(args));
    for f in found {
        println!(
            "pack {} {} {} {}",
            f.manifest.id,
            f.manifest.version,
            f.manifest.tier.id(),
            f.dir.display()
        );
    }
    for (p, e) in bad {
        println!("refused {}: {e}", p.display());
    }
    Ok(())
}

fn install(args: &[String]) -> Result<(), String> {
    let path = PathBuf::from(args.first().ok_or("install: <manifest> missing")?);
    let (m, _) = ultar_modelpack::sign::load(&path, &trusted(args)).map_err(|e| e.to_string())?;
    let from = opt(args, "--from").ok_or("install: --from missing")?;
    let store = Store::new(opt(args, "--to").ok_or("install: --to missing")?);
    let mut last = 0u64;
    store
        .fetch(&m, &FolderSource(from.into()), &mut |done, total| {
            let pct = done * 100 / total.max(1);
            if pct != last {
                last = pct;
                eprintln!("{pct} %");
            }
        })
        .map_err(|e| e.to_string())?;
    store.assemble(&m).map_err(|e| e.to_string())?;
    println!("installed {} {}", m.id, m.version);
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let rest = args.get(1..).unwrap_or_default();
    let r = match args.first().map(String::as_str) {
        Some("make") => make(rest),
        Some("sign") => sign(rest),
        Some("verify") => verify(rest),
        Some("find") => find_cmd(rest),
        Some("install") => install(rest),
        _ => Err("usage: ultar-modelpack make|sign|verify|find|install …".into()),
    };
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("ultar-modelpack: {e}");
            ExitCode::FAILURE
        }
    }
}
