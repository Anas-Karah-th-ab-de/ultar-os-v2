//! Bulk transfers of the mass storage driver, and how its commands get at their controller.
//!
//! One lock covers all controllers (`HC`). A command of a slow stick takes tens of milliseconds and held that lock the
//! whole time until 25.12.2026: keyboards and pointers at another controller, network adapters, sound and devices that
//! came or left waited behind it (OFFEN-PLAN 3.30). Now a command takes the controller for each step only – queue a
//! transfer, look for its end –, and between two looks it is free. A disk that is being set up has it in hand.

use super::{shared, w32, Event, Hc, EV_TRANSFER, TRB_NORMAL};
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, Ordering};

/// Time between two looks for the end of a transfer, in which others get at the controllers (µs).
const GAP_US: u64 = 2;

/// The way of a command to its controller.
pub(super) enum Way<'a> {
    /// In hand: the disk is being set up.
    Held(&'a mut Hc),
    /// Taken from the list for each step: its number, and whether the device left (its slot may be another one's then).
    Listed(usize, Arc<AtomicBool>),
}

impl Way<'_> {
    /// One step with the controller; `None`: it or the device is gone.
    pub(super) fn step<R>(&mut self, f: impl FnOnce(&mut Hc) -> R) -> Option<R> {
        match self {
            Way::Held(hc) => Some(f(hc)),
            Way::Listed(index, left) => {
                let mut all = shared::all();
                let hc = all.iter_mut().find(|h| h.index == *index)?;
                // (asked under the lock: a device leaves under it, too, `teardown::forget`)
                (!left.load(Ordering::Acquire)).then(|| f(hc))
            }
        }
    }

    /// Like [`Hc::transfer`], but the answer is the event of THIS transfer: the one for its last TRB, or – with a short
    /// packet – the one for the TRB where the device stopped (and the end event after it, if the controller sends one).
    /// With `transfer` the first event of the endpoint counts: a late event of an earlier transfer then
    /// answered the next one, every later transfer of the endpoint was one event behind, and a failed or
    /// timed-out transfer left the endpoint halted – every further read waited its full timeout (Beelink
    /// G1, USB stick: the installer's session needed minutes per step). A failure now resets the endpoint
    /// (stop, reset, dequeue behind the abandoned TRBs) so the next transfer starts clean.
    pub(super) fn transfer(&mut self, (slot, dci): (u32, u32), (buf, len): (u64, usize), ms: u64) -> Option<usize> {
        let trbs = self.step(|hc| queue(hc, slot, dci, buf, len))??;
        let last = trbs.last().map(|t| t.0).unwrap_or(0);
        let ours = |e: &Event| e.typ() == EV_TRANSFER && e.slot() == slot && e.ep() == dci && trbs.iter().any(|t| t.0 == e.param);
        let answer = self.wait_for(ours, ms);
        let Some(e) = answer.filter(|e| matches!(e.code(), 1 | 13)) else {
            // (at a device that left there is nothing to recover)
            self.step(|hc| {
                if answer.is_some() || !hc.gone(slot) {
                    hc.recover(slot, dci);
                }
            });
            return None;
        };
        let rest = (e.status & 0xff_ffff) as usize;
        let &(_, at, n) = trbs.iter().find(|t| t.0 == e.param)?;
        if e.param != last {
            // short packet in the middle: the controller may still report the end of the TD
            let _ = self.wait_for(|x| ours(x) && x.param == last, 20);
        }
        Some(at + n.saturating_sub(rest))
    }

    /// The event `ours` takes, within `ms`.
    fn wait_for(&mut self, ours: impl Fn(&Event) -> bool, ms: u64) -> Option<Event> {
        if let Way::Held(hc) = self {
            return hc.wait_for(ours, ms);
        }
        let end = crate::arch::uptime_ms() + ms;
        loop {
            // (the time first: somebody else may have held the controller for long, and taken the event for us)
            let over = crate::arch::uptime_ms() > end;
            let seen = self.step(|hc| hc.look_for(&ours))?;
            if seen.is_some() || over {
                return seen;
            }
            // what keyboards and pointers reported is for a core that sleeps: this one is busy for a while
            crate::apic::without_interrupts(crate::proc::nap::to_user);
            crate::arch::sleep_us(GAP_US);
        }
    }
}

/// Queues `len` bytes at `buf`, a TRB for each page, and rings the bell: (address, offset, length) of the TRBs.
/// `None`: the device has no such endpoint any more.
fn queue(hc: &mut Hc, slot: u32, dci: u32, buf: u64, len: usize) -> Option<Vec<(u64, usize, usize)>> {
    let ring = hc.ring(slot, dci)?;
    let mut off = 0usize;
    let mut trbs = Vec::new();
    loop {
        let a = buf + off as u64;
        let n = (4096 - (a & 0xfff) as usize).min(len - off);
        let end = off + n >= len;
        let at = ring.push(a, n as u32, (TRB_NORMAL << 10) | if end { (1 << 5) | (1 << 2) } else { (1 << 4) | (1 << 2) });
        trbs.push((at, off, n));
        off += n;
        if end {
            break;
        }
    }
    w32(hc.db + slot as u64 * 4, dci);
    Some(trbs)
}
