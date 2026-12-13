//! What one open of the NPU node owns: a job context, buffers with their NPU addresses, and the
//! jobs that have not finished. Closing the file ends all of it.

use super::{
    bo, put32, put64, u32_at, u64_at, Engine, Errno, User, JOB_ABORTED, JOB_TIMEOUT_NS,
    MAX_JOB_BUFFERS, PRIORITY_MAX,
};
use crate::ctx::Kind;
use crate::mem::PAGE;
use alloc::collections::BTreeMap;
use alloc::vec::Vec;

/// One buffer.
struct Bo<T> {
    mem: T,
    va: u64,
    pages: u64,
    flags: u32,
    kind: Kind,
    /// Unfinished jobs that name the buffer.
    busy: u32,
    /// Status of the last job this buffer was the command buffer of.
    status: u32,
    /// A job runs with this buffer as its command buffer.
    running: bool,
    /// The program gave the handle up; the buffer goes when its jobs are done.
    closed: bool,
}

/// One unfinished job.
struct Job {
    id: u32,
    generation: u64,
    since_ns: u64,
    handles: Vec<u32>,
}

/// The state of one open file.
pub struct File<T> {
    ssid: Option<u32>,
    bos: BTreeMap<u32, Bo<T>>,
    next: u32,
    jobs: Vec<Job>,
    /// Priority the program asked for its context.
    pub priority: u32,
}

impl<T> Default for File<T> {
    fn default() -> Self {
        File {
            ssid: None,
            bos: BTreeMap::new(),
            next: 0,
            jobs: Vec::new(),
            priority: 0,
        }
    }
}

fn kind_of(flags: u32) -> Kind {
    if flags & bo::SHAVE_MEM != 0 {
        Kind::Shave
    } else if flags & bo::DMA_MEM != 0 {
        Kind::Dma
    } else {
        Kind::User
    }
}

impl<T: Clone> File<T> {
    /// The file's job context, opened on first use.
    pub fn context(&mut self, eng: &mut impl Engine<T>) -> Result<u32, Errno> {
        if let Some(s) = self.ssid {
            return Ok(s);
        }
        let s = eng.open()?;
        self.ssid = Some(s);
        Ok(s)
    }

    /// Unfinished jobs.
    pub fn pending(&self) -> usize {
        self.jobs.len()
    }

    /// Number of buffers (also those waiting for their jobs).
    pub fn buffers(&self) -> usize {
        self.bos.len()
    }

    fn drop_bo(&mut self, eng: &mut impl Engine<T>, handle: u32) {
        if let (Some(b), Some(ssid)) = (self.bos.remove(&handle), self.ssid) {
            eng.unmap(ssid, b.kind, b.va, b.pages);
        }
    }

    fn finish(&mut self, eng: &mut impl Engine<T>, job: Job, status: u32) {
        for (i, h) in job.handles.iter().enumerate() {
            let Some(b) = self.bos.get_mut(h) else {
                continue;
            };
            b.busy = b.busy.saturating_sub(1);
            if i == 0 {
                (b.status, b.running) = (status, false);
            }
            if b.closed && b.busy == 0 {
                self.drop_bo(eng, *h);
            }
        }
    }

    /// Takes the completions of this file's jobs; a job that hangs resets the NPU.
    pub fn collect(&mut self, eng: &mut impl Engine<T>) {
        if self.jobs.is_empty() {
            return;
        }
        let now = eng.now_ns();
        if self
            .jobs
            .iter()
            .any(|j| now.saturating_sub(j.since_ns) > JOB_TIMEOUT_NS)
        {
            eng.reset();
        }
        let generation = eng.generation();
        let mut i = 0;
        while i < self.jobs.len() {
            let status = match self.jobs[i].generation == generation {
                true => eng.done(self.jobs[i].id),
                false => Some(JOB_ABORTED),
            };
            match status {
                Some(s) => {
                    let job = self.jobs.remove(i);
                    self.finish(eng, job, s);
                }
                None => i += 1,
            }
        }
    }

    /// `BO_CREATE`: size, flags → handle, NPU address.
    pub fn bo_create(&mut self, eng: &mut impl Engine<T>, arg: &mut [u8]) -> Result<(), Errno> {
        let (size, flags) = (u64_at(arg, 0), u32_at(arg, 8));
        let cache = flags & bo::CACHE_MASK;
        if size == 0 || size > 1 << 40 || flags & !bo::ALL != 0 || (cache != 0 && cache != bo::WC) {
            return Err(Errno::Inval);
        }
        let ssid = self.context(eng)?;
        let pages = size.div_ceil(PAGE);
        let (mem, frames) = eng.alloc(pages, cache == bo::WC).ok_or(Errno::NoMem)?;
        if frames.len() as u64 != pages {
            return Err(Errno::NoMem);
        }
        let kind = kind_of(flags);
        // every buffer of a program is mapped so that the NPU looks into the processor's caches,
        // also a write-combining one: without it the NPU read stale data under KVM (assumed: the
        // hypervisor maps such memory cached), and the program never flushes
        let va = eng.map(ssid, kind, &frames, flags & bo::READ_ONLY != 0, true)?;
        self.next = self.next.checked_add(1).ok_or(Errno::NoMem)?;
        let b = Bo {
            mem,
            va,
            pages,
            flags,
            kind,
            busy: 0,
            status: 0,
            running: false,
            closed: false,
        };
        self.bos.insert(self.next, b);
        put32(arg, 12, self.next);
        put64(arg, 16, va);
        Ok(())
    }

    fn live(&mut self, handle: u32) -> Result<&mut Bo<T>, Errno> {
        self.bos
            .get_mut(&handle)
            .filter(|b| !b.closed)
            .ok_or(Errno::NoEnt)
    }

    /// `BO_INFO`: handle → flags, NPU address, mmap offset, size.
    pub fn bo_info(&mut self, arg: &mut [u8]) -> Result<(), Errno> {
        let handle = u32_at(arg, 0);
        let b = self.live(handle)?;
        let (flags, va, size) = (b.flags, b.va, b.pages * PAGE);
        put32(arg, 4, flags);
        put64(arg, 8, va);
        put64(arg, 16, (handle as u64) << 32);
        put64(arg, 24, size);
        Ok(())
    }

    /// `GEM_CLOSE`: the handle goes at once, the buffer when no job needs it any more.
    pub fn bo_close(&mut self, eng: &mut impl Engine<T>, handle: u32) -> Result<(), Errno> {
        let b = self.live(handle).map_err(|_| Errno::Inval)?;
        b.closed = true;
        if b.busy == 0 {
            self.drop_bo(eng, handle);
        }
        Ok(())
    }

    /// `SUBMIT`: a list of buffer handles (the first holds the commands), engine, priority.
    pub fn submit(
        &mut self,
        eng: &mut impl Engine<T>,
        arg: &mut [u8],
        user: &mut impl User,
    ) -> Result<(), Errno> {
        let (ptr, count, engine) = (u64_at(arg, 0), u32_at(arg, 8), u32_at(arg, 12));
        let (offset, priority) = (u32_at(arg, 20) as u64, u32_at(arg, 24));
        if count == 0
            || count > MAX_JOB_BUFFERS
            || engine != 0
            || priority > PRIORITY_MAX
            || offset % 8 != 0
        {
            return Err(Errno::Inval);
        }
        let raw = user.read(ptr, count as usize * 4).ok_or(Errno::Fault)?;
        let handles: Vec<u32> = raw.chunks_exact(4).map(|c| u32_at(c, 0)).collect();
        for h in &handles {
            self.live(*h).map_err(|_| Errno::NoEnt)?;
        }
        let cmd = self.live(handles[0])?;
        if offset >= cmd.pages * PAGE {
            return Err(Errno::Inval);
        }
        if cmd.running {
            return Err(Errno::Busy);
        }
        let at = cmd.va + offset;
        let ssid = self.ssid.ok_or(Errno::Inval)?;
        let id = eng.submit(ssid, at)?;
        for (i, h) in handles.iter().enumerate() {
            if let Some(b) = self.bos.get_mut(h) {
                b.busy += 1;
                b.running |= i == 0;
            }
        }
        self.jobs.push(Job {
            id,
            generation: eng.generation(),
            since_ns: eng.now_ns(),
            handles,
        });
        Ok(())
    }

    /// `BO_WAIT`: handle, absolute time limit → status of the buffer's job. `Again` while the
    /// job runs and the limit is not reached.
    pub fn bo_wait(&mut self, eng: &mut impl Engine<T>, arg: &mut [u8]) -> Result<(), Errno> {
        let (handle, limit) = (u32_at(arg, 0), u64_at(arg, 8) as i64);
        let now = eng.now_ns();
        let b = self.live(handle).map_err(|_| Errno::Inval)?;
        if b.running {
            return Err(if limit <= 0 || now >= limit as u64 {
                Errno::Time
            } else {
                Errno::Again
            });
        }
        let status = b.status;
        put32(arg, 16, status);
        Ok(())
    }

    /// The buffer a program maps at `offset` (from `BO_INFO`): its memory and size in bytes.
    pub fn buffer_at(&self, offset: u64) -> Option<(&T, u64)> {
        let handle = u32::try_from(offset >> 32).ok()?;
        let b = self
            .bos
            .get(&handle)
            .filter(|b| !b.closed && offset & 0xffff_ffff == 0)?;
        (b.flags & bo::MAPPABLE != 0).then_some((&b.mem, b.pages * PAGE))
    }

    /// The last descriptor is gone: the context ends, then the buffers.
    pub fn close(&mut self, eng: &mut impl Engine<T>) {
        if let Some(ssid) = self.ssid.take() {
            eng.close(ssid);
        }
        self.jobs.clear();
        self.bos.clear();
    }
}
