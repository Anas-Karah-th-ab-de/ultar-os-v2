//! The access point's part of the bridge: what `netd` orders of the card, and who its guests are.

use super::{R, W};
use crate::host::{Asked, Order, Seen};
use alloc::vec::Vec;
use ultar_iwl::Mac;

fn mac_or_none(w: &mut W, m: &Option<Mac>) {
    match m {
        Some(m) => w.u8(1).raw(m),
        None => w.u8(0),
    };
}

/// An order behind its request's number.
pub(super) fn put_order(w: &mut W, o: &Order) {
    match o {
        Order::Start { channel, interval, dtim, head, tail } => {
            w.u8(1).u8(*channel).u16(*interval).u8(*dtim).bytes(head).bytes(tail);
        }
        Order::Stop => _ = w.u8(2),
        Order::Frame { frame } => _ = w.u8(3).bytes(frame),
        Order::Station(a) => {
            w.u8(4).raw(&a.mac).u16(a.aid).u8(a.qos as u8).u8(a.protects as u8);
            w.bytes(&a.rates);
            w.opt(a.ht.as_ref().map(|h| &h[..])).opt(a.vht.as_ref().map(|v| &v[..]));
        }
        Order::Key { station, idx, key } => {
            w.u8(5);
            mac_or_none(w, station);
            w.u8(*idx).raw(key);
        }
        Order::Open { station } => _ = w.u8(6).raw(station),
        Order::Gone { station } => _ = w.u8(7).raw(station),
    }
}

/// A body of a fixed length that may be missing.
fn body<const N: usize>(r: &mut R) -> Option<Option<[u8; N]>> {
    match r.opt()? {
        Some(b) => Some(Some(b.try_into().ok()?)),
        None => Some(None),
    }
}

/// An order read back.
pub(super) fn get_order(r: &mut R) -> Option<Order> {
    Some(match r.u8()? {
        1 => Order::Start {
            channel: r.u8()?,
            interval: r.u16()?,
            dtim: r.u8()?,
            head: r.bytes()?,
            tail: r.bytes()?,
        },
        2 => Order::Stop,
        3 => Order::Frame { frame: r.bytes()? },
        4 => Order::Station(Asked {
            mac: r.mac()?,
            aid: r.u16()?,
            qos: r.flag()?,
            protects: r.flag()?,
            rates: r.bytes()?,
            ht: body(r)?,
            vht: body(r)?,
        }),
        5 => Order::Key {
            station: if r.flag()? { Some(r.mac()?) } else { None },
            idx: r.u8()?,
            key: r.take(16)?.try_into().ok()?,
        },
        6 => Order::Open { station: r.mac()? },
        7 => Order::Gone { station: r.mac()? },
        _ => return None,
    })
}

/// The guests in an answer.
pub(super) fn put_guests(w: &mut W, list: &[Seen]) {
    let n = list.len().min(u8::MAX as usize);
    w.u8(n as u8);
    for g in &list[..n] {
        w.raw(&g.mac).u32(g.idle_ms).u8(g.signal_dbm as u8).u8(g.open as u8);
    }
}

/// The guests read back.
pub(super) fn get_guests(r: &mut R) -> Option<Vec<Seen>> {
    let one = |r: &mut R| {
        Some(Seen {
            mac: r.mac()?,
            idle_ms: r.u32()?,
            signal_dbm: r.u8()? as i8,
            open: r.flag()?,
        })
    };
    let n = r.u8()?;
    (0..n).map(|_| one(r)).collect()
}
