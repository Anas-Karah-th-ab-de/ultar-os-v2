//! Anti-forensic split (LUKS1 AF): the key spread over `stripes` blocks, so that erasing a
//! small part of the keyslot area destroys the key. Ultar writes it with SHA-256.

use crate::hash::Hash;
use crate::Error;
use zeroize::Zeroizing;

/// Each part of a digest's length (and the shorter rest) becomes hash(index BE32 || part).
fn diffuse(hash: Hash, buf: &mut [u8]) {
    for (i, part) in buf.chunks_mut(hash.size()).enumerate() {
        hash.diffuse(i as u32, part);
    }
}

fn xor(acc: &mut [u8], other: &[u8]) {
    acc.iter_mut().zip(other).for_each(|(a, b)| *a ^= b);
}

/// Splits `key` into `stripes` blocks (the first `stripes - 1` random).
pub fn split(hash: Hash, key: &[u8], stripes: usize) -> Result<Zeroizing<Vec<u8>>, Error> {
    let n = key.len();
    let mut out = Zeroizing::new(vec![0u8; n * stripes]);
    crate::random(&mut out[..n * (stripes - 1)])?;
    let mut acc = Zeroizing::new(vec![0u8; n]);
    for i in 0..stripes - 1 {
        xor(&mut acc, &out[i * n..(i + 1) * n]);
        diffuse(hash, &mut acc);
    }
    let last = &mut out[(stripes - 1) * n..];
    last.copy_from_slice(&acc);
    xor(last, key);
    Ok(out)
}

/// The key of `n` bytes from `data` (`stripes` blocks, split with `hash`).
pub fn merge(hash: Hash, data: &[u8], n: usize, stripes: usize) -> Zeroizing<Vec<u8>> {
    let mut acc = Zeroizing::new(vec![0u8; n]);
    for i in 0..stripes - 1 {
        xor(&mut acc, &data[i * n..(i + 1) * n]);
        diffuse(hash, &mut acc);
    }
    xor(&mut acc, &data[(stripes - 1) * n..stripes * n]);
    acc
}
