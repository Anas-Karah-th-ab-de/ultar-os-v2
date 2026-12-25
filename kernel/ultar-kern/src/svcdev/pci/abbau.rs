//! The teardown of a device handle (`Drop for Bound`): when the last descriptor or mapping goes –
//! the process closed it, ended or crashed – the device stops before anything it could reach
//! leaves its domain, and it is bound again only in a state the kernel saw (SA-3 N-05, HW-11).
//!
//! In order: bus mastering off (read back), messages off, the wait for outstanding transactions,
//! a reset (function-level; power management only for a busy or stopped device) and the check that the device answers again;
//! then its vectors and bridges, then its DMA buffers. `ultar_iommu::stop::decide` says what
//! happens with them: a device that stayed busy without a reset, or did not come back after its
//! reset, keeps its buffers in its domain for good and is stopped as hung – no new binding until the
//! machine starts again. A storm stop (`iommu::Why::Storm`) is lifted only after a reset that
//! completed and with nothing of the domain held in the quarantine.

use super::{reset, sturm, Bound, HELD, PENDING, SLOT_USED, VECTOR_OWNER};
use crate::iommu::DmaDev;
use alloc::sync::Arc;
use core::sync::atomic::Ordering;
use ultar_iommu::stop::{decide, Buffers, Seen};

pub(super) fn teardown(b: &mut Bound) {
    let d = &b.dev;
    // 1. the device stops: no new DMA, no messages (before any buffer leaves the domain)
    let cmd = d.r32(0x04) & 0xffff;
    d.w32(0x04, cmd & !(1 << 2));
    let _ = d.r32(0x04);
    reset::messages_off(d);
    // 1b. what it already issued drains; a reset clears what the process left in it
    let pending = reset::still_pending(d);
    let dev = DmaDev::of(d);
    let how = reset::reset(d, pending || crate::iommu::stopped(dev).is_some());
    let back = how == ultar_iommu::stop::Reset::None || reset::back(d);
    let decision = decide(Seen { pending, reset: how, back });
    // (its buffers leave the domain it really is in, OFFEN-PLAN 7.27)
    crate::iommu::returned(dev);
    // 2. its vectors and bridges
    let inner = core::mem::take(&mut *b.inner.lock());
    for &v in &inner.vectors {
        if let Some(i) = crate::msi::pool_index(v) {
            VECTOR_OWNER[i].store(0, Ordering::Release);
        }
        super::release_vector(v);
    }
    super::detach_bridges(b.slot);
    PENDING[b.slot].store(0, Ordering::Release);
    // 3. the buffers: out of the domain (no mapping holds them any more: each holds this handle),
    // or kept for good when the device may still reach them
    let pages = inner.pages;
    if let Some(why) = decision.stop {
        crate::iommu::stop_device(dev, why);
    }
    for buf in inner.bufs {
        match (decision.buffers, Arc::try_unwrap(buf)) {
            (Buffers::Keep, Ok(buf)) => {
                crate::iommu::keep(buf.addr, buf.pages);
                core::mem::forget(buf);
            }
            // (`Free`, or a buffer something else still holds: its last holder frees it)
            (_, other) => drop(other),
        }
    }
    let left = crate::iommu::lift_after_reset(dev, decision.reset_done);
    sturm::released(b.slot);
    SLOT_USED.lock()[b.slot] = false;
    HELD.lock().retain(|x| *x != (d.bus, d.dev, d.func));
    let what = if decision.buffers == Buffers::Keep { "behalten" } else { "zurueck" };
    crate::kprintln!(
        "[pci-griff] {} freigegeben: bus-master aus, meldungen aus, {}{}, {pages} dma-seiten {what}{}",
        d.id(),
        reset::text(how),
        if pending { ", transaktionen ausstehend" } else { "" },
        match left {
            Some(why) => alloc::format!(", dma gestoppt ({}) - kein neues binden bis zum neustart", why.text()),
            None => alloc::string::String::new(),
        }
    );
    super::key(b.slot).changed(crate::kernspeed::Src::Geraet);
}
