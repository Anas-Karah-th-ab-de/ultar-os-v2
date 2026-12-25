//! How fast each core runs at its start (boot log): a core with its caches off or a slow memory
//! type shows at once.

use core::sync::atomic::{AtomicU64, Ordering};

/// Speed of each core at its start: (million loop steps/s, MB/s reading a 64-KiB table) packed as
/// `steps << 32 | mbps` – a core with its caches off or a slow memory type shows at once.
static SPEED: [AtomicU64; 64] = [const { AtomicU64::new(0) }; 64];
static PROBE: [u64; 8192] = [1; 8192];

fn speed() -> u64 {
    use crate::arch;
    let t = arch::uptime_ns();
    let mut x = 0u64;
    for i in 0..2_000_000u64 {
        x = core::hint::black_box(x.wrapping_add(i));
    }
    let steps = 2_000_000u64 * 1000 / (arch::uptime_ns() - t).max(1);
    let t = arch::uptime_ns();
    let mut s = 0u64;
    for _ in 0..16 {
        for v in core::hint::black_box(&PROBE).iter() {
            s = s.wrapping_add(*v);
        }
    }
    core::hint::black_box(s);
    let mbps = (16 * 65536u64) * 1000 / (arch::uptime_ns() - t).max(1);
    steps << 32 | mbps
}

/// The speeds of all cores as text (`/proc/ultar/kerne`-like line in the boot log).
pub fn text(online: usize) -> alloc::string::String {
    let mut s = alloc::string::String::new();
    for (i, v) in SPEED.iter().enumerate().take(online) {
        let v = v.load(Ordering::Relaxed);
        s.push_str(&alloc::format!(" {i}:{}/{}", v >> 32, v & 0xffff_ffff));
    }
    s
}

/// Interrupts taken per vector (system calls excluded), for the boot log and `/proc/ultar/gruppen`.
static VECTORS: [AtomicU64; 256] = [const { AtomicU64::new(0) }; 256];

/// Counts one interrupt of `vector`.
pub fn count(vector: u64) {
    if let Some(c) = VECTORS.get(vector as usize) {
        c.fetch_add(1, Ordering::Relaxed);
    }
}

/// The busiest interrupt vectors as `vector:count` (system calls not counted).
pub fn busiest() -> alloc::string::String {
    let mut v: alloc::vec::Vec<(usize, u64)> = VECTORS.iter().enumerate().map(|(i, c)| (i, c.load(Ordering::Relaxed))).filter(|x| x.1 > 0).collect();
    v.sort_by_key(|x| core::cmp::Reverse(x.1));
    let mut s = alloc::string::String::new();
    for (i, n) in v.iter().take(8) {
        s.push_str(&alloc::format!(" {i:#x}:{n}"));
    }
    s
}

/// The memory types the firmware set (MTRRs): default type and the valid variable ranges as
/// `base/size:type` – memory outside every write-back range is slow for programs.
pub fn mtrr_text() -> alloc::string::String {
    use crate::paging::rdmsr;
    // SAFETY: the MTRR MSRs exist on every x86-64 processor (CPUID.1:EDX.MTRR); reading has no effect.
    let (cap, def) = unsafe { (rdmsr(0xFE), rdmsr(0x2FF)) };
    let phys_bits = core::arch::x86_64::__cpuid(0x8000_0008).eax & 0xff;
    let mut s = alloc::format!("def {:#x} vcnt {}", def, cap & 0xff);
    for i in 0..(cap & 0xff) as u32 {
        // SAFETY: as above, `i` is below the count the processor reports.
        let (base, mask) = unsafe { (rdmsr(0x200 + 2 * i), rdmsr(0x201 + 2 * i)) };
        if mask & (1 << 11) == 0 {
            continue;
        }
        let m = (mask & !0xfff) | !((1u64 << phys_bits) - 1);
        let size = (!m).wrapping_add(1);
        s.push_str(&alloc::format!(" {:#x}/{}M:{}", base & !0xfff, size >> 20, base & 0xff));
    }
    s
}

/// Measures the calling core now: `core:steps/mbps` (to see whether a core slowed down later).
pub fn now_text() -> alloc::string::String {
    let v = speed();
    alloc::format!("{}:{}/{}", crate::percpu::id(), v >> 32, v & 0xffff_ffff)
}

/// The first core: measures itself and puts every core's speed and the MTRRs into the boot log.
pub fn report(online: usize) {
    measure(0);
    crate::kprintln!("[cpu] Kern:Mio. Schritte/s/MB/s{}", text(online));
    crate::kprintln!("[cpu] MTRR {}", mtrr_text());
}

/// Blocked threads made ready, by what they waited for (poll, net, futex, sleep, child, other),
/// why the poll-like ones (6: an event, 7: terminal input, 8: deadline, 9: signal, 10: signalfd,
/// 11: looked at again after `proc::RECHECK_MS`; 12: the same for a blocking wait; 13: system calls that
/// only such a look ended),
/// and the scheduler's time in `wake` (TSC ticks, passes).
static WOKE: [AtomicU64; 14] = [const { AtomicU64::new(0) }; 14];
static WAKE_TSC: AtomicU64 = AtomicU64::new(0);
static WAKE_PASSES: AtomicU64 = AtomicU64::new(0);

/// Who reported an event that waiting threads look at (`waitkey::Key::changed`): bytes into a pipe
/// (also a Unix socket, a pseudo-terminal, a netlink or uevent queue), bytes out of it, an end shut
/// down or its size changed, ...
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Src {
    PipeIn,
    PipeOut,
    PipeEnd,
    EventFd,
    TimerFd,
    EpollCtl,
    Close,
    FdNew,
    UnixListener,
    Connect,
    Signal,
    Input,
    InputInject,
    Bluetooth,
    Sound,
    Camera,
    Udp,
    Tcp,
    TcpTimeout,
    /// A device bound to a driver process sent an interrupt (`svcdev/pci.rs`).
    Geraet,
    /// The kernel wrote a line into its log.
    Log,
    /// Something happened to a file or folder that is watched (`notify.rs`).
    Notify,
}

/// The names of [`Src`] in its order, as `/proc/ultar/gruppen` prints them.
const SRC_NAMES: [&str; 22] = [
    "rohr-hinein", "rohr-heraus", "rohr-ende", "eventfd", "timerfd", "epoll-ctl", "schliessen", "deskriptor-neu", "unix-lauscher", "unix-verbinden",
    "signal", "eingabe", "eingabe-einspeisen", "bluetooth", "ton", "kamera", "udp", "tcp", "tcp-frist", "pci-griff", "protokoll", "beobachten",
];
/// Events reported since the start, by source.
static EVENTS: [AtomicU64; SRC_NAMES.len()] = [const { AtomicU64::new(0) }; SRC_NAMES.len()];

/// One event of `src` was reported.
pub fn event(src: Src) {
    EVENTS[src as usize].fetch_add(1, Ordering::Relaxed);
}

/// The event sources with their counts since the start, the busiest first: ` name:count`.
pub fn events_text() -> alloc::string::String {
    let mut v: alloc::vec::Vec<(&str, u64)> = SRC_NAMES.iter().zip(EVENTS.iter()).map(|(n, c)| (*n, c.load(Ordering::Relaxed))).filter(|x| x.1 > 0).collect();
    v.sort_by_key(|x| core::cmp::Reverse(x.1));
    let mut s = alloc::string::String::new();
    for (n, c) in v {
        s.push_str(&alloc::format!(" {n}:{c}"));
    }
    s
}

/// One blocked thread of kind `k` was made ready.
pub fn woke(k: usize) {
    WOKE[k.min(13)].fetch_add(1, Ordering::Relaxed);
}

static WAKE_PARTS: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// Part `i` of a wake pass (0 freeing guard tables, 1 asking the terminal) took `tsc` ticks.
pub fn wake_part(i: usize, tsc: u64) {
    WAKE_PARTS[i.min(1)].fetch_add(tsc, Ordering::Relaxed);
}

/// Poll waiters woken, by thread group: (tgid, name, count) – who is woken most.
static WAKERS: spin::Mutex<[(u64, [u8; 16], u64); 32]> = spin::Mutex::new([(0, [0; 16], 0); 32]);

/// The start as a timeline: (ms since the kernel started, what) – kernel stages and the first program
/// starts (`/proc/ultar/zeitplan`).
static TIMELINE: spin::Mutex<alloc::vec::Vec<(u64, alloc::string::String)>> = spin::Mutex::new(alloc::vec::Vec::new());
const TIMELINE_MAX: usize = 160;

/// Notes a point of the start.
pub fn mark(what: &str) {
    let ms = crate::arch::uptime_ms();
    crate::heap::kernel(|| {
        let mut t = TIMELINE.lock();
        if t.len() < TIMELINE_MAX {
            t.push((ms, alloc::string::String::from(what)));
        }
    });
}

/// The timeline as text, one `ms what` per line.
pub fn timeline_text() -> alloc::string::String {
    // first the scheduler's counters (wake passes, looks at held marks, sleep), then the start
    let mut s = crate::proc::nap::text();
    for (ms, w) in TIMELINE.lock().iter() {
        s.push_str(&alloc::format!("{ms} {w}\n"));
    }
    s
}

static EPOLL_SAMPLE: spin::Mutex<alloc::string::String> = spin::Mutex::new(alloc::string::String::new());

/// The last sampled epoll_wait that returned events (who, what descriptor, which events).
pub fn epoll_sample(s: alloc::string::String) {
    if let Some(mut l) = EPOLL_SAMPLE.try_lock() {
        *l = s;
    }
}

/// See [`epoll_sample`].
pub fn epoll_text() -> alloc::string::String {
    EPOLL_SAMPLE.lock().clone()
}

static SAMPLE: AtomicU64 = AtomicU64::new(0);
static SPINNERS: spin::Mutex<[(u64, [u8; 16], u64); 32]> = spin::Mutex::new([(0, [0; 16], 0); 32]);

/// True for every 64th call.
pub fn sample() -> bool {
    SAMPLE.fetch_add(1, Ordering::Relaxed).is_multiple_of(64)
}

/// A sampled epoll_wait/clock_gettime of group `tgid`.
pub fn spinner(tgid: u64, name: &str) {
    count_in(&SPINNERS, tgid, name);
}

/// Groups by sampled epoll_wait/clock_gettime calls (×64).
pub fn spinners_text() -> alloc::string::String {
    top_text(&SPINNERS)
}

fn count_in(t: &spin::Mutex<[(u64, [u8; 16], u64); 32]>, tgid: u64, name: &str) {
    let Some(mut w) = t.try_lock() else { return };
    if let Some(e) = w.iter_mut().find(|e| e.0 == tgid) {
        e.2 += 1;
        return;
    }
    if let Some(e) = w.iter_mut().min_by_key(|e| e.2) {
        let mut n = [0u8; 16];
        let b = name.rsplit('/').next().unwrap_or("").as_bytes();
        n[..b.len().min(16)].copy_from_slice(&b[..b.len().min(16)]);
        *e = (tgid, n, 1);
    }
}

fn top_text(t: &spin::Mutex<[(u64, [u8; 16], u64); 32]>) -> alloc::string::String {
    let mut v = *t.lock();
    v.sort_by_key(|x| core::cmp::Reverse(x.2));
    let mut s = alloc::string::String::new();
    for (p, n, c) in v.iter().filter(|e| e.2 > 0).take(8) {
        let l = n.iter().position(|b| *b == 0).unwrap_or(16);
        s.push_str(&alloc::format!(" {}({p}):{c}", core::str::from_utf8(&n[..l]).unwrap_or("?")));
    }
    s
}

/// A poll waiter of group `tgid` was woken.
pub fn poll_waker(tgid: u64, name: &str) {
    count_in(&WAKERS, tgid, name);
}

/// The most woken poll waiters: ` name(pid):count`.
pub fn wakers_text() -> alloc::string::String {
    top_text(&WAKERS)
}

/// One pass of the scheduler's `wake` took `tsc` ticks.
pub fn wake_time(tsc: u64) {
    WAKE_TSC.fetch_add(tsc, Ordering::Relaxed);
    WAKE_PASSES.fetch_add(1, Ordering::Relaxed);
}

static ALLOC_N: AtomicU64 = AtomicU64::new(0);
static ALLOC_TSC: AtomicU64 = AtomicU64::new(0);
static ALLOC_MAX: AtomicU64 = AtomicU64::new(0);

/// One heap allocation took `tsc` ticks.
pub fn alloc_time(tsc: u64) {
    ALLOC_N.fetch_add(1, Ordering::Relaxed);
    ALLOC_TSC.fetch_add(tsc, Ordering::Relaxed);
    ALLOC_MAX.fetch_max(tsc, Ordering::Relaxed);
}

/// `allocations, ms in them, longest in µs`.
pub fn alloc_text() -> alloc::string::String {
    let mhz = (crate::arch::tsc_khz() / 1000).max(1);
    alloc::format!("{} {} {}", ALLOC_N.load(Ordering::Relaxed), ALLOC_TSC.load(Ordering::Relaxed) / mhz / 1000, ALLOC_MAX.load(Ordering::Relaxed) / mhz)
}

static SYS_N: AtomicU64 = AtomicU64::new(0);
static SYS_LOCK: AtomicU64 = AtomicU64::new(0);
static SYS_RUN: AtomicU64 = AtomicU64::new(0);

/// One system call: TSC ticks waiting for the process table, its number, ticks in the call itself.
pub fn syscall_time(lock: u64, nr: u64, run: u64) {
    SYS_N.fetch_add(1, Ordering::Relaxed);
    SYS_LOCK.fetch_add(lock, Ordering::Relaxed);
    SYS_RUN.fetch_add(run, Ordering::Relaxed);
    syscall_nr(nr, run);
}

static PART_TSC: [AtomicU64; 8] = [const { AtomicU64::new(0) }; 8];
static PART_MAX: [AtomicU64; 8] = [const { AtomicU64::new(0) }; 8];

/// Runs `f` and books its time on part `i` (0 terminal, 1 usb hot-plug, 2 camera, 3 network,
/// 4 pump of the input devices).
pub fn timed<R>(i: usize, f: impl FnOnce() -> R) -> R {
    let t = crate::arch::rdtsc();
    let r = f();
    let d = crate::arch::rdtsc().wrapping_sub(t);
    PART_TSC[i & 7].fetch_add(d, Ordering::Relaxed);
    PART_MAX[i & 7].fetch_max(d, Ordering::Relaxed);
    r
}

/// `ms/longest µs` for each part of [`timed`].
pub fn parts_text() -> alloc::string::String {
    let mhz = (crate::arch::tsc_khz() / 1000).max(1);
    let mut s = alloc::string::String::new();
    for i in 0..5 {
        s.push_str(&alloc::format!(" {i}:{}/{}", PART_TSC[i].load(Ordering::Relaxed) / mhz / 1000, PART_MAX[i].load(Ordering::Relaxed) / mhz));
    }
    s
}

static NR_TSC: [AtomicU64; 512] = [const { AtomicU64::new(0) }; 512];
static NR_N: [AtomicU64; 512] = [const { AtomicU64::new(0) }; 512];

/// Time of one system call by its number.
fn syscall_nr(nr: u64, tsc: u64) {
    if let (Some(t), Some(n)) = (NR_TSC.get(nr as usize), NR_N.get(nr as usize)) {
        t.fetch_add(tsc, Ordering::Relaxed);
        n.fetch_add(1, Ordering::Relaxed);
    }
}

/// The system calls that took the most time: `nr:calls:ms`.
pub fn syscall_top() -> alloc::string::String {
    let mhz = (crate::arch::tsc_khz() / 1000).max(1);
    let mut v: alloc::vec::Vec<(usize, u64, u64)> = (0..512).map(|i| (i, NR_N[i].load(Ordering::Relaxed), NR_TSC[i].load(Ordering::Relaxed))).filter(|x| x.1 > 0).collect();
    v.sort_by_key(|x| core::cmp::Reverse(x.2));
    let mut s = alloc::string::String::new();
    for (i, n, t) in v.iter().take(12) {
        s.push_str(&alloc::format!(" {i}:{n}:{}", t / mhz / 1000));
    }
    s
}

/// `calls, ms waiting for the process table, ms in calls`.
pub fn syscall_text() -> alloc::string::String {
    let mhz = (crate::arch::tsc_khz() / 1000).max(1);
    alloc::format!("{} {} {}", SYS_N.load(Ordering::Relaxed), SYS_LOCK.load(Ordering::Relaxed) / mhz / 1000, SYS_RUN.load(Ordering::Relaxed) / mhz / 1000)
}

/// `woke poll net futex sleep child other poll-grund <5 reasons> / passes, ms in wake, events of all
/// keys, teile <2 parts> nachschau <poll-like, blocking, calls that only a look ended>` (see [`WOKE`]).
pub fn wake_text() -> alloc::string::String {
    let w: alloc::vec::Vec<u64> = WOKE.iter().map(|x| x.load(Ordering::Relaxed)).collect();
    let mhz = (crate::arch::tsc_khz() / 1000).max(1);
    alloc::format!(
        "{} {} {} {} {} {} poll-grund {} {} {} {} {} / {} {} {} teile {} {} nachschau {} {} {}",
        w[0], w[1], w[2], w[3], w[4], w[5], w[6], w[7], w[8], w[9], w[10],
        WAKE_PASSES.load(Ordering::Relaxed),
        WAKE_TSC.load(Ordering::Relaxed) / mhz / 1000,
        crate::waitkey::any(),
        WAKE_PARTS[0].load(Ordering::Relaxed) / mhz / 1000,
        WAKE_PARTS[1].load(Ordering::Relaxed) / mhz / 1000,
        w[11],
        w[12],
        w[13]
    )
}

/// Reads a fresh 64-KiB heap block 16 times: `address:MB/s` – heap memory of a slow type (an MTRR
/// range other than write-back) would show here.
pub fn heap_text() -> alloc::string::String {
    let Some(v) = crate::mem::try_vec(65536) else { return alloc::string::String::from("-") };
    let t = crate::arch::uptime_ns();
    let mut s = 0u64;
    for _ in 0..16 {
        for c in core::hint::black_box(&v).chunks(8) {
            s = s.wrapping_add(c[0] as u64);
        }
    }
    core::hint::black_box(s);
    let mbps = (16 * 65536u64) * 1000 / (crate::arch::uptime_ns() - t).max(1);
    alloc::format!("{:#x}:{}", v.as_ptr() as u64, mbps)
}

/// Where the process table's entries lie and how long one pass over them takes (ns).
pub fn proc_text() -> alloc::string::String {
    let (lo, hi, ns) = crate::proc::table_probe();
    alloc::format!("procs {lo:#x}-{hi:#x} pass {ns} ns")
}

/// Measures this core (index `idx`).
pub fn measure(idx: usize) {
    SPEED[idx % SPEED.len()].store(speed(), Ordering::Relaxed);
}

/// Intel processors whose energy counters (RAPL: package, cores, graphics) and uncore status this kernel
/// reads: Meteor Lake, Arrow Lake, Lunar Lake (family 6). Never in a virtual machine: it shows the model
/// of its host without these registers, and reading one that is not there stops the kernel (KVM on such a
/// processor, found 2026-12-25 with `rechtetest`).
fn rapl_known() -> bool {
    if crate::cpuschutz::faehigkeiten().hypervisor {
        return false;
    }
    let v = core::arch::x86_64::__cpuid(0);
    let intel = (v.ebx, v.edx, v.ecx) == (0x756e_6547, 0x4965_6e69, 0x6c65_746e);
    let l1 = core::arch::x86_64::__cpuid(1).eax;
    let family = (l1 >> 8) & 0xf;
    let model = ((l1 >> 4) & 0xf) | ((l1 >> 12) & 0xf0);
    intel && family == 6 && matches!(model, 0xAA | 0xAC | 0xB5 | 0xC5 | 0xC6 | 0xBD)
}

/// Energy counters of package, cores and graphics unit (32 bit, in units of 2^-`shift` J), `shift`, and
/// the uncore clock now (MHz) – `None` on other processors, and in a virtual machine, which shows such a processor
/// without these registers. Read only (MSR 0x606, 0x611, 0x639, 0x641, 0x621).
pub fn power_sample() -> Option<([u64; 3], u32, u32)> {
    if !rapl_known() {
        return None;
    }
    let read = crate::arch::try_rdmsr;
    let unit = read(0x606).filter(|&u| u != 0)?;
    let (pkg, cores, gt, unc) = (read(0x611)?, read(0x639)?, read(0x641)?, read(0x621)?);
    let low = |v: u64| v & 0xffff_ffff;
    Some(([low(pkg), low(cores), low(gt)], ((unit >> 8) & 0x1f) as u32, (unc & 0x7f) as u32 * 100))
}

/// Root only (`perm.rs`): how much energy the work of others takes tells what they compute (CVE-2020-8694).
pub const ENERGY_PATH: &str = "/proc/ultar/energie";

/// `/proc/ultar/energie`: energy used by package, cores and graphics unit in mJ, the value at which each
/// of them begins at 0 again, and the time (ms since the start). For the power scripts of the device
/// (tools/kern-test/geraet-schlaf.sh).
pub fn energy_text() -> alloc::string::String {
    let Some((e, shift, _)) = power_sample() else { return "nicht messbar\n".into() };
    let mj = |v: u64| (v * 1000) >> shift;
    let ms = crate::arch::uptime_ms();
    alloc::format!("paket_mj {} kerne_mj {} grafik_mj {} beginnt_neu_bei_mj {} zeit_ms {ms}\n", mj(e[0]), mj(e[1]), mj(e[2]), mj(1 << 32))
}
