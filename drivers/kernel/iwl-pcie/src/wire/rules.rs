//! The rules of the country on the way from the driver process to the kernel: how many channels,
//! each with its number and one byte of bits.

use super::{R, W};
use alloc::vec::Vec;
use ultar_iwl::regulatory::{Channel, Rules};

const SPEAKS: u8 = 1;
const RADAR: u8 = 2;
const INDOOR: u8 = 4;
const WIDE: u8 = 8;
const WIDER: u8 = 16;

pub(super) fn put(w: &mut W, r: Option<&Rules>) {
    let Some(r) = r else {
        w.u8(0);
        return;
    };
    let n = r.channels.len().min(u8::MAX as usize);
    w.u8(1).raw(&r.country).u8(r.source).u8(n as u8);
    for c in &r.channels[..n] {
        let bits = [(c.speaks, SPEAKS), (c.radar, RADAR), (c.indoor, INDOOR), (c.wide, WIDE), (c.wider, WIDER)];
        w.u8(c.number).u8(bits.iter().filter(|b| b.0).map(|b| b.1).sum());
    }
}

pub(super) fn get(r: &mut R) -> Option<Option<Rules>> {
    if !r.flag()? {
        return Some(None);
    }
    let country = r.take(2)?.try_into().ok()?;
    let (source, n) = (r.u8()?, r.u8()?);
    let mut channels = Vec::new();
    for _ in 0..n {
        let (number, bits) = (r.u8()?, r.u8()?);
        let has = |b: u8| bits & b != 0;
        if bits >= 2 * WIDER {
            return None;
        }
        channels.push(Channel { number, speaks: has(SPEAKS), radar: has(RADAR), indoor: has(INDOOR), wide: has(WIDE), wider: has(WIDER) });
    }
    Some(Some(Rules { country, source, channels }))
}
