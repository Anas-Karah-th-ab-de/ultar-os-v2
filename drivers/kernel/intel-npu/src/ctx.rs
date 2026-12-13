//! Job contexts: each program that opens the NPU (and the kernel's own test) gets an address
//! space of its own inside the NPU – a page table under a substream id, address ranges for its
//! buffers, and a job queue with a doorbell. The firmware runs a context's jobs with that
//! context's translations only, so one program cannot reach another's buffers.
//! (`ivpu_mmu_context.c`, `ivpu_job.c` of the Linux driver as description.)

use crate::device::{note_job_done, Device, JSM_TIMEOUT_US};
use crate::hw::{Hw, Reg};
use crate::ipc::{self, jsm, Msg};
use crate::job::{CmdBuf, JobQueue};
use crate::layout::Buffer;
use crate::mem::{Mem, PAGE};
use crate::mmu::{Event, PageTable, PTE_MAPPED, PTE_RO};
use crate::regs::*;
use crate::space::Space;
use crate::{Error, Result};
use alloc::vec::Vec;

/// First substream id of a job context (0 and 1 are the firmware's).
pub const FIRST_SSID: u32 = 2;
/// Last substream id of a job context.
pub const LAST_SSID: u32 = 63;
/// Entry bit: the NPU's access looks into the processor's caches (a buffer a program maps
/// cached needs no flushing).
pub const PTE_LLC_COHERENT: u64 = 1 << 2;

/// Which address range a buffer lives in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Ordinary buffers (commands, models, data below 4 GiB).
    User,
    /// Memory of the SHAVE processors.
    Shave,
    /// Buffers of the DMA engines.
    Dma,
}

/// One job context.
pub(crate) struct UserCtx {
    pub(crate) ssid: u32,
    table: PageTable,
    user: Space,
    shave: Space,
    dma: Space,
    queue: Option<JobQueue>,
    qbuf: Option<Buffer>,
    /// Kernel-owned buffers in this context (the self-test's).
    own: Vec<Buffer>,
    /// Mappings were added since the NPU's translations were last invalidated.
    dirty: bool,
}

impl UserCtx {
    fn space(&mut self, kind: Kind) -> &mut Space {
        match kind {
            Kind::User => &mut self.user,
            Kind::Shave => &mut self.shave,
            Kind::Dma => &mut self.dma,
        }
    }

    /// Gives the context's own pages back (not the queue buffer: that goes to the pool).
    pub(crate) fn free(self, mem: &mut impl Mem) {
        for b in self.own.iter().chain(&self.qbuf) {
            mem.free(b.phys, b.pages as usize);
        }
        self.table.free(mem);
    }
}

fn doorbell(ssid: u32) -> u32 {
    ssid - 1
}

impl Device {
    fn user(&mut self, ssid: u32) -> Result<&mut UserCtx> {
        self.users
            .iter_mut()
            .find(|u| u.ssid == ssid)
            .ok_or(Error::Invalid("no such job context"))
    }

    /// Job queues are gone with the firmware (before a boot, after a stop).
    pub(crate) fn forget_queues(&mut self) {
        for u in &mut self.users {
            u.queue = None;
            u.dirty = true;
        }
        self.outstanding = 0;
    }

    /// Whether the firmware runs.
    pub fn powered(&self) -> bool {
        self.powered
    }

    /// Number of job contexts.
    pub fn contexts(&self) -> usize {
        self.users.len()
    }

    /// A new job context; its substream id.
    pub fn context_open(&mut self, hw: &mut impl Hw, mem: &mut impl Mem) -> Result<u32> {
        let ssid = (FIRST_SSID..=LAST_SSID)
            .find(|s| self.users.iter().all(|u| u.ssid != *s))
            .ok_or(Error::Invalid("all job contexts in use"))?;
        let table = PageTable::new(mem)?;
        self.mmu.set_context(mem, ssid, table.pgd)?;
        if self.powered {
            self.mmu.invalidate_all(hw, mem)?;
        }
        let m = &self.model;
        self.users.push(UserCtx {
            ssid,
            table,
            user: Space::new(m.user),
            shave: Space::new(m.shave),
            dma: Space::new(m.dma),
            queue: None,
            qbuf: None,
            own: Vec::new(),
            dirty: true,
        });
        Ok(ssid)
    }

    /// Ends context `ssid`: the firmware drops its jobs and queue, its translations go, its
    /// pages come back. The caller frees the buffers it mapped afterwards.
    pub fn context_close(&mut self, hw: &mut impl Hw, mem: &mut impl Mem, ssid: u32) {
        let Some(i) = self.users.iter().position(|u| u.ssid == ssid) else {
            return;
        };
        let mut u = self.users.remove(i);
        if self.powered {
            if u.queue.is_some() {
                let mut req = Msg::new(jsm::UNREGISTER_DB);
                req.put32(0, doorbell(ssid));
                let _ = self.request(hw, mem, ipc::CHAN_ASYNC, &req, jsm::UNREGISTER_DB_DONE);
            }
            let mut req = Msg::new(jsm::SSID_RELEASE);
            req.put32(0, ssid);
            let _ = self.request(hw, mem, ipc::CHAN_ASYNC, &req, jsm::SSID_RELEASE_DONE);
        }
        let _ = self.mmu.set_context(mem, ssid, 0);
        if self.powered {
            let _ = self.mmu.invalidate_all(hw, mem);
        }
        if let Some(q) = u.qbuf.take() {
            self.queue_pool.push(q);
        }
        // completions nobody will ask for any more
        self.done.retain(|d| d.doorbell != doorbell(ssid));
        u.free(mem);
    }

    /// Maps the pages `frames` (physical addresses) into context `ssid`; their NPU address.
    /// `coherent`: the NPU looks into the processor's caches for them.
    pub fn map(
        &mut self,
        mem: &mut impl Mem,
        ssid: u32,
        kind: Kind,
        frames: &[u64],
        read_only: bool,
        coherent: bool,
    ) -> Result<u64> {
        let u = self.user(ssid)?;
        let pages = frames.len() as u64;
        let va = u.space(kind).take(pages)?;
        let flags = PTE_MAPPED
            | if read_only { PTE_RO } else { 0 }
            | if coherent { PTE_LLC_COHERENT } else { 0 };
        for (i, f) in frames.iter().enumerate() {
            if let Err(e) = u.table.map(mem, va + i as u64 * PAGE, *f, flags) {
                for j in 0..i as u64 {
                    u.table.unmap(mem, va + j * PAGE);
                }
                u.space(kind).give(va, pages);
                return Err(e);
            }
        }
        u.dirty = true;
        Ok(va)
    }

    /// Removes a mapping of [`Device::map`]; afterwards the NPU cannot reach the pages.
    pub fn unmap(
        &mut self,
        hw: &mut impl Hw,
        mem: &mut impl Mem,
        ssid: u32,
        kind: Kind,
        va: u64,
        pages: u64,
    ) -> Result<()> {
        let powered = self.powered;
        let u = self.user(ssid)?;
        for i in 0..pages {
            u.table.unmap(mem, va + i * PAGE);
        }
        u.space(kind).give(va, pages);
        match powered {
            true => self.mmu.invalidate_context(hw, mem, ssid),
            false => Ok(()),
        }
    }

    /// A zeroed, kernel-owned buffer of `pages` contiguous pages in context `ssid`.
    pub fn buffer(
        &mut self,
        mem: &mut impl Mem,
        ssid: u32,
        kind: Kind,
        pages: u64,
    ) -> Result<Buffer> {
        let phys = mem.alloc(pages as usize).ok_or(Error::NoMemory)?;
        let frames: Vec<u64> = (0..pages).map(|i| phys + i * PAGE).collect();
        let va = match self.map(mem, ssid, kind, &frames, false, false) {
            Ok(va) => va,
            Err(e) => {
                mem.free(phys, pages as usize);
                return Err(e);
            }
        };
        let b = Buffer { va, phys, pages };
        self.user(ssid)?.own.push(b);
        Ok(b)
    }

    /// The context's job queue, registered with the firmware on first use after a boot.
    fn queue(&mut self, hw: &mut impl Hw, mem: &mut impl Mem, ssid: u32) -> Result<()> {
        if self.user(ssid)?.queue.is_some() {
            return Ok(());
        }
        // the queue lies in the firmware's own (global) context - the firmware reads it there;
        // the context named in the request is the one the queued jobs run in
        let buf = match self.user(ssid)?.qbuf {
            Some(b) => b,
            None => match self.queue_pool.pop() {
                Some(b) => b,
                None => {
                    let c = &mut self.ctx;
                    c.global_region.buffer(mem, &mut c.global, 1)?
                }
            },
        };
        mem.zero(buf.phys, buf.size());
        self.user(ssid)?.qbuf = Some(buf);
        self.mmu
            .invalidate_context(hw, mem, crate::mmu::SSID_GLOBAL)?;
        let mut req = Msg::new(jsm::REGISTER_DB);
        req.put32(0, doorbell(ssid))
            .put64(8, buf.va)
            .put32(16, buf.size() as u32)
            .put32(20, ssid);
        self.request(hw, mem, ipc::CHAN_ASYNC, &req, jsm::REGISTER_DB_DONE)?;
        self.user(ssid)?.queue = Some(JobQueue::new(buf)?);
        Ok(())
    }

    /// Queues the command buffer at NPU address `cmd` of context `ssid` and rings the doorbell.
    /// Returns the job id.
    pub fn submit_at(
        &mut self,
        hw: &mut impl Hw,
        mem: &mut impl Mem,
        ssid: u32,
        cmd: u64,
    ) -> Result<u32> {
        if !self.powered {
            return Err(Error::Invalid("the NPU is not running"));
        }
        self.queue(hw, mem, ssid)?;
        if core::mem::take(&mut self.user(ssid)?.dirty) {
            self.mmu.invalidate_context(hw, mem, ssid)?;
        }
        self.next_job = self.next_job.wrapping_add(1).max(1);
        let id = self.next_job;
        let q = self
            .user(ssid)?
            .queue
            .as_mut()
            .ok_or(Error::Invalid("no job queue"))?;
        q.push(mem, cmd, id)?;
        self.outstanding += 1;
        hw.write(
            Reg(
                DOORBELL_0.0,
                DOORBELL_0.1 + doorbell(ssid) * DOORBELL_STRIDE,
            ),
            DOORBELL_SET,
        );
        Ok(id)
    }

    /// Writes `cmds` into `buf` (a kernel-owned buffer of context `ssid`) and submits it.
    pub fn submit(
        &mut self,
        hw: &mut impl Hw,
        mem: &mut impl Mem,
        ssid: u32,
        buf: Buffer,
        cmds: &mut CmdBuf,
    ) -> Result<u32> {
        let bytes = cmds.finish(buf.va);
        if bytes.len() as u64 + 64 > buf.size() {
            return Err(Error::Invalid("command buffer larger than its buffer"));
        }
        mem.write(buf.phys, bytes);
        self.submit_at(hw, mem, ssid, buf.va)
    }

    /// Takes what the firmware sent since the last look (job completions are kept for
    /// [`Device::take_done`]).
    pub fn poll(&mut self, hw: &mut impl Hw, mem: &mut impl Mem) -> Result<()> {
        if !self.powered {
            return Ok(());
        }
        for m in self.ipc.receive(hw, mem)? {
            note_job_done(&mut self.done, &mut self.outstanding, &m);
        }
        Ok(())
    }

    /// The status of job `id` if it finished (taken out of the list).
    pub fn take_done(&mut self, id: u32) -> Option<u32> {
        let i = self.done.iter().position(|d| d.id == id)?;
        Some(self.done.remove(i).status)
    }

    /// Jobs queued whose completion has not arrived (as of the last [`Device::poll`]).
    pub fn outstanding(&self) -> u32 {
        self.outstanding
    }

    /// Faults the NPU's MMU reported since the last call.
    pub fn faults(&mut self, hw: &mut impl Hw, mem: &mut impl Mem) -> Vec<Event> {
        match self.powered {
            true => self.mmu.events(hw, mem),
            false => Vec::new(),
        }
    }

    /// How long a request to the firmware may take (for callers that budget their own waits).
    pub const REQUEST_TIMEOUT_US: u64 = JSM_TIMEOUT_US;
}
