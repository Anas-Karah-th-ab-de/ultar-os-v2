//! One keyslot: passphrase → Argon2id (or PBKDF2) → XTS key of the keyslot area, which holds
//! the AF-split master key; the digest tells the right key from a wrong one.

use crate::hash::Hash;
use crate::{
    af, num, Error, Key, Params, Reader, Rules, Secret, Sectors, KEY_LEN, SECTOR, STRIPES,
};
use argon2::{Algorithm, Argon2, Block, Version};
use serde_json::Value;
use zeroize::Zeroizing;

/// Largest keyslot area read (a damaged header must not ask for gigabytes).
const MAX_AREA: u64 = 16 << 20;
/// Most PBKDF2 iterations accepted from a header (keeps a forged header from hanging the start).
pub(crate) const MAX_ITER: u32 = 50_000_000;
/// Most memory (KiB) an Argon2 keyslot may ask for.
const MAX_MEMORY: u32 = 4 << 20;
/// Most memory (KiB) times passes of an Argon2 keyslot: 64 GiB, some minutes on a slow phone.
const MAX_WORK: u64 = 64 << 20;

pub struct Sealed {
    /// Argon2id salt.
    pub salt: [u8; 32],
    /// The encrypted keyslot area (4 KiB aligned).
    pub area: Vec<u8>,
}

/// Cost of Argon2: memory in KiB, passes, lanes.
type Cost = (u32, u32, u32);

/// `len` bytes of Argon2; memory that is not there is an error, never the end of the program.
fn argon2(
    pass: &[u8],
    salt: &[u8],
    (memory, time, lanes): Cost,
    algo: Algorithm,
    len: usize,
) -> Result<Secret, Error> {
    let params = argon2::Params::new(memory, time, lanes, Some(len)).map_err(|_| Error::Kdf)?;
    let mut room: Vec<Block> = Vec::new();
    room.try_reserve_exact(params.block_count())
        .map_err(|_| Error::Memory)?;
    room.resize(params.block_count(), Block::default());
    let mut out: Secret = Zeroizing::new(vec![0u8; len]);
    Argon2::new(algo, Version::V0x13, params)
        .hash_password_into_with_memory(pass, salt, &mut out, &mut room[..])
        .map_err(|_| Error::Kdf)?;
    Ok(out)
}

/// PBKDF2-HMAC-SHA-256 of the master key: the stored digest.
pub fn digest(key: &[u8], salt: &[u8], iterations: u32, len: usize) -> Vec<u8> {
    let mut out = vec![0u8; len];
    Hash::Sha256.pbkdf2(key, salt, iterations, &mut out);
    out
}

/// Keyslot area for `key` under `pass`.
pub fn seal(key: &Key, pass: &[u8], p: &Params) -> Result<Sealed, Error> {
    let mut salt = [0u8; 32];
    crate::random(&mut salt)?;
    let cost = (p.memory_kib, p.time, p.lanes);
    let slot_key = argon2(pass, &salt, cost, Algorithm::Argon2id, KEY_LEN)?;
    let split = af::split(Hash::Sha256, &key[..], STRIPES)?;
    let mut area = vec![0u8; split.len().div_ceil(4096) * 4096];
    area[..split.len()].copy_from_slice(&split);
    Sectors::of(&slot_key)
        .ok_or(Error::Kdf)?
        .encrypt(0, &mut area);
    Ok(Sealed { salt, area })
}

fn b64(v: &Value) -> Result<Vec<u8>, Error> {
    use base64::Engine;
    let s = v.as_str().ok_or(Error::Header("base64 field"))?;
    base64::engine::general_purpose::STANDARD
        .decode(s)
        .map_err(|_| Error::Header("base64"))
}

fn u32_of(v: &Value, what: &'static str) -> Result<u32, Error> {
    num(v)
        .and_then(|n| u32::try_from(n).ok())
        .ok_or(Error::Header(what))
}

/// The hash the header names in `v`, when `rules` allow it.
fn hash_of(v: &Value, rules: Rules, what: &'static str) -> Result<Hash, Error> {
    v.as_str()
        .and_then(Hash::named)
        .filter(|h| rules == Rules::Drive || *h == Hash::Sha256)
        .ok_or(Error::Unsupported(what))
}

/// The keyslot key of `len` bytes the passphrase gives.
fn slot_key(kdf: &Value, pass: &[u8], len: usize, rules: Rules) -> Result<Secret, Error> {
    let salt = b64(&kdf["salt"])?;
    match kdf["type"].as_str() {
        Some(t @ ("argon2id" | "argon2i")) => {
            let algo = match t {
                "argon2id" => Algorithm::Argon2id,
                _ => Algorithm::Argon2i,
            };
            let memory = u32_of(&kdf["memory"], "kdf memory")?;
            let time = u32_of(&kdf["time"], "kdf time")?;
            if memory > MAX_MEMORY {
                return Err(Error::Unsupported("kdf memory above 4 GiB"));
            }
            if u64::from(memory) * u64::from(time) > MAX_WORK {
                return Err(Error::Unsupported("kdf cost"));
            }
            let lanes = u32_of(&kdf["cpus"], "kdf cpus")?;
            argon2(pass, &salt, (memory, time, lanes), algo, len)
        }
        Some("pbkdf2") => {
            let hash = hash_of(&kdf["hash"], rules, "pbkdf2 hash")?;
            let iter = u32_of(&kdf["iterations"], "kdf iterations")?;
            if iter > MAX_ITER {
                return Err(Error::Unsupported("pbkdf2 iterations"));
            }
            let mut out: Secret = Zeroizing::new(vec![0u8; len]);
            hash.pbkdf2(pass, &salt, iter, &mut out);
            Ok(out)
        }
        _ => Err(Error::Unsupported("kdf type")),
    }
}

/// Whether both hold the same bytes, in a time that does not depend on them.
pub(crate) fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |d, (x, y)| d | (x ^ y)) == 0
}

/// Whether `key` matches the digest `d`.
fn matches(key: &[u8], d: &Value, rules: Rules) -> Result<bool, Error> {
    if d["type"] != "pbkdf2" {
        return Err(Error::Unsupported("digest (only pbkdf2)"));
    }
    let hash = hash_of(&d["hash"], rules, "digest hash")?;
    let iter = u32_of(&d["iterations"], "digest iterations")?;
    if iter > MAX_ITER {
        return Err(Error::Unsupported("digest iterations"));
    }
    let want = b64(&d["digest"])?;
    if want.is_empty() || want.len() > 64 {
        return Err(Error::Header("digest"));
    }
    let mut got = vec![0u8; want.len()];
    hash.pbkdf2(key, &b64(&d["salt"])?, iter, &mut got);
    Ok(same(&got, &want))
}

/// A key length AES-XTS has, when `rules` allow it.
fn key_len(v: &Value, rules: Rules, what: &'static str) -> Result<usize, Error> {
    match num(v) {
        Some(n) if n == KEY_LEN as u64 => Ok(KEY_LEN),
        Some(n) if n == KEY_LEN as u64 / 2 && rules == Rules::Drive => Ok(KEY_LEN / 2),
        _ => Err(Error::Unsupported(what)),
    }
}

/// Opens keyslot `s`: `Some(key)` when the passphrase is right.
pub fn open(
    s: &Value,
    d: &Value,
    read: &mut Reader<'_>,
    pass: &[u8],
    rules: Rules,
) -> Result<Option<Secret>, Error> {
    if s["type"] != "luks2" {
        return Err(Error::Unsupported("keyslot type"));
    }
    let len = key_len(&s["key_size"], rules, "keyslot key size")?;
    let af = &s["af"];
    if af["type"] != "luks1" {
        return Err(Error::Unsupported("AF (only luks1)"));
    }
    let hash = hash_of(&af["hash"], rules, "AF hash")?;
    let stripes = num(&af["stripes"])
        .filter(|&n| n > 0 && n <= MAX_AREA / KEY_LEN as u64)
        .ok_or(Error::Header("stripes"))? as usize;
    let area = &s["area"];
    if area["type"] != "raw" || area["encryption"] != "aes-xts-plain64" {
        return Err(Error::Unsupported("keyslot area cipher"));
    }
    let area_len = key_len(&area["key_size"], rules, "keyslot area cipher")?;
    let offset = num(&area["offset"]).ok_or(Error::Header("area offset"))?;
    let need = (len * stripes) as u64;
    let size = need.div_ceil(SECTOR) * SECTOR;
    if size > MAX_AREA || num(&area["size"]).is_none_or(|n| n < size) {
        return Err(Error::Header("area size"));
    }
    let key = slot_key(&s["kdf"], pass, area_len, rules)?;
    let merged = material(read, (offset, size as usize), &key, (hash, len, stripes))?;
    Ok(matches(&merged, d, rules)?.then_some(merged))
}

/// The master key in the keyslot area at `offset` (`size` bytes, whole sectors), decrypted with
/// `key` and merged from its stripes.
pub(crate) fn material(
    read: &mut Reader<'_>,
    (offset, size): (u64, usize),
    key: &[u8],
    (hash, len, stripes): (Hash, usize, usize),
) -> Result<Secret, Error> {
    let mut buf = Zeroizing::new(vec![0u8; size]);
    read(offset, &mut buf)?;
    let area = Sectors::of(key).ok_or(Error::Kdf)?;
    area.decrypt(0, &mut buf);
    Ok(af::merge(hash, &buf, len, stripes))
}
