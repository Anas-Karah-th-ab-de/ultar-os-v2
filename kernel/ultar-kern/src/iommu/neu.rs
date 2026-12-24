//! A domain for a device that was plugged in while the system runs (OFFEN-PLAN 3.20): the tables of
//! [`super::init`] know only what the first scan found; every other requester id lies in the shared domain, which
//! maps nothing but the firmware's reserved regions. A device that came later gets an entry, a table and a domain id
//! of its own like the others – without them it gets no driver (fail-closed).

use super::tables::build_slpt;
use super::{amd, state, zero_page, Domain, State, DOMAINS, LEVELS, ROOT, SHARED};
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};

/// Domain ids every unit offers, and the address width field of the context entries ([`super::domains::build`]).
static DIDS: AtomicU32 = AtomicU32::new(0);
static WIDTH: AtomicU64 = AtomicU64::new(0);

/// What a later domain needs to know of the first ones.
pub(super) fn note(dids: u32, width: u64) {
    DIDS.store(dids, Ordering::Relaxed);
    WIDTH.store(width, Ordering::Relaxed);
}

/// The context table of `bus` for the devices of its own: the one it has, else a new one whose every entry
/// names the shared domain, entered into the root table.
fn context_table(list: &[Domain], bus: u8) -> Option<u64> {
    if let Some(d) = list.iter().find(|d| d.bus == bus && d.ctx != 0) {
        return Some(d.ctx & !0xfff);
    }
    let page = zero_page()?;
    let shared = SHARED.lock().0;
    let (lo, hi) = ultar_iommu::context_entry(shared, ultar_iommu::SHARED_DOMAIN, WIDTH.load(Ordering::Relaxed) as u8);
    for i in 0..256u64 {
        // SAFETY: the fresh, identity-mapped table page from `zero_page`; `i * 16 + 8` stays inside it.
        unsafe {
            core::ptr::write_volatile((page + i * 16) as *mut u64, lo);
            core::ptr::write_volatile((page + i * 16 + 8) as *mut u64, hi);
        }
    }
    super::flush_range(page, 4096);
    super::kontext::write(ROOT.load(Ordering::Relaxed) + bus as u64 * 16, &[page | 1, 0]);
    Some(page)
}

/// Fills in where the entry of `d` lies and what it says. `None`: no memory.
fn entry(list: &[Domain], d: &mut Domain) -> Option<()> {
    if amd::on() {
        (d.ctx, d.want) = amd::entry_for(d)?;
        return Some(());
    }
    let page = context_table(list, d.bus)?;
    d.ctx = page + ((d.dev as u64 & 0x1f) << 3 | d.func as u64 & 7) * 16;
    let (lo, hi) = ultar_iommu::context_entry(d.slpt, d.did, WIDTH.load(Ordering::Relaxed) as u8);
    d.want = [lo, hi, 0, 0];
    Some(())
}

/// A domain of its own for the function `p`, which was not there at the start – or the one the last device at
/// this place had: its buffers left it with that device's driver. `false`: none (no id or memory left, or a unit did
/// not confirm the new entry): the function must not get a driver. Without an IOMMU there is nothing to do.
pub fn add_device(p: &crate::pci::PciDev) -> bool {
    if !matches!(state(), State::Partial | State::Complete) || ROOT.load(Ordering::Relaxed) == 0 {
        return true;
    }
    crate::apic::without_interrupts(|| {
        let mut list = DOMAINS.lock();
        if let Some(d) = list.iter_mut().find(|d| (d.bus, d.dev, d.func) == (p.bus, p.dev, p.func)) {
            d.driver = None;
            return d.ctx != 0 && super::kontext::enter(d);
        }
        let did = list.iter().map(|d| d.did).max().unwrap_or(ultar_iommu::SHARED_DOMAIN) as u32 + 1;
        if did >= DIDS.load(Ordering::Relaxed) {
            crate::kprintln!("[iommu] {}: no domain id left - no driver", p.id());
            return false;
        }
        let Some(slpt) = build_slpt(&[], LEVELS.load(Ordering::Relaxed)) else { return false };
        let space = ultar_iommu::space::Space::new();
        let mut d = Domain { bus: p.bus, dev: p.dev, func: p.func, did: did as u16, slpt, ctx: 0, want: [0; 4], space, driver: None };
        if entry(&list, &mut d).is_none() || !super::kontext::enter(&d) {
            return false;
        }
        list.push(d);
        true
    })
}
