//! The Lima interface on top of the vendor driver: buffer objects, contexts, job submission
//! with ordering between jobs, waits and sync objects. The vendor side is behind [`Backend`],
//! so the whole state machine is tested without the chip (`tests` below).

use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

use crate::vaspace::{page_align, VaSpace};
use crate::{lima, translate, uk};

pub type Errno = i32;

/// `ULTAR_MALI_TRACE=1`: jobs, their fences, chip events and waits to standard error.
pub fn tracing() -> bool {
    static T: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *T.get_or_init(|| std::env::var_os("ULTAR_MALI_TRACE").is_some())
}

/// What the emulation needs from the vendor kernel driver of one session.
pub trait Backend: Send + Sync + 'static {
    fn pp_cores(&self) -> u32;
    fn core_versions(&self) -> (u32, u32) {
        (0, 0)
    }
    fn alloc(&self, va: u32, size: u32) -> Result<(), Errno>;
    fn free(&self, va: u32) -> Result<(), Errno>;
    fn bind_dma_buf(&self, va: u32, size: u32, fd: i32) -> Result<(), Errno>;
    /// A new dma-buf of `size` bytes from the system allocator (ION on the RK3128).
    fn new_dma_buf(&self, _size: u32) -> Result<i32, Errno> {
        Err(libc::ENOSYS)
    }
    /// An identity of the buffer behind `fd` that is the same for every descriptor of it;
    /// holds a reference until [`Backend::forget_buffer`].
    fn buffer_id(&self, _fd: i32) -> Option<u64> {
        None
    }
    fn forget_buffer(&self, _id: u64) {}
    /// The size of a dma-buf.
    #[allow(clippy::useless_conversion)] // off_t is 32 bits on ARMv7
    fn dma_buf_size(&self, fd: i32) -> Result<u32, Errno> {
        // SAFETY: lseek on a caller's descriptor.
        let end = unsafe { libc::lseek(fd, 0, libc::SEEK_END) };
        // SAFETY: as above.
        unsafe { libc::lseek(fd, 0, libc::SEEK_SET) };
        if end <= 0 || i64::from(end) > i64::from(u32::MAX) {
            return Err(if end < 0 { errno() } else { libc::EINVAL });
        }
        Ok(end as u32)
    }
    fn unbind(&self, va: u32) -> Result<(), Errno>;
    /// Starts the job; returns the point the job got on the GP timeline.
    fn start_gp(&self, job: uk::GpStartJob) -> Result<u32, Errno>;
    /// Starts the job; returns the point the job got on the PP timeline.
    fn start_pp(&self, job: uk::PpStartJob) -> Result<u32, Errno>;
    /// Blocks until the session's next event.
    fn wait_notification(&self) -> Result<uk::WaitForNotification, Errno>;
    fn gp_abort(&self, cookie: u32) -> Result<(), Errno>;
    /// Lets a stalled vertex job go on with a new heap `start..end`.
    fn gp_resume(&self, cookie: u32, _start: u32, _end: u32) -> Result<(), Errno> {
        self.gp_abort(cookie)
    }
    /// Wakes `wait_notification` with `APPLICATION_QUIT` (closing).
    fn wake(&self) -> Result<(), Errno>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct JobRef {
    id: u64,
    timeline: usize,
    point: u32,
}

#[derive(Debug)]
struct Bo {
    va: u32,
    size: u32,
    /// The buffer as dma-buf (made by us or imported).
    dma_buf: Option<DmaBuf>,
    writer: Option<JobRef>,
    readers: Vec<JobRef>,
}

#[derive(Debug)]
struct DmaBuf {
    /// Our own descriptor of it.
    fd: i32,
    /// The backend's identity of an imported buffer (see `Backend::buffer_id`).
    id: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SyncState {
    Empty,
    Signaled,
    Job(JobRef),
}

#[derive(Default)]
struct State {
    vas: VaSpace,
    next_handle: u32,
    bos: HashMap<u32, Bo>,
    imported: HashMap<u64, u32>,
    next_ctx: u32,
    next_job: u64,
    pending: HashMap<u64, JobRef>,
    failed_jobs: u64,
    /// Status word of the last job that did not end well (`_mali_uk_job_status`).
    last_failure: u32,
    syncs: HashMap<u32, SyncState>,
    next_sync: u32,
    /// The notification thread ended (closing or the session broke).
    dead: bool,
    /// Running vertex jobs: their tile heap (start address) and how often they ran out of it.
    gp_heap: HashMap<u64, (u32, usize)>,
    /// Extra heap pieces per tile heap (start address), handed out in order when a job of that
    /// heap stalls. A later job of the same heap starts only after the fragment jobs that read
    /// the earlier one (buffer order), so the pieces are free again by then.
    heap_more: HashMap<u32, Vec<u32>>,
}

/// One extra piece of tile heap, and at most this many per heap (with Mesa's 1 MiB heap: 16 MiB,
/// what Mesa itself reserves for a growing heap).
const HEAP_PIECE: u32 = 1 << 20;
const HEAP_PIECES: usize = 15;

impl State {
    fn is_pending(&self, j: &JobRef) -> bool {
        self.pending.contains_key(&j.id)
    }
}

pub struct Emulator<B: Backend> {
    backend: Arc<B>,
    state: Arc<(Mutex<State>, Condvar)>,
    notifier: Mutex<Option<std::thread::JoinHandle<()>>>,
}

fn lock(m: &Mutex<State>) -> MutexGuard<'_, State> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

/// Monotonic clock in nanoseconds (the clock of DRM's absolute timeouts).
#[allow(clippy::useless_conversion)] // time_t is 32 bits on ARMv7
pub fn now_ns() -> i64 {
    let mut ts = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: valid out pointer.
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut ts) };
    i64::from(ts.tv_sec) * 1_000_000_000 + i64::from(ts.tv_nsec)
}

impl<B: Backend> Emulator<B> {
    pub fn new(backend: B) -> Self {
        let backend = Arc::new(backend);
        let state = Arc::new((
            Mutex::new(State {
                next_handle: 1,
                next_ctx: 1,
                next_job: 1,
                next_sync: 1,
                ..Default::default()
            }),
            Condvar::new(),
        ));
        let (b, s) = (backend.clone(), state.clone());
        let notifier = std::thread::Builder::new()
            .name("ultar-mali-events".into())
            .spawn(move || notify_loop(&*b, &s))
            .ok();
        Self {
            backend,
            state,
            notifier: Mutex::new(notifier),
        }
    }

    pub fn backend(&self) -> &B {
        &self.backend
    }

    fn st(&self) -> MutexGuard<'_, State> {
        lock(&self.state.0)
    }

    // ---- parameters and contexts ----

    pub fn get_param(&self, param: u32) -> Result<u64, Errno> {
        let (gp, pp) = self.backend.core_versions();
        match param {
            lima::PARAM_GPU_ID => Ok(lima::GPU_ID_MALI400),
            lima::PARAM_NUM_PP => Ok(u64::from(self.backend.pp_cores())),
            lima::PARAM_GP_VERSION => Ok(u64::from(gp)),
            lima::PARAM_PP_VERSION => Ok(u64::from(pp)),
            _ => Err(libc::EINVAL),
        }
    }

    pub fn ctx_create(&self) -> u32 {
        let mut s = self.st();
        let id = s.next_ctx;
        s.next_ctx += 1;
        id
    }

    // ---- buffer objects ----

    /// A new buffer. Preferably a dma-buf of the system allocator bound into the chip's address
    /// space: such a buffer can be shared (scanout, other processes) and mapped by the CPU
    /// through its own descriptor. Without one, the vendor allocator's private memory.
    pub fn gem_create(&self, size: u32, _flags: u32) -> Result<u32, Errno> {
        let size = page_align(size).filter(|s| *s > 0).ok_or(libc::EINVAL)?;
        let mut s = self.st();
        let va = s.vas.alloc(size).ok_or(libc::ENOMEM)?;
        let dma_buf = match self.backend.new_dma_buf(size) {
            Ok(fd) => match self.backend.bind_dma_buf(va, size, fd) {
                Ok(()) => Some(DmaBuf { fd, id: None }),
                Err(e) => {
                    // SAFETY: our own new descriptor.
                    unsafe { libc::close(fd) };
                    s.vas.release(va, size);
                    return Err(e);
                }
            },
            Err(_) => {
                if let Err(e) = self.backend.alloc(va, size) {
                    s.vas.release(va, size);
                    return Err(e);
                }
                None
            }
        };
        Ok(insert_bo(
            &mut s,
            Bo {
                va,
                size,
                dma_buf,
                writer: None,
                readers: Vec::new(),
            },
        ))
    }

    /// GPU address and CPU map offset. The offset is the address: the vendor driver maps its
    /// own allocations at it, and the interposer sends maps of dma-buf buffers to their
    /// descriptor ([`Self::map_target`]).
    pub fn gem_info(&self, handle: u32) -> Result<(u32, u64), Errno> {
        let s = self.st();
        let bo = s.bos.get(&handle).ok_or(libc::ENOENT)?;
        Ok((bo.va, u64::from(bo.va)))
    }

    /// For a CPU map at `offset`: the dma-buf descriptor of the buffer there, if it has one.
    pub fn map_target(&self, offset: u64) -> Option<(i32, u32)> {
        let s = self.st();
        s.bos
            .values()
            .find(|b| u64::from(b.va) == offset)
            .and_then(|b| b.dma_buf.as_ref().map(|d| (d.fd, b.size)))
    }

    pub fn gem_close(&self, handle: u32) -> Result<(), Errno> {
        // The chip may still use it: wait for its jobs first (Mesa keeps busy buffers in its
        // cache, so this rarely waits).
        self.wait_bo(handle, true, i64::MAX)?;
        let mut s = self.st();
        let bo = s.bos.remove(&handle).ok_or(libc::ENOENT)?;
        for va in s.heap_more.remove(&bo.va).unwrap_or_default() {
            let _ = self.backend.free(va);
            s.vas.release(va, HEAP_PIECE);
        }
        let r = match bo.dma_buf {
            Some(d) => {
                if let Some(id) = d.id {
                    s.imported.remove(&id);
                    self.backend.forget_buffer(id);
                }
                // SAFETY: our own descriptor.
                unsafe { libc::close(d.fd) };
                self.backend.unbind(bo.va)
            }
            None => self.backend.free(bo.va),
        };
        s.vas.release(bo.va, bo.size);
        r
    }

    /// Imports a dma-buf (video frame, scanout buffer). The same buffer imported twice gets the
    /// same handle, as DRM does, where the backend can tell buffers apart (the 3.10 kernel gives
    /// every dma-buf the same inode, so the inode cannot).
    pub fn prime_fd_to_handle(&self, fd: i32) -> Result<u32, Errno> {
        let size = self.backend.dma_buf_size(fd)?;
        let id = self.backend.buffer_id(fd);
        let mut s = self.st();
        if let Some(h) = id.and_then(|id| s.imported.get(&id).copied()) {
            if let Some(id) = id {
                self.backend.forget_buffer(id);
            }
            return Ok(h);
        }
        let size = page_align(size).ok_or(libc::EINVAL)?;
        let va = s.vas.alloc(size).ok_or(libc::ENOMEM)?;
        if let Err(e) = self.backend.bind_dma_buf(va, size, fd) {
            s.vas.release(va, size);
            return Err(e);
        }
        // SAFETY: our own duplicate, so the buffer outlives the caller's descriptor.
        let own = unsafe { libc::fcntl(fd, libc::F_DUPFD_CLOEXEC, 3) };
        let h = insert_bo(
            &mut s,
            Bo {
                va,
                size,
                dma_buf: Some(DmaBuf { fd: own, id }),
                writer: None,
                readers: Vec::new(),
            },
        );
        if let Some(id) = id {
            s.imported.insert(id, h);
        }
        Ok(h)
    }

    /// Exports a buffer as dma-buf: every buffer that is one (all of them when the system
    /// allocator is there); private vendor memory cannot be shared (ENOSYS).
    pub fn prime_handle_to_fd(&self, handle: u32) -> Result<i32, Errno> {
        let s = self.st();
        let bo = s.bos.get(&handle).ok_or(libc::ENOENT)?;
        match &bo.dma_buf {
            // SAFETY: duplicating our own descriptor.
            Some(d) => match unsafe { libc::fcntl(d.fd, libc::F_DUPFD_CLOEXEC, 3) } {
                -1 => Err(errno()),
                n => Ok(n),
            },
            None => Err(libc::ENOSYS),
        }
    }

    // ---- jobs ----

    /// `DRM_IOCTL_LIMA_GEM_SUBMIT`, with the buffers and frame already copied in.
    pub fn submit(
        &self,
        pipe: u32,
        bos: &[lima::SubmitBo],
        frame: &[u8],
        in_sync: [u32; 2],
        out_sync: u32,
    ) -> Result<(), Errno> {
        let mut s = self.st();
        if s.dead {
            return Err(libc::EIO);
        }
        for b in bos {
            if !s.bos.contains_key(&b.handle) {
                return Err(libc::ENOENT);
            }
        }
        // The fence: the newest pending point per timeline among what this job must follow.
        let mut fence = uk::Fence::NONE;
        let mut follow = |j: &JobRef| {
            let p = &mut fence.points[j.timeline];
            if *p == uk::NO_POINT || j.point.wrapping_sub(*p) as i32 > 0 {
                *p = j.point;
            }
        };
        for b in bos {
            let bo = &s.bos[&b.handle];
            if let Some(w) = bo.writer.filter(|w| s.is_pending(w)) {
                follow(&w);
            }
            if b.flags & lima::SUBMIT_BO_WRITE != 0 {
                for r in bo.readers.iter().filter(|r| s.is_pending(r)) {
                    follow(r);
                }
            }
        }
        for h in in_sync.into_iter().filter(|h| *h != 0) {
            match s.syncs.get(&h) {
                Some(SyncState::Job(j)) if s.is_pending(j) => follow(j),
                Some(_) => {}
                None => return Err(libc::ENOENT),
            }
        }
        let id = s.next_job;
        let (timeline, point) = match pipe {
            lima::PIPE_GP => {
                let f: lima::GpFrame = read_frame(frame)?;
                (
                    uk::TIMELINE_GP,
                    self.backend.start_gp(translate::gp_job(&f, id, fence))?,
                )
            }
            lima::PIPE_PP => {
                let f: lima::M400PpFrame = read_frame(frame)?;
                let job = translate::pp_job(&f, self.backend.pp_cores(), id, fence)?;
                (uk::TIMELINE_PP, self.backend.start_pp(job)?)
            }
            _ => return Err(libc::EINVAL),
        };
        if pipe == lima::PIPE_GP {
            let f: lima::GpFrame = read_frame(frame)?;
            s.gp_heap.insert(id, (f.frame[GP_TILE_HEAP_START], 0));
        }
        s.next_job += 1;
        let j = JobRef {
            id,
            timeline,
            point,
        };
        s.pending.insert(id, j);
        for b in bos {
            let pending: Vec<JobRef> = {
                let bo = &s.bos[&b.handle];
                bo.readers
                    .iter()
                    .copied()
                    .filter(|r| s.is_pending(r))
                    .collect()
            };
            let bo = s.bos.get_mut(&b.handle).expect("checked above");
            if b.flags & lima::SUBMIT_BO_WRITE != 0 {
                bo.writer = Some(j);
                bo.readers.clear();
            } else {
                bo.readers = pending;
                bo.readers.push(j);
            }
        }
        if out_sync != 0 {
            *s.syncs.get_mut(&out_sync).ok_or(libc::ENOENT)? = SyncState::Job(j);
        }
        Ok(())
    }

    /// Waits until the jobs that use the buffer are done (`write`: readers too).
    pub fn wait_bo(&self, handle: u32, write: bool, deadline_ns: i64) -> Result<(), Errno> {
        let jobs: Vec<JobRef> = {
            let s = self.st();
            let bo = s.bos.get(&handle).ok_or(libc::ENOENT)?;
            let mut v: Vec<JobRef> = bo.writer.into_iter().collect();
            if write {
                v.extend(bo.readers.iter().copied());
            }
            v
        };
        self.wait_jobs(&jobs, true, deadline_ns).map(|_| ())
    }

    /// Waits for all (or the first of) the jobs; returns the index of the first done one.
    fn wait_jobs(&self, jobs: &[JobRef], all: bool, deadline_ns: i64) -> Result<usize, Errno> {
        let (m, cv) = &*self.state;
        let mut s = lock(m);
        if tracing() && jobs.iter().any(|j| s.is_pending(j)) {
            eprintln!(
                "ultar-hal-mali: waiting for jobs {:?}",
                jobs.iter()
                    .filter(|j| s.is_pending(j))
                    .map(|j| j.id)
                    .collect::<Vec<_>>()
            );
        }
        loop {
            let done: Vec<bool> = jobs.iter().map(|j| !s.is_pending(j)).collect();
            if jobs.is_empty() || (all && done.iter().all(|d| *d)) {
                return Ok(0);
            }
            if !all {
                if let Some(i) = done.iter().position(|d| *d) {
                    return Ok(i);
                }
            }
            if s.dead {
                return Err(libc::EIO);
            }
            let left = deadline_ns.saturating_sub(now_ns());
            if left <= 0 {
                return Err(libc::ETIME);
            }
            let step = Duration::from_nanos(left.min(1_000_000_000) as u64);
            s = cv
                .wait_timeout(s, step)
                .unwrap_or_else(|p| p.into_inner())
                .0;
        }
    }

    // ---- sync objects ----

    pub fn syncobj_create(&self, signaled: bool) -> u32 {
        let mut s = self.st();
        let h = s.next_sync;
        s.next_sync += 1;
        s.syncs.insert(
            h,
            if signaled {
                SyncState::Signaled
            } else {
                SyncState::Empty
            },
        );
        h
    }

    pub fn syncobj_destroy(&self, h: u32) -> Result<(), Errno> {
        self.st().syncs.remove(&h).map(|_| ()).ok_or(libc::ENOENT)
    }

    pub fn syncobj_set(&self, handles: &[u32], signaled: bool) -> Result<(), Errno> {
        let mut s = self.st();
        for h in handles {
            *s.syncs.get_mut(h).ok_or(libc::ENOENT)? = if signaled {
                SyncState::Signaled
            } else {
                SyncState::Empty
            };
        }
        Ok(())
    }

    pub fn syncobj_wait(&self, handles: &[u32], all: bool, deadline_ns: i64) -> Result<u32, Errno> {
        let mut jobs = Vec::new();
        let mut index = Vec::new();
        {
            let s = self.st();
            for (i, h) in handles.iter().enumerate() {
                match s.syncs.get(h).ok_or(libc::ENOENT)? {
                    SyncState::Empty => return Err(libc::EINVAL),
                    SyncState::Signaled => {
                        if !all {
                            return Ok(i as u32);
                        }
                    }
                    SyncState::Job(j) => {
                        jobs.push(*j);
                        index.push(i as u32);
                    }
                }
            }
        }
        let first = self.wait_jobs(&jobs, all, deadline_ns)?;
        Ok(index.get(first).copied().unwrap_or(0))
    }

    /// Imports a sync file into a sync object. The vendor driver has no use for it here, so the
    /// file is waited for at once and the object is signaled.
    pub fn syncobj_import_sync_file(&self, h: u32, fd: i32) -> Result<(), Errno> {
        if fd >= 0 {
            let mut p = libc::pollfd {
                fd,
                events: libc::POLLIN,
                revents: 0,
            };
            // SAFETY: one valid pollfd.
            unsafe { libc::poll(&mut p, 1, 5000) };
        }
        self.syncobj_set(&[h], true)
    }

    /// A sync file for the sync object: waits until its job is done (at most two seconds) and
    /// returns an eventfd that polls readable, as a signalled sync file does.
    pub fn syncobj_export_sync_file(&self, h: u32) -> Result<i32, Errno> {
        match self.syncobj_wait(&[h], true, now_ns() + 2_000_000_000) {
            Ok(_) | Err(libc::EINVAL) => {}
            Err(e) => return Err(e),
        }
        // SAFETY: a new eventfd with the count 1 (readable).
        let fd = unsafe { libc::eventfd(1, libc::EFD_CLOEXEC) };
        if fd < 0 {
            Err(errno())
        } else {
            Ok(fd)
        }
    }

    pub fn failed_jobs(&self) -> u64 {
        self.st().failed_jobs
    }

    /// The status of the last job that failed (0 if none did).
    pub fn last_failure(&self) -> u32 {
        self.st().last_failure
    }
}

impl<B: Backend> Drop for Emulator<B> {
    fn drop(&mut self) {
        let _ = self.backend.wake();
        if let Some(t) = self
            .notifier
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .take()
        {
            let _ = t.join();
        }
    }
}

fn insert_bo(s: &mut State, bo: Bo) -> u32 {
    let h = s.next_handle;
    s.next_handle += 1;
    s.bos.insert(h, bo);
    h
}

fn read_frame<T: Copy + Default>(bytes: &[u8]) -> Result<T, Errno> {
    if bytes.len() != std::mem::size_of::<T>() {
        return Err(libc::EINVAL);
    }
    let mut v = T::default();
    // SAFETY: T is a plain repr(C) integer structure of exactly this size.
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), (&mut v as *mut T).cast::<u8>(), bytes.len())
    };
    Ok(v)
}

pub fn errno() -> Errno {
    std::io::Error::last_os_error()
        .raw_os_error()
        .unwrap_or(libc::EIO)
}

/// Index of `tile_heap_start` in Mesa's vertex frame (`lima_gp_frame_reg`).
const GP_TILE_HEAP_START: usize = 4;

/// The next heap piece for a stalled job of `heap` (its `n`-th stall): an earlier one of the
/// heap, or a new one from the chip's own memory.
fn heap_piece<B: Backend>(b: &B, s: &mut State, heap: u32, n: usize) -> Option<u32> {
    if n >= HEAP_PIECES {
        return None;
    }
    if let Some(va) = s.heap_more.get(&heap).and_then(|v| v.get(n)) {
        return Some(*va);
    }
    let va = s.vas.alloc(HEAP_PIECE)?;
    if b.alloc(va, HEAP_PIECE).is_err() {
        s.vas.release(va, HEAP_PIECE);
        return None;
    }
    s.heap_more.entry(heap).or_default().push(va);
    Some(va)
}

/// The session's event loop: job ends release their waiters; a stalled vertex job (its tile
/// heap ran out) goes on with another piece of heap, or is aborted when there is none.
fn notify_loop<B: Backend>(b: &B, state: &(Mutex<State>, Condvar)) {
    let (m, cv) = state;
    loop {
        let n = match b.wait_notification() {
            Ok(n) => n,
            Err(libc::EINTR) => continue,
            Err(_) => break,
        };
        if tracing() {
            eprintln!(
                "ultar-hal-mali: event {:#x} job {} status {:#x}",
                n.kind,
                n.user_job(),
                n.status()
            );
        }
        match n.kind {
            uk::NOTIFICATION_GP_FINISHED | uk::NOTIFICATION_PP_FINISHED => {
                let mut s = lock(m);
                s.gp_heap.remove(&n.user_job());
                if s.pending.remove(&n.user_job()).is_some()
                    && n.status() != uk::JOB_STATUS_END_SUCCESS
                {
                    s.failed_jobs += 1;
                }
                drop(s);
                cv.notify_all();
            }
            uk::NOTIFICATION_GP_STALLED => {
                let mut s = lock(m);
                let piece = s.gp_heap.get(&n.user_job()).copied().and_then(|(heap, k)| {
                    let va = heap_piece(b, &mut s, heap, k)?;
                    s.gp_heap.insert(n.user_job(), (heap, k + 1));
                    Some(va)
                });
                drop(s);
                let resumed = piece.is_some_and(|va| {
                    if tracing() {
                        eprintln!(
                            "ultar-hal-mali: job {} heap +1 MiB at {va:#x}",
                            n.user_job()
                        );
                    }
                    b.gp_resume(n.cookie(), va, va + HEAP_PIECE).is_ok()
                });
                if !resumed {
                    let _ = b.gp_abort(n.cookie());
                }
            }
            uk::NOTIFICATION_APPLICATION_QUIT | uk::NOTIFICATION_CORE_SHUTDOWN_IN_PROGRESS => break,
            _ => {}
        }
    }
    let mut s = lock(m);
    s.dead = true;
    s.failed_jobs += s.pending.len() as u64;
    s.pending.clear();
    drop(s);
    cv.notify_all();
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::collections::VecDeque;

    /// A chip that records what it is asked and finishes jobs when the test says so.
    #[derive(Default)]
    pub struct Fake {
        pub log: Mutex<Vec<String>>,
        pub gp: Mutex<Vec<uk::GpStartJob>>,
        pub pp: Mutex<Vec<uk::PpStartJob>>,
        events: Mutex<VecDeque<uk::WaitForNotification>>,
        cv: Condvar,
        points: Mutex<[u32; 3]>,
        /// Buffers as dma-bufs (memfd stands in for ION).
        pub dma: std::sync::atomic::AtomicBool,
    }

    impl Fake {
        pub fn finish(&self, kind: u32, job: u64, status: u32) {
            let mut n = uk::WaitForNotification {
                kind,
                ..Default::default()
            };
            n.data[0] = job;
            n.data[1] = u64::from(status);
            self.events.lock().unwrap().push_back(n);
            self.cv.notify_all();
        }
        fn point(&self, t: usize) -> u32 {
            let mut p = self.points.lock().unwrap();
            p[t] += 1;
            p[t]
        }
    }

    impl Backend for Arc<Fake> {
        fn pp_cores(&self) -> u32 {
            2
        }
        fn alloc(&self, va: u32, size: u32) -> Result<(), Errno> {
            self.log
                .lock()
                .unwrap()
                .push(format!("alloc {va:#x} {size}"));
            Ok(())
        }
        fn free(&self, va: u32) -> Result<(), Errno> {
            self.log.lock().unwrap().push(format!("free {va:#x}"));
            Ok(())
        }
        fn bind_dma_buf(&self, va: u32, size: u32, _fd: i32) -> Result<(), Errno> {
            self.log
                .lock()
                .unwrap()
                .push(format!("bind {va:#x} {size}"));
            Ok(())
        }
        fn unbind(&self, va: u32) -> Result<(), Errno> {
            self.log.lock().unwrap().push(format!("unbind {va:#x}"));
            Ok(())
        }
        fn new_dma_buf(&self, size: u32) -> Result<i32, Errno> {
            if !self.dma.load(std::sync::atomic::Ordering::Relaxed) {
                return Err(libc::ENOSYS);
            }
            // SAFETY: a new anonymous file of the size.
            unsafe {
                let fd = libc::memfd_create(c"bo".as_ptr(), libc::MFD_CLOEXEC);
                libc::ftruncate(fd, libc::off_t::from(size as i32));
                Ok(fd)
            }
        }
        fn buffer_id(&self, fd: i32) -> Option<u64> {
            // SAFETY: fstat on a valid descriptor.
            unsafe {
                let mut st: libc::stat = std::mem::zeroed();
                (libc::fstat(fd, &mut st) == 0).then_some(st.st_ino as u64)
            }
        }
        fn start_gp(&self, job: uk::GpStartJob) -> Result<u32, Errno> {
            self.gp.lock().unwrap().push(job);
            Ok(self.point(uk::TIMELINE_GP))
        }
        fn start_pp(&self, job: uk::PpStartJob) -> Result<u32, Errno> {
            self.pp.lock().unwrap().push(job);
            Ok(self.point(uk::TIMELINE_PP))
        }
        fn wait_notification(&self) -> Result<uk::WaitForNotification, Errno> {
            let mut q = self.events.lock().unwrap();
            loop {
                if let Some(n) = q.pop_front() {
                    return Ok(n);
                }
                q = self.cv.wait(q).unwrap();
            }
        }
        fn gp_abort(&self, cookie: u32) -> Result<(), Errno> {
            self.log.lock().unwrap().push(format!("abort {cookie}"));
            Ok(())
        }
        fn gp_resume(&self, cookie: u32, start: u32, end: u32) -> Result<(), Errno> {
            self.log
                .lock()
                .unwrap()
                .push(format!("resume {cookie} {start:#x} {:#x}", end - start));
            Ok(())
        }
        fn wake(&self) -> Result<(), Errno> {
            self.finish(uk::NOTIFICATION_APPLICATION_QUIT, 0, 0);
            Ok(())
        }
    }

    fn bytes<T>(v: &T) -> &[u8] {
        // SAFETY: viewing a plain structure as bytes.
        unsafe {
            std::slice::from_raw_parts((v as *const T).cast::<u8>(), std::mem::size_of::<T>())
        }
    }

    fn pp_frame() -> lima::M400PpFrame {
        lima::M400PpFrame {
            num_pp: 2,
            plbu_array_address: [0x100, 0x200, 0, 0],
            ..Default::default()
        }
    }

    fn emu() -> (Arc<Fake>, Emulator<Arc<Fake>>) {
        let f = Arc::new(Fake::default());
        (f.clone(), Emulator::new(f))
    }

    #[test]
    fn parameters_name_a_mali_400_with_the_chips_cores() {
        let (_, e) = emu();
        assert_eq!(e.get_param(lima::PARAM_GPU_ID), Ok(lima::GPU_ID_MALI400));
        assert_eq!(e.get_param(lima::PARAM_NUM_PP), Ok(2));
        assert_eq!(e.get_param(99), Err(libc::EINVAL));
    }

    #[test]
    fn buffers_get_addresses_and_give_them_back() {
        let (f, e) = emu();
        let a = e.gem_create(100, 0).unwrap();
        let b = e.gem_create(8192, 0).unwrap();
        let (va_a, off_a) = e.gem_info(a).unwrap();
        let (va_b, _) = e.gem_info(b).unwrap();
        assert_eq!(u64::from(va_a), off_a);
        assert_eq!(va_b, va_a + 4096);
        e.gem_close(a).unwrap();
        assert_eq!(e.gem_info(a), Err(libc::ENOENT));
        let c = e.gem_create(4096, 0).unwrap();
        assert_eq!(e.gem_info(c).unwrap().0, va_a);
        let log = f.log.lock().unwrap().clone();
        assert_eq!(log[0], format!("alloc {va_a:#x} 4096"));
        assert!(log.contains(&format!("free {va_a:#x}")));
    }

    #[test]
    fn a_fragment_job_follows_the_vertex_job_that_wrote_its_input() {
        let (f, e) = emu();
        let out = e.gem_create(4096, 0).unwrap();
        let gp = lima::GpFrame::default();
        e.submit(
            lima::PIPE_GP,
            &[lima::SubmitBo {
                handle: out,
                flags: lima::SUBMIT_BO_WRITE,
            }],
            bytes(&gp),
            [0; 2],
            0,
        )
        .unwrap();
        let pp = pp_frame();
        e.submit(
            lima::PIPE_PP,
            &[lima::SubmitBo {
                handle: out,
                flags: lima::SUBMIT_BO_READ,
            }],
            bytes(&pp),
            [0; 2],
            0,
        )
        .unwrap();
        let ppj = f.pp.lock().unwrap()[0];
        assert_eq!(ppj.fence.points[uk::TIMELINE_GP], 1);
        assert_eq!(ppj.fence.points[uk::TIMELINE_PP], uk::NO_POINT);
        // The next vertex job that overwrites the buffer waits for that reader.
        f.finish(uk::NOTIFICATION_GP_FINISHED, 1, uk::JOB_STATUS_END_SUCCESS);
        e.wait_bo(out, false, now_ns() + 2_000_000_000).unwrap();
        e.submit(
            lima::PIPE_GP,
            &[lima::SubmitBo {
                handle: out,
                flags: lima::SUBMIT_BO_WRITE,
            }],
            bytes(&gp),
            [0; 2],
            0,
        )
        .unwrap();
        let gpj = f.gp.lock().unwrap()[1];
        assert_eq!(gpj.fence.points[uk::TIMELINE_PP], 1);
        assert_eq!(
            gpj.fence.points[uk::TIMELINE_GP],
            uk::NO_POINT,
            "the finished writer is not waited for"
        );
    }

    #[test]
    fn waits_end_when_the_chip_reports_and_time_out_otherwise() {
        let (f, e) = emu();
        let bo = e.gem_create(4096, 0).unwrap();
        let sync = e.syncobj_create(true);
        let pp = pp_frame();
        e.submit(
            lima::PIPE_PP,
            &[lima::SubmitBo {
                handle: bo,
                flags: lima::SUBMIT_BO_WRITE,
            }],
            bytes(&pp),
            [0; 2],
            sync,
        )
        .unwrap();
        assert_eq!(
            e.wait_bo(bo, false, now_ns() + 20_000_000),
            Err(libc::ETIME)
        );
        assert_eq!(
            e.syncobj_wait(&[sync], true, now_ns() + 20_000_000),
            Err(libc::ETIME)
        );
        f.finish(uk::NOTIFICATION_PP_FINISHED, 1, uk::JOB_STATUS_END_SUCCESS);
        assert_eq!(
            e.syncobj_wait(&[sync], true, now_ns() + 2_000_000_000),
            Ok(0)
        );
        e.wait_bo(bo, true, now_ns()).unwrap();
        assert_eq!(e.failed_jobs(), 0);
    }

    #[test]
    fn a_job_waits_for_its_input_sync_object() {
        let (f, e) = emu();
        let bo = e.gem_create(4096, 0).unwrap();
        let s = e.syncobj_create(false);
        assert_eq!(e.syncobj_wait(&[s], true, now_ns()), Err(libc::EINVAL));
        let pp = pp_frame();
        e.submit(
            lima::PIPE_PP,
            &[lima::SubmitBo {
                handle: bo,
                flags: lima::SUBMIT_BO_READ,
            }],
            bytes(&pp),
            [0; 2],
            s,
        )
        .unwrap();
        let other = e.gem_create(4096, 0).unwrap();
        let gp = lima::GpFrame::default();
        e.submit(
            lima::PIPE_GP,
            &[lima::SubmitBo {
                handle: other,
                flags: lima::SUBMIT_BO_WRITE,
            }],
            bytes(&gp),
            [s, 0],
            0,
        )
        .unwrap();
        assert_eq!(f.gp.lock().unwrap()[0].fence.points[uk::TIMELINE_PP], 1);
    }

    #[test]
    fn a_stalled_vertex_job_gets_more_heap_and_reuses_it_in_the_next_frame() {
        let (f, e) = emu();
        let heap = e.gem_create(4096, 0).unwrap();
        let (hva, _) = e.gem_info(heap).unwrap();
        let mut gp = lima::GpFrame::default();
        gp.frame[GP_TILE_HEAP_START] = hva;
        let run = |job: u64, stalls: u32| {
            e.submit(
                lima::PIPE_GP,
                &[lima::SubmitBo {
                    handle: heap,
                    flags: lima::SUBMIT_BO_WRITE,
                }],
                bytes(&gp),
                [0; 2],
                0,
            )
            .unwrap();
            for c in 0..stalls {
                f.finish(uk::NOTIFICATION_GP_STALLED, job, 100 + c);
            }
            f.finish(uk::NOTIFICATION_GP_FINISHED, job, 1 << 16);
            e.wait_bo(heap, true, now_ns() + 2_000_000_000).unwrap();
        };
        run(1, 2);
        run(2, 1);
        let log = f.log.lock().unwrap().clone();
        let resumes: Vec<&String> = log.iter().filter(|l| l.starts_with("resume")).collect();
        assert_eq!(resumes.len(), 3, "{log:?}");
        assert!(resumes.iter().all(|l| l.ends_with("0x100000")));
        let piece = |l: &String| l.split(' ').nth(2).unwrap().to_string();
        assert_ne!(piece(resumes[0]), piece(resumes[1]));
        // the next frame of the same heap gets its first piece again
        assert_eq!(piece(resumes[0]), piece(resumes[2]));
        assert!(!log.iter().any(|l| l.starts_with("abort")));
        assert_eq!(e.failed_jobs(), 0);
        // closing the heap gives its pieces back
        let before = e.st().vas.free_bytes();
        e.gem_close(heap).unwrap();
        assert_eq!(
            e.st().vas.free_bytes(),
            before + 4096 + 2 * u64::from(HEAP_PIECE)
        );
    }

    #[test]
    fn a_vertex_job_that_needs_too_much_heap_is_aborted_and_counted_as_failed() {
        let (f, e) = emu();
        let bo = e.gem_create(4096, 0).unwrap();
        let gp = lima::GpFrame::default();
        e.submit(
            lima::PIPE_GP,
            &[lima::SubmitBo {
                handle: bo,
                flags: lima::SUBMIT_BO_WRITE,
            }],
            bytes(&gp),
            [0; 2],
            0,
        )
        .unwrap();
        for c in 0..=HEAP_PIECES as u32 {
            f.finish(uk::NOTIFICATION_GP_STALLED, 1, 77 + c);
        }
        f.finish(uk::NOTIFICATION_GP_FINISHED, 1, 1 << 18);
        e.wait_bo(bo, false, now_ns() + 2_000_000_000).unwrap();
        let log = f.log.lock().unwrap().clone();
        assert_eq!(
            log.iter().filter(|l| l.starts_with("resume")).count(),
            HEAP_PIECES
        );
        assert!(log.contains(&format!("abort {}", 77 + HEAP_PIECES as u32)));
        assert_eq!(e.failed_jobs(), 1);
    }

    #[test]
    fn dma_buf_buffers_map_through_their_descriptor_and_export() {
        let (f, e) = emu();
        f.dma.store(true, std::sync::atomic::Ordering::Relaxed);
        let a = e.gem_create(5000, 0).unwrap();
        let (va, off) = e.gem_info(a).unwrap();
        let (fd, size) = e.map_target(off).unwrap();
        assert!(fd >= 0);
        assert_eq!(size, 8192);
        assert_eq!(e.map_target(off + 4096), None);
        let exported = e.prime_handle_to_fd(a).unwrap();
        // Importing a buffer twice gives one handle.
        let b = e.prime_fd_to_handle(exported).unwrap();
        assert_ne!(a, b, "our own buffers are not registered as imports");
        assert_eq!(e.prime_fd_to_handle(exported).unwrap(), b);
        unsafe { libc::close(exported) };
        e.gem_close(b).unwrap();
        e.gem_close(a).unwrap();
        let log = f.log.lock().unwrap().clone();
        assert_eq!(log[0], format!("bind {va:#x} 8192"));
        assert!(log.contains(&format!("unbind {va:#x}")));
        assert!(!log.iter().any(|l| l.starts_with("alloc")));
    }

    #[test]
    fn bad_submissions_are_refused_without_reaching_the_chip() {
        let (f, e) = emu();
        let gp = lima::GpFrame::default();
        assert_eq!(
            e.submit(
                lima::PIPE_GP,
                &[lima::SubmitBo {
                    handle: 42,
                    flags: 0
                }],
                bytes(&gp),
                [0; 2],
                0
            ),
            Err(libc::ENOENT)
        );
        assert_eq!(
            e.submit(lima::PIPE_GP, &[], &[0u8; 7], [0; 2], 0),
            Err(libc::EINVAL)
        );
        assert_eq!(e.submit(7, &[], bytes(&gp), [0; 2], 0), Err(libc::EINVAL));
        assert!(f.gp.lock().unwrap().is_empty());
    }
}
