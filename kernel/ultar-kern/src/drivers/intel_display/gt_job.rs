//! Stage G3 of the GT plan: jobs on the engines. A context is built (ring, context image, for
//! most jobs its own page tables and a batch), registered with the running GuC and enabled –
//! and the engine must then have written a value into memory.
//!
//! 1. Copy engine, store command in the ring (GGTT only); then a second job on the same,
//!    still enabled context.
//! 2. Copy, render and compute engine with a batch in the context's own address space. What
//!    each engine saved when the context left is the class's golden image: it is copied into
//!    the GuC's ADS block.
//! 3. Each class again with a context that starts from its golden image.
//!
//! Logic: `ultar-intel-gt` (`lrc`, `mi`, `submit`, `engines`, `ppgtt`, `ads`); this module adds
//! the buffers.

use super::device::Device;
use super::gt::buffer;
use super::gt_mem::{GgttBuf, TableMem, Words};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use ultar_intel_gt::ads::{self, Class};
use ultar_intel_gt::ctb::Ct;
use ultar_intel_gt::engines::{self, RingState};
use ultar_intel_gt::forcewake::{Domain, Forcewake};
use ultar_intel_gt::lrc::{self, Context};
use ultar_intel_gt::ppgtt::Ppgtt;
use ultar_intel_gt::submit::{self, Policy, TlbScope};
use ultar_intel_display::optin::More;
use ultar_intel_gt::{mi, prime, Hw};

/// How a job's context is built.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// Store command in the ring, GGTT only, never-run image; followed by a second job.
    Ggtt,
    /// Batch in the context's own address space, never-run image; records the golden image.
    Batch,
    /// Batch in the context's own address space, image from the class's golden image.
    FromGolden,
}

/// One job of the test.
struct Spec {
    /// Name of the check in the report.
    what: &'static str,
    class: Class,
    /// Register base of the engine.
    base: u32,
    kind: Kind,
}

const fn spec(what: &'static str, class: Class, base: u32, kind: Kind) -> Spec {
    Spec {
        what,
        class,
        base,
        kind,
    }
}

const BCS: u32 = 0x22000;
const RCS: u32 = 0x2000;
const CCS: u32 = 0x1a000;

const JOBS: &[Spec] = &[
    spec(
        "two jobs on the copy engine (GGTT)",
        Class::Blitter,
        BCS,
        Kind::Ggtt,
    ),
    spec(
        "batch on the copy engine (own page tables)",
        Class::Blitter,
        BCS,
        Kind::Batch,
    ),
    spec(
        "batch on the render engine (own page tables)",
        Class::Render,
        RCS,
        Kind::Batch,
    ),
    spec(
        "batch on the compute engine (own page tables)",
        Class::Compute,
        CCS,
        Kind::Batch,
    ),
    spec(
        "copy engine context from the golden image",
        Class::Blitter,
        BCS,
        Kind::FromGolden,
    ),
    spec(
        "render engine context from the golden image",
        Class::Render,
        RCS,
        Kind::FromGolden,
    ),
    spec(
        "compute engine context from the golden image",
        Class::Compute,
        CCS,
        Kind::FromGolden,
    ),
];

/// What the jobs store (plus the job's number).
const VALUE: u32 = 0xc0de_6000;
/// What the second job of a context stores (plus the job's number).
const SECOND_VALUE: u32 = 0x5ec0_0000;
const RING_BYTES: u32 = 16384;
/// Where batch and target live in a context's address space.
const BATCH_VA: u64 = 0x0010_0000;
const TARGET_VA: u64 = 0x1_2340_0000;
/// How long the GuC and the engine get for each step.
const STEP_TIMEOUT_US: u32 = 500_000;

/// What the jobs work with: the device, the caller's buffers and page table memory (both
/// released after the GuC is reset), the command buffers and the golden images recorded so far.
pub struct Env<'a> {
    /// The device.
    pub dev: &'a mut Device,
    /// Every buffer the GuC or an engine may still read.
    pub bufs: &'a mut Vec<GgttBuf>,
    /// The command buffers' host side.
    pub ct: &'a mut Ct,
    /// The command buffers' memory.
    pub mem: &'a mut Words,
    /// Memory of the contexts' page tables.
    pub tables: &'a mut TableMem,
    /// Index of the ADS block in `bufs`.
    pub ads: usize,
    /// Golden images by class.
    pub goldens: Vec<(Class, Vec<u8>)>,
}

fn words_to_bytes(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|w| w.to_le_bytes()).collect()
}

fn word_at(buf: &GgttBuf, index: usize) -> u32 {
    let b = buf.bytes(index * 4 + 4);
    let at = index * 4;
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

impl Env<'_> {
    /// A buffer of at least `min_bytes` that starts with `data`; returns its index in `bufs`.
    fn filled(&mut self, data: &[u8], min_bytes: u32) -> Result<usize, String> {
        buffer(
            self.dev,
            self.bufs,
            (data.len() as u64).max(min_bytes as u64),
        )?;
        let at = self.bufs.len() - 1;
        self.bufs[at].fill(data);
        Ok(at)
    }

    fn golden(&self, class: Class) -> Option<&[u8]> {
        let found = self.goldens.iter().find(|(c, _)| *c == class);
        found.map(|(_, image)| image.as_slice())
    }

    /// Waits until word `index` of buffer `target` is `value`.
    fn wait_value(&mut self, job: &Job, index: usize, value: u32) -> Result<(), String> {
        let hw = &mut self.dev.mmio;
        let start = hw.now_us();
        while word_at(&self.bufs[job.target], index) != value {
            if hw.now_us().saturating_sub(start) >= STEP_TIMEOUT_US as u64 {
                let image = self.bufs[job.image].bytes(2 * 4096);
                return Err(format!(
                    "value not written (read {:#x}); engine: {}; saved head {:#x?} tail {:#x?}",
                    word_at(&self.bufs[job.target], index),
                    RingState::read(hw, job.ctx.mmio_base),
                    lrc::state_word(&image, lrc::CTX_RING_HEAD),
                    lrc::state_word(&image, lrc::CTX_RING_TAIL),
                ));
            }
            hw.delay_us(50);
        }
        Ok(())
    }
}

/// The buffers of a test context: indexes into the buffer list.
struct Job {
    id: u32,
    value: u32,
    target: usize,
    ring: usize,
    image: usize,
    ctx: Context,
}

/// Target page and the ring contents that make the engine store `value` there: directly (GGTT)
/// or through a batch in the address space `space`.
fn ring_for(
    env: &mut Env,
    space: Option<&mut Ppgtt>,
    value: u32,
) -> Result<(usize, Vec<u32>), String> {
    let target_gtt = buffer(env.dev, env.bufs, 4096)?;
    let target = env.bufs.len() - 1;
    let Some(space) = space else {
        return Ok((target, mi::store_job(target_gtt, value)));
    };
    let batch = env.filled(&words_to_bytes(&mi::store_batch(TARGET_VA, value)), 0)?;
    for (va, index) in [(BATCH_VA, batch), (TARGET_VA, target)] {
        space
            .map(env.tables, va, &env.bufs[index].pages())
            .map_err(|e| format!("page tables: {e}"))?;
    }
    Ok((target, mi::batch_job(BATCH_VA)))
}

/// Contexts start with the recommended settings: only with the word `grafik` in `\ultar\intel-display-mehr` (or `+grafik` in
/// `ultar_start` before the first program uses the graphics unit), until a device has shown that it takes them.
fn primed() -> bool {
    super::guard::more().has(More::GROUND)
}

/// Where in the target page a context stores the settings it found.
const FOUND: usize = 0x100;
/// What the first contexts from the images found (`/proc/ultar/anzeige`).
static GROUND: spin::Mutex<String> = spin::Mutex::new(String::new());

/// `aus`, or `an` and per engine how many of the settings a context from the image starts with.
pub fn ground_text() -> String {
    if primed() { format!("an{}", GROUND.lock()) } else { String::from("aus") }
}

/// What goes into the ring in front of the job's own commands: the first context of a class sets the recommended
/// settings, so they are in the image it leaves; one from that image stores what it found.
fn before(env: &mut Env, spec: &Spec, target: usize) -> Vec<u32> {
    if !primed() {
        return Vec::new();
    }
    let starts = prime::list(spec.class, spec.base);
    match spec.kind {
        Kind::Batch => prime::commands(&prime::values(&mut env.dev.mmio, &starts)),
        Kind::FromGolden => prime::stores(&starts, env.bufs[target].gtt + FOUND as u32),
        Kind::Ggtt => Vec::new(),
    }
}

/// Compares what a context from the image found with the list.
fn found(env: &Env, spec: &Spec, job: &Job) -> String {
    let starts = prime::list(spec.class, spec.base);
    let words: Vec<u32> = (0..starts.len()).map(|i| word_at(&env.bufs[job.target], FOUND / 4 + i)).collect();
    if starts.is_empty() {
        return String::new();
    }
    let text = format!(" {:?} {}/{}", spec.class, prime::kept(&starts, &words), starts.len());
    if !GROUND.lock().contains(&text) {
        GROUND.lock().push_str(&text);
    }
    format!("; recommended settings found:{text} {words:x?}")
}

/// Target, ring and the context image.
fn prepare(env: &mut Env, spec: &Spec, id: u32) -> Result<Job, String> {
    let value = VALUE + id;
    let mut space = match spec.kind {
        Kind::Ggtt => None,
        _ => Some(Ppgtt::new(env.tables).map_err(|e| format!("page tables: {e}"))?),
    };
    let (target, own) = ring_for(env, space.as_mut(), value)?;
    let mut commands = before(env, spec, target);
    commands.extend(own);
    let ring = env.filled(&words_to_bytes(&commands), RING_BYTES)?;
    let ctx = Context {
        class: spec.class,
        mmio_base: spec.base,
        ring_ggtt: env.bufs[ring].gtt,
        ring_bytes: RING_BYTES,
        tail: commands.len() as u32 * 4,
        pml4: space.as_ref().map(Ppgtt::root),
    };
    let image = match spec.kind {
        Kind::FromGolden => {
            let golden = env.golden(spec.class).ok_or("no golden image recorded")?;
            ctx.image_from(golden)
        }
        _ => ctx.image(),
    }
    .map_err(|e| format!("{e}"))?;
    let image = env.filled(&image, 0)?;
    invalidate(env, id)?;
    Ok(Job {
        id,
        value,
        target,
        ring,
        image,
        ctx,
    })
}

/// GGTT entries changed (buffers of an earlier job were given back, new ones mapped): the GuC
/// and the engines must drop what they cached of the old entries.
fn invalidate(env: &mut Env, id: u32) -> Result<(), String> {
    let (hw, mem) = (&mut env.dev.mmio, &mut *env.mem);
    for (n, scope) in [(1, TlbScope::Guc), (2, TlbScope::Full)] {
        let seqno = id * 2 + n;
        env.ct
            .post(hw, mem, &submit::tlb_invalidate(seqno, scope))
            .map_err(|e| format!("TLB invalidation: {e}"))?;
        let event = submit::EVENT_TLB_INVALIDATION_DONE;
        let done = env
            .ct
            .wait_event(hw, mem, event, STEP_TIMEOUT_US)
            .map_err(|e| format!("TLB invalidation ({scope:?}) not confirmed: {e}"))?;
        if done.first() != Some(&seqno) {
            return Err(format!(
                "TLB invalidation confirmed out of order: {done:x?}"
            ));
        }
    }
    Ok(())
}

/// Registers and enables the context and waits until the value is in memory. Returns the time
/// from the enable request to the value in µs.
fn run(env: &mut Env, job: &Job) -> Result<u64, String> {
    let (hw, mem) = (&mut env.dev.mmio, &mut *env.mem);
    let descriptor = job.ctx.descriptor(env.bufs[job.image].gtt);
    let register = submit::register(job.id, job.ctx.class, 1, descriptor);
    env.ct
        .post(hw, mem, &register)
        .map_err(|e| format!("register: {e}"))?;
    env.ct
        .post(hw, mem, &submit::policies(job.id, Policy::DEFAULT))
        .map_err(|e| format!("policies: {e}"))?;
    let t0 = crate::arch::uptime_ns();
    env.ct
        .post(hw, mem, &submit::schedule(job.id, true))
        .map_err(|e| format!("enable: {e}"))?;
    let event = submit::EVENT_SCHED_CONTEXT_MODE_DONE;
    let done = env
        .ct
        .wait_event(hw, mem, event, STEP_TIMEOUT_US)
        .map_err(|e| format!("enable not confirmed: {e}"))?;
    if done.first() != Some(&job.id) {
        return Err(format!("enable confirmed for another context: {done:x?}"));
    }
    env.wait_value(job, 0, job.value)?;
    Ok((crate::arch::uptime_ns() - t0) / 1000)
}

/// A second job on the enabled context: more commands behind the ring's tail, the new tail into
/// the context image, and the request to schedule the context. Returns the time to the value.
fn second(env: &mut Env, job: &Job) -> Result<u64, String> {
    let value = SECOND_VALUE + job.id;
    let commands = mi::store_job(env.bufs[job.target].gtt + 4, value);
    let tail = job.ctx.tail + commands.len() as u32 * 4;
    let tail_at = lrc::PPHWSP_SIZE + lrc::CTX_RING_TAIL * 4;
    let written = env.bufs[job.ring].write_at(job.ctx.tail as usize, &words_to_bytes(&commands))
        && env.bufs[job.image].write_at(tail_at, &tail.to_le_bytes());
    if !written {
        return Err("second job does not fit".into());
    }
    let t0 = crate::arch::uptime_ns();
    env.ct
        .post(&mut env.dev.mmio, env.mem, &submit::submit(job.id))
        .map_err(|e| format!("submit: {e}"))?;
    env.wait_value(job, 1, value)
        .map_err(|e| format!("second job: {e}"))?;
    Ok((crate::arch::uptime_ns() - t0) / 1000)
}

/// Disables and deregisters the context, so the GuC no longer uses its buffers.
fn retire(env: &mut Env, id: u32) -> Result<(), String> {
    let (hw, mem) = (&mut env.dev.mmio, &mut *env.mem);
    for (what, action, event) in [
        (
            "disable",
            &submit::schedule(id, false)[..],
            submit::EVENT_SCHED_CONTEXT_MODE_DONE,
        ),
        (
            "deregister",
            &submit::deregister(id)[..],
            submit::EVENT_DEREGISTER_CONTEXT_DONE,
        ),
    ] {
        env.ct
            .post(hw, mem, action)
            .map_err(|e| format!("{what}: {e}"))?;
        env.ct
            .wait_event(hw, mem, event, STEP_TIMEOUT_US)
            .map_err(|e| format!("{what} not confirmed: {e}"))?;
    }
    Ok(())
}

/// Keeps what the engine saved when the context left as the class's golden image and copies it
/// into the ADS block, where the GuC takes it from when it resets an engine.
fn record_golden(env: &mut Env, class: Class, image: Vec<u8>) -> Result<String, String> {
    let (at, size) = ads::golden_slot(&ads::XE_LPG_ENGINES, class).ok_or("no golden slot")?;
    if image.len() != size || !env.bufs[env.ads].write_at(at, &image) {
        return Err(format!(
            "golden image of {} bytes does not fit",
            image.len()
        ));
    }
    let set = image[lrc::PPHWSP_SIZE..]
        .chunks_exact(4)
        .filter(|w| w.iter().any(|b| *b != 0));
    let text = format!("; golden image in the ADS ({} words set)", set.count());
    env.goldens.push((class, image));
    Ok(text)
}

/// One job from buffers to the retired context. The job's buffers are given back once the
/// context is deregistered (after a failure they stay until the GuC is reset).
fn one(env: &mut Env, spec: &Spec, id: u32) -> Result<String, String> {
    let mark = env.bufs.len();
    let job = prepare(env, spec, id)?;
    let us = run(env, &job)?;
    let mut text = format!("stored {:#x} after {us} µs", job.value);
    if spec.kind == Kind::Ggtt {
        let us = second(env, &job)?;
        text += &format!(", second job on the enabled context after {us} µs");
    }
    retire(env, id)?;
    text += "; context retired";
    if spec.kind == Kind::FromGolden && primed() {
        text += &found(env, spec, &job);
    }
    if spec.kind == Kind::Batch && env.golden(spec.class).is_none() {
        let image = env.bufs[job.image].bytes(spec.class.lrc_size() as usize);
        text += &record_golden(env, spec.class, image)?;
    }
    while env.bufs.len() > mark {
        if let Some(b) = env.bufs.pop() {
            b.release(env.dev);
        }
    }
    Ok(text)
}

/// Brings the engines into the state contexts can run in. Each engine gets its status page
/// once; it stays until the GuC is reset. The render forcewake domain must be awake.
pub fn engines_up(env: &mut Env) -> Result<(), String> {
    for base in [BCS, RCS, CCS] {
        let status_page =
            buffer(env.dev, env.bufs, 4096).map_err(|e| format!("status page: {e}"))?;
        engines::setup(&mut env.dev.mmio, base, status_page);
    }
    engines::enable_compute(&mut env.dev.mmio);
    Ok(())
}

/// Runs one first batch per engine class and keeps what the engines saved as the golden
/// images (in `env.goldens` and in the ADS). `first_id`: context ids and sequence numbers
/// from there on are used. Returns how many jobs ran.
pub fn record_goldens(env: &mut Env, first_id: u32) -> Result<u32, String> {
    let batches = JOBS.iter().filter(|s| s.kind == Kind::Batch);
    let mut n = 0;
    for spec in batches {
        one(env, spec, first_id + n).map_err(|e| format!("{}: {e}", spec.what))?;
        n += 1;
    }
    // does a new context start with what was set? (the log says what each engine found)
    let set = |s: &&Spec| s.kind == Kind::FromGolden && !prime::list(s.class, s.base).is_empty();
    for spec in JOBS.iter().filter(|s| primed() && set(s)) {
        let text = one(env, spec, first_id + n).map_err(|e| format!("{}: {e}", spec.what))?;
        crate::kprintln!("[intel-gt] {}: {text}", spec.what);
        n += 1;
    }
    Ok(n)
}

/// One batch on the compute engine with a context from its golden image, context id `id`:
/// the proof that the GT in operation takes work.
pub fn compute_probe(env: &mut Env, id: u32) -> Result<String, String> {
    let spec = JOBS
        .iter()
        .find(|s| s.kind == Kind::FromGolden && s.class == Class::Compute)
        .ok_or("no compute job")?;
    one(env, spec, id)
}

/// Runs the test jobs through the GuC (the command buffers are on).
pub fn jobs(env: &mut Env) -> Vec<(&'static str, Result<String, String>)> {
    let mut fwk = Forcewake::new(0);
    if let Err(e) = fwk.get(&mut env.dev.mmio, Domain::Render) {
        return alloc::vec![(JOBS[0].what, Err(format!("render forcewake: {e}")))];
    }
    let mut out = Vec::new();
    if let Err(e) = engines_up(env) {
        out.push((JOBS[0].what, Err(e)));
    }
    for (id, spec) in JOBS.iter().enumerate() {
        if !out.is_empty() && out.iter().any(|(_, r)| r.is_err()) {
            break;
        }
        let result = one(env, spec, id as u32);
        // after a failure no further jobs: its context may still be in use
        out.push((spec.what, result));
    }
    if let Err(e) = fwk.put(&mut env.dev.mmio, Domain::Render) {
        crate::kprintln!("GTTEST: render forcewake release: {e}");
    }
    out
}
