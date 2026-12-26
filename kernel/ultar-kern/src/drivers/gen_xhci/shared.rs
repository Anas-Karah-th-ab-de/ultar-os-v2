//! A controller at which a device is set up, and the others who use it meanwhile (OFFEN-PLAN 4.23).
//!
//! Setting a device up takes 0.1 to 11 seconds, and nearly all of it is waiting: for the port, for the answers of a device
//! that may give none. Until 25.12.2026 the lock of all controllers was held so long: the pointer at another
//! controller stood still, and who read a stick waited with the lock of the file systems, behind it everybody who
//! wanted a file. Now `hotplug` takes the controller it works at out of the list ([`take`]), and whenever the set-up
//! waits, the controller lies in the list again ([`Hc::breathe`]).
//!
//! What the others may do meanwhile is what they do anyway: queue transfers of their own devices, take events (what is
//! the set-up's stays in `pending`), start and stop their streams. Nobody else sets devices up or takes some away: that needs
//! `devices::CONTROL`, which the one who called `hotplug` has. So one controller is out at most.

use super::{Hc, Pages, Ring, HC};
use alloc::collections::VecDeque;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicUsize, Ordering};
use spin::MutexGuard;

/// The number of the controller that is out of the list, plus one; 0: none. Changed under the lock of the list.
static OUT: AtomicUsize = AtomicUsize::new(0);

/// The list with every controller in it: waits until none is out, some microseconds at a time.
pub(super) fn all() -> MutexGuard<'static, Vec<Hc>> {
    loop {
        if let Some(list) = whole(HC.lock()) {
            return list;
        }
        crate::arch::sleep_us(1);
    }
}

/// The list if nobody has it and no controller is out.
pub(super) fn try_all() -> Option<MutexGuard<'static, Vec<Hc>>> {
    HC.try_lock().and_then(whole)
}

fn whole(list: MutexGuard<'static, Vec<Hc>>) -> Option<MutexGuard<'static, Vec<Hc>>> {
    (OUT.load(Ordering::Acquire) == 0).then_some(list)
}

/// Takes controller `index` out of the list for a look at its ports. Under `devices::CONTROL`.
pub(super) fn take(index: usize) -> Option<Hc> {
    let mut list = HC.lock();
    let i = list.iter().position(|h| h.index == index)?;
    let mut hc = list.swap_remove(i);
    OUT.store(index + 1, Ordering::Release);
    hc.out = true;
    Some(hc)
}

/// Puts back what [`take`] gave.
pub(super) fn give(mut hc: Hc) {
    hc.out = false;
    let mut list = HC.lock();
    list.push(hc);
    OUT.store(0, Ordering::Release);
}

impl Hc {
    /// Waits `us` microseconds. If the controller was taken out of the list, the others have it meanwhile.
    pub(super) fn breathe(&mut self, us: u64) {
        if !self.out {
            return crate::arch::sleep_us(us);
        }
        let (index, stand_in) = (self.index, self.stand_in());
        give(core::mem::replace(self, stand_in));
        crate::arch::sleep_us(us);
        // (it is there: only who has `devices::CONTROL` takes one away for good)
        *self = loop {
            if let Some(hc) = take(index) {
                break hc;
            }
            crate::arch::pause();
        };
    }

    /// What stands in the place of this controller while it is in the list: nothing is done with it.
    fn stand_in(&self) -> Hc {
        Hc {
            index: usize::MAX,
            dma: self.dma,
            ports: 0,
            op: 0,
            rt: 0,
            db: 0,
            ctx: 0,
            dcbaa: 0,
            pages: Pages { dma: self.dma, list: Vec::new() },
            cmd: Ring::at(0),
            ev_base: 0,
            ev_idx: 0,
            ev_cycle: 0,
            max_slots: 0,
            rings: Vec::new(),
            pending: VecDeque::new(),
            kbds: Vec::new(),
            keys: VecDeque::new(),
            hubs: Vec::new(),
            next_hub: 0,
            out: false,
        }
    }
}
