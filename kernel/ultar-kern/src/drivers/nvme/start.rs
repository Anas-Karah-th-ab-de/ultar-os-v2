//! Switching a controller on, and switching it on again when it stopped answering (OFFEN-PLAN 7.18).
//!
//! A command whose wait ran out still belongs to the drive: it may write into the read buffer, or fetch a write's data
//! from it, long after the kernel has put the next command's data there. That would be wrong data in a file or on the
//! disk without any error. So after such a command nothing is sent before the controller was switched off (CC.EN = 0,
//! confirmed by CSTS.RDY = 0: it uses no queue and no buffer any more, NVMe 2.0 §3.7.2) and on again with fresh queues.
//! Then the command is given once more.

use super::{dma_alloc, poll, r32, r64, w32, w64, Nvme, Q, QN};
use crate::driver::Result;
use crate::iommu::DmaDev;
use ultar_ringe::neustart::Versuche;

const CC: u64 = 0x14;
const CSTS: u64 = 0x1c;
const CSTS_READY: u32 = 1;
const CSTS_FATAL: u32 = 2;

/// How a command ended without success.
#[derive(Debug)]
pub(super) enum Ende {
    /// The drive refused it with this status: the queues are in order.
    Fehler(u16),
    /// No answer in time, or an impossible one: the command may still be under way.
    Still(&'static str),
}

impl From<Ende> for alloc::string::String {
    fn from(e: Ende) -> Self {
        match e {
            Ende::Fehler(st) => alloc::format!("NVMe-Fehler {st:#x}"),
            Ende::Still(what) => alloc::format!("NVMe: {what}"),
        }
    }
}

/// What a restart needs of the controller, and how often there was one.
pub(super) struct Steuerung {
    bar: u64,
    /// The drive did not answer: no command before a restart.
    pub(super) haengt: bool,
    /// The drive erases itself (`pflege.rs`): no command before that is over – a restart would break it off.
    pub(super) loescht: bool,
    versuche: Versuche,
}

impl Steuerung {
    pub(super) fn new(bar: u64) -> Steuerung {
        Steuerung { bar, haengt: false, loescht: false, versuche: Versuche::default() }
    }
}

/// Longest time the controller takes to switch on or off (CAP.TO, in half seconds).
fn grenze(bar: u64) -> u64 {
    crate::arch::uptime_ms() + ((r64(bar) >> 24) & 0xff) * 500 + 1000
}

/// The controller was pulled out: its registers read all ones, it reaches no memory any more.
pub(super) fn weg(bar: u64) -> bool {
    r32(bar + CSTS) == u32::MAX
}

/// The wait for a completion is over when it is `there`, or when the drive was pulled out: then nothing comes any more, and
/// the lock of every disk hangs on this wait. (Asked only after 50 ms: a register costs more than a look into memory.)
pub(super) fn vorbei(bar: u64, there: impl Fn() -> bool) -> impl FnMut() -> bool {
    let spaeter = crate::arch::uptime_ms() + 50;
    move || there() || crate::arch::uptime_ms() > spaeter && weg(bar)
}

/// Switches the controller off; `false`: it did not confirm and may still use queues and buffers.
pub(super) fn aus(bar: u64) -> bool {
    if weg(bar) {
        return true;
    }
    w32(bar + CC, r32(bar + CC) & !1);
    poll(grenze(bar), || r32(bar + CSTS) & CSTS_READY == 0)
}

/// Switches the controller on with the admin queue `admin`.
pub(super) fn an(bar: u64, admin: &Q) -> Result<()> {
    w32(bar + 0x24, ((QN as u32 - 1) << 16) | (QN as u32 - 1));
    w64(bar + 0x28, admin.sq);
    w64(bar + 0x30, admin.cq);
    // EN, NVM-Befehlssatz, 4-KB-Seiten, SQ-Eintrag 64 B (2^6), CQ-Eintrag 16 B (2^4)
    w32(bar + CC, 1 | (6 << 16) | (4 << 20));
    if !poll(grenze(bar), || r32(bar + CSTS) & (CSTS_READY | CSTS_FATAL) != 0) {
        return Err("Controller wird nicht bereit".into());
    }
    if r32(bar + CSTS) & CSTS_FATAL != 0 {
        return Err("Controller meldet schweren Fehler".into());
    }
    Ok(())
}

/// Tells the controller its I/O queue `io`: first the completion queue, then the submission queue.
pub(super) fn ea_schlangen(admin: &mut Q, io: &Q) -> core::result::Result<(), Ende> {
    let mut c = [0u32; 16];
    c[0] = 0x05 | (3 << 16);
    c[6] = io.cq as u32;
    c[7] = (io.cq >> 32) as u32;
    c[10] = ((QN as u32 - 1) << 16) | 1;
    c[11] = 1 | if io.irq { 2 } else { 0 }; // physisch zusammenhängend; Interrupt (Vektor 0), wenn eingerichtet
    admin.run(&c)?;
    c = [0u32; 16];
    c[0] = 0x01 | (4 << 16);
    c[6] = io.sq as u32;
    c[7] = (io.sq >> 32) as u32;
    c[10] = ((QN as u32 - 1) << 16) | 1;
    c[11] = (1 << 16) | 1; // gehört zu CQ 1, zusammenhängend
    admin.run(&c).map(|_| ())
}

impl Q {
    pub(super) fn new(dma: DmaDev, bar: u64, qid: u16, stride: u64) -> Option<Q> {
        Some(Q {
            sq: dma_alloc(dma, 1)?,
            cq: dma_alloc(dma, 1)?,
            sq_tail: 0,
            cq_head: 0,
            phase: true,
            irq: false,
            sq_db: bar + 0x1000 + (2 * qid as u64) * stride,
            cq_db: bar + 0x1000 + (2 * qid as u64 + 1) * stride,
            qid,
            bar,
        })
    }

    /// Empty again, as the controller expects it after it was switched on. Only while it is off.
    fn leeren(&mut self) {
        for page in [self.sq, self.cq] {
            // SAFETY: a queue page of this driver (`dma_alloc`); the controller is off and uses none of them.
            unsafe { core::ptr::write_bytes(page as *mut u8, 0, 4096) };
        }
        (self.sq_tail, self.cq_head, self.phase) = (0, 0, true);
    }
}

impl Nvme {
    /// Runs `auftrag` (commands on the I/O queue); when the drive does not answer, the controller is switched off and
    /// on and `auftrag` runs once more. Without a confirmed restart every access fails and touches no buffer.
    pub(super) fn sicher<T>(&mut self, mut auftrag: impl FnMut(&mut Nvme) -> core::result::Result<T, Ende>) -> Result<T> {
        if self.steuerung.loescht {
            return Err("NVMe: the drive erases itself".into());
        }
        if self.steuerung.haengt {
            self.neustart("still without answer")?;
        }
        match auftrag(self) {
            Err(Ende::Still(what)) => {
                self.steuerung.haengt = true;
                self.neustart(what)?;
                let again = auftrag(self);
                self.steuerung.haengt = matches!(again, Err(Ende::Still(_)));
                Ok(again?)
            }
            other => Ok(other?),
        }
    }

    /// Controller off and on, queues empty and known to it again; at most three times in ten minutes.
    fn neustart(&mut self, why: &str) -> Result<()> {
        if !self.steuerung.versuche.noch_einmal(crate::arch::uptime_ms()) {
            return Err("NVMe: the drive does not answer".into());
        }
        let bar = self.steuerung.bar;
        crate::kprintln!("[nvme] {}: {why} (status {:#x}), controller restarted", self.name, r32(bar + CSTS));
        if !aus(bar) {
            return Err("NVMe: controller does not switch off".into());
        }
        self.admin.leeren();
        self.io.leeren();
        an(bar, &self.admin)?;
        ea_schlangen(&mut self.admin, &self.io)?;
        self.steuerung.haengt = false;
        crate::kprintln!("[nvme] {}: works again", self.name);
        Ok(())
    }
}
