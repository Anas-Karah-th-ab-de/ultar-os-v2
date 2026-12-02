// SPDX-License-Identifier: GPL-2.0-only
//! RSA-OAEP (SHA-256, MGF1-SHA-256, empty label; RFC 8017 §7.1.1) under a 1024-bit public key:
//! what the key exchange needs to hand the master key to the dock. Only the public operation –
//! nothing here is secret-dependent in its timing beyond the message itself, and the exponent
//! is public.

use crate::hash::{sha256, sha256_parts};

/// Bytes of the modulus.
pub const K: usize = 128;
/// 32-bit limbs of a number of that size, plus one for carries.
const N: usize = K / 4 + 1;

type Num = [u32; N];

fn from_be(bytes: &[u8]) -> Num {
    let mut n = [0u32; N];
    for (i, b) in bytes.iter().rev().enumerate() {
        n[i / 4] |= u32::from(*b) << (8 * (i % 4));
    }
    n
}

fn to_be(n: &Num) -> [u8; K] {
    core::array::from_fn(|i| {
        let j = K - 1 - i;
        (n[j / 4] >> (8 * (j % 4))) as u8
    })
}

fn at_least(a: &Num, b: &Num) -> bool {
    for i in (0..N).rev() {
        if a[i] != b[i] {
            return a[i] > b[i];
        }
    }
    true
}

fn sub(a: &mut Num, b: &Num) {
    let mut borrow = 0u64;
    for i in 0..N {
        let d = u64::from(a[i])
            .wrapping_sub(u64::from(b[i]))
            .wrapping_sub(borrow);
        a[i] = d as u32;
        borrow = (d >> 63) & 1;
    }
}

/// `a = 2a mod m` (a < m).
fn double(a: &mut Num, m: &Num) {
    let mut carry = 0u32;
    for limb in a.iter_mut() {
        let next = *limb >> 31;
        *limb = (*limb << 1) | carry;
        carry = next;
    }
    if at_least(a, m) {
        sub(a, m);
    }
}

/// `a = a + b mod m` (a, b < m).
fn add(a: &mut Num, b: &Num, m: &Num) {
    let mut carry = 0u64;
    for i in 0..N {
        let s = u64::from(a[i]) + u64::from(b[i]) + carry;
        a[i] = s as u32;
        carry = s >> 32;
    }
    if at_least(a, m) {
        sub(a, m);
    }
}

/// `a·b mod m`, bit by bit (a public-key operation with a short exponent needs a few dozen).
fn mul(a: &Num, b: &Num, m: &Num) -> Num {
    let mut r = [0u32; N];
    for i in (0..K * 8).rev() {
        double(&mut r, m);
        if (b[i / 32] >> (i % 32)) & 1 != 0 {
            add(&mut r, a, m);
        }
    }
    r
}

/// `base^exponent mod modulus`, all big endian; `None` if the base is not below the modulus.
pub fn power(base: &[u8; K], exponent: &[u8], modulus: &[u8; K]) -> Option<[u8; K]> {
    let (m, b) = (from_be(modulus), from_be(base));
    if at_least(&b, &m) {
        return None;
    }
    let mut r = from_be(&[1]);
    for byte in exponent {
        for bit in (0..8).rev() {
            r = mul(&r, &r, &m);
            if (byte >> bit) & 1 != 0 {
                r = mul(&r, &b, &m);
            }
        }
    }
    Some(to_be(&r))
}

/// XOR `out` with the mask generated from `seed` (MGF1 with SHA-256).
fn mask(out: &mut [u8], seed: &[u8]) {
    for (counter, chunk) in out.chunks_mut(32).enumerate() {
        let block = sha256_parts(&[seed, &(counter as u32).to_be_bytes()]);
        for (o, b) in chunk.iter_mut().zip(block) {
            *o ^= b;
        }
    }
}

/// Encrypt `message` (at most 62 bytes) with the random `seed` under the key.
pub fn oaep(
    message: &[u8],
    seed: &[u8; 32],
    modulus: &[u8; K],
    exponent: &[u8],
) -> Option<[u8; K]> {
    const DB: usize = K - 32 - 1;
    if message.len() > DB - 32 - 1 {
        return None;
    }
    let mut em = [0u8; K];
    let (head, db) = em.split_at_mut(K - DB);
    db[..32].copy_from_slice(&sha256(&[]));
    db[DB - message.len() - 1] = 1;
    db[DB - message.len()..].copy_from_slice(message);
    mask(db, seed);
    head[1..].copy_from_slice(seed);
    mask(&mut head[1..], db);
    power(&em, exponent, modulus)
}

#[cfg(test)]
mod tests;
