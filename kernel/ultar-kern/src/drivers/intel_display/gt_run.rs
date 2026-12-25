//! The GT in operation: the GuC stays loaded with all engines, the command buffers stay on,
//! the golden context images are recorded – so that contexts of programs can be run (stage
//! G4 of `docs/archiv/integration/intel-gt.md`). Until now the GuC only lived inside the self-test.
//!
//! [`start`] is called by the GT self-test after everything passed. A normal boot does not call
//! it yet: the kernel has never run this on bare metal, only under device passthrough.
//!
//! Not there yet: the GT and render forcewake domains are simply held (the GuC's power management
//! runs, `gt_slpc`), interrupts
//! (events are polled), and what to do when the GuC reports a hung engine.

use super::device::Device;
use super::gt::{self, Memory};
use super::gt_job::{self, Env};
use super::gt_mem::Words;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use spin::Mutex;
use ultar_intel_gt::ads::Class;
use ultar_intel_gt::ctb::Ct;
use ultar_intel_gt::forcewake::{Domain, Forcewake};
use ultar_intel_gt::guc::{self, Stage};
use ultar_intel_gt::{fw, wopcm};

/// Everything the running GT owns.
pub(super) struct Runtime {
    pub(super) mem: Memory,
    pub(super) ct: Ct,
    pub(super) words: Words,
    /// Golden images by class.
    pub(super) goldens: Vec<(Class, Vec<u8>)>,
    /// Holds the GT and the render domain awake.
    fwk: Forcewake,
    /// The next context id (and base of the sequence numbers).
    pub(super) next_id: u32,
    /// What programs created: address spaces and queues (`gt_exec`).
    pub(super) programs: super::gt_exec::Programs,
    /// The GuC's power management, once started.
    pub(super) slpc: Option<super::gt_slpc::Pc>,
}

pub(super) static RUNTIME: Mutex<Option<Runtime>> = Mutex::new(None);

/// Whether the GT is in operation.
pub fn running() -> bool {
    RUNTIME.lock().is_some()
}

impl Runtime {
    /// Runs `f` with the job environment built from this runtime.
    fn with_env<T>(&mut self, dev: &mut Device, f: impl FnOnce(&mut Env) -> T) -> T {
        let mut env = Env {
            dev,
            bufs: &mut self.mem.bufs,
            ct: &mut self.ct,
            mem: &mut self.words,
            tables: &mut self.mem.tables,
            ads: self.mem.ads,
            goldens: core::mem::take(&mut self.goldens),
        };
        let out = f(&mut env);
        self.goldens = env.goldens;
        out
    }

    /// Engines up, golden images recorded.
    fn prepare(&mut self, dev: &mut Device) -> Result<u32, String> {
        self.fwk
            .get(&mut dev.mmio, Domain::Render)
            .map_err(|e| format!("render forcewake: {e}"))?;
        workarounds(dev);
        ultar_intel_gt::engines::program_pat(&mut dev.mmio);
        let before = ultar_intel_gt::engines::program_mocs(&mut dev.mmio);
        let after = ultar_intel_gt::Hw::read(&mut dev.mmio, ultar_intel_gt::engines::LNCFCMOCS0);
        crate::kprintln!("[intel-gt] cache settings (MOCS) programmed: L3 of index 0/1 {before:#010x} -> {after:#010x}");
        match super::gt_slpc::start(dev, self) {
            Ok(text) => crate::kprintln!("[intel-gt] power management by the GuC (SLPC): {text}"),
            Err(e) => {
                crate::kprintln!("[intel-gt] {e}; asking for the highest frequency instead");
                full_speed(dev);
            }
        }
        let first = self.next_id;
        let ran = self.with_env(dev, |env| {
            gt_job::engines_up(env)?;
            gt_job::record_goldens(env, first)
        })?;
        self.next_id += ran;
        Ok(ran)
    }

    /// Resets the whole GT (GuC and engines) and gives all memory back. `true`: the hardware confirmed the reset.
    fn shut_down(mut self, dev: &mut Device) -> bool {
        // the programs' memory out of the GPU's IOMMU domain while the GuC still invalidates
        super::gt_vm::free_all(dev, &mut self);
        if let Err(e) = guc::reset(&mut dev.mmio) {
            crate::kprintln!("[intel-gt] GuC reset: {e}");
        }
        let halted = ultar_intel_gt::halt::halt(&mut dev.mmio);
        if let Err(e) = &halted {
            crate::kprintln!("[intel-gt] reset of the GT: {e}");
        }
        for domain in [Domain::Render, Domain::Gt] {
            if let Err(e) = self.fwk.put(&mut dev.mmio, domain) {
                crate::kprintln!("[intel-gt] forcewake release: {e}");
            }
        }
        self.mem.release(dev);
        halted.is_ok()
    }
}

/// Programs the hardware workarounds of the GT (`ultar_intel_gt::workarounds`) and logs which
/// took.
fn workarounds(dev: &mut Device) {
    use ultar_intel_gt::{ident::Gmdid, regs::GMD_ID, workarounds as wa, Hw};
    let ver = Gmdid::decode(dev.mmio.read(GMD_ID)).map_or(0, |g| g.verx100());
    if !wa::applies(ver) {
        crate::kprintln!("[intel-gt] no workarounds for graphics {ver}");
        return;
    }
    let ok = wa::apply(&mut dev.mmio);
    let names: alloc::vec::Vec<&str> = wa::XE_LPG
        .iter()
        .zip(ok)
        .map(|(w, o)| if o { w.name } else { "-" })
        .collect();
    crate::kprintln!(
        "[intel-gt] workarounds for graphics {ver} set: {}",
        names.join(" ")
    );
}

/// Asks for the GT's highest frequency (it would stay near the lowest and compute several times
/// slower) and logs what the GT runs at before and after.
fn full_speed(dev: &mut Device) {
    use ultar_intel_gt::freq;
    let (low, high) = freq::limits(&mut dev.mmio);
    let before = freq::current(&mut dev.mmio);
    if high.0 == 0 {
        crate::kprintln!(
            "[intel-gt] frequency: no limits readable, left as it is ({} MHz)",
            before.mhz()
        );
        return;
    }
    freq::request(&mut dev.mmio, high);
    crate::arch::sleep_us(5_000);
    let after = freq::current(&mut dev.mmio);
    crate::kprintln!("[intel-gt] frequency: {} MHz requested (range {}–{} MHz), running at {} MHz, before {} MHz", high.mhz(), low.mhz(), high.mhz(), after.mhz(), before.mhz());
}

/// Loads the GuC and switches the command buffers on; the pieces of a [`Runtime`].
fn load(dev: &mut Device, mem: &mut Memory) -> Result<(Ct, Words, String), String> {
    let (path, file) = gt::firmware().ok_or("no GuC firmware file on the boot medium")?;
    let img = fw::parse_guc(&file).map_err(|e| format!("{path}: {e}"))?;
    let layout = wopcm::init(&mut dev.mmio, wopcm::MTL_WOPCM_SIZE, img.upload_size(), 0)
        .map_err(|e| format!("{e}"))?;
    let status = gt::bring_up(dev, &file, &img, layout.size, Stage::Full, mem)?;
    if status.load() != guc::Load::Ready {
        return Err(format!("GuC not ready: {status}"));
    }
    // what the render node answers from (the self-test fetched it in its own loads)
    gt::hwconfig_table(dev, &mut mem.bufs).map_err(|e| format!("hardware config table: {e}"))?;
    *super::gt_uapi::SUBMISSION.lock() = Some(img.submission);
    let mut channel = None;
    gt::ctb_request(dev, &mut mem.bufs, &mut channel).map_err(|e| format!("CTB: {e}"))?;
    let (ct, words) = channel.ok_or("no command buffers")?;
    Ok((ct, words, format!("GuC {}", img.release)))
}

/// Brings the GT into operation and keeps it there. Does nothing if it already is.
pub fn start(dev: &mut Device) -> Result<String, String> {
    let mut guard = RUNTIME.lock();
    if guard.is_some() {
        return Ok("already in operation".into());
    }
    let t0 = crate::arch::uptime_ns();
    // the GuC's registers only answer while the GT domain is awake; it stays awake from here
    let mut fwk = Forcewake::new(0);
    fwk.get(&mut dev.mmio, Domain::Gt)
        .map_err(|e| format!("GT forcewake: {e}"))?;
    let mut mem = Memory::new(dev);
    let (ct, words, what) = match load(dev, &mut mem) {
        Ok(parts) => parts,
        Err(e) => {
            if let Err(r) = guc::reset(&mut dev.mmio) {
                crate::kprintln!("[intel-gt] GuC reset: {r}");
            }
            if let Err(r) = fwk.put(&mut dev.mmio, Domain::Gt) {
                crate::kprintln!("[intel-gt] GT forcewake release: {r}");
            }
            mem.release(dev);
            return Err(e);
        }
    };
    let mut rt = Runtime {
        mem,
        ct,
        words,
        goldens: Vec::new(),
        fwk,
        next_id: 0,
        programs: Default::default(),
        slpc: None,
    };
    let ran = match rt.prepare(dev) {
        Ok(n) => n,
        Err(e) => {
            rt.shut_down(dev);
            return Err(e);
        }
    };
    match super::gt_irq::setup(dev) {
        Ok(()) => crate::kprintln!(
            "[intel-gt] interrupts: MSI vector {:#x} to this core",
            super::gt_irq::VECTOR
        ),
        Err(e) => crate::kprintln!("[intel-gt] interrupts: {e}; waits stay on the timer"),
    }
    let ms = (crate::arch::uptime_ns() - t0) / 1_000_000;
    let text = format!(
        "{what} running with command buffers, {} golden image(s) from {ran} first job(s), up in {ms} ms",
        rt.goldens.len()
    );
    *guard = Some(rt);
    Ok(text)
}

/// One batch on the compute engine of the GT in operation (context from the golden image).
pub fn compute_probe(dev: &mut Device) -> Result<String, String> {
    let mut guard = RUNTIME.lock();
    let rt = guard.as_mut().ok_or("GT not in operation")?;
    let id = rt.next_id;
    rt.next_id += 1;
    rt.with_env(dev, |env| gt_job::compute_probe(env, id))
}

/// Takes the GT out of operation (everything reset, memory given back): when the driver leaves the device
/// (`leave.rs`), and after a start whose render node could not be published (`gt_start.rs`). `true`: the hardware
/// confirmed the reset, or the GT did not run.
pub fn stop(dev: &mut Device) -> bool {
    super::gt_irq::release(dev);
    let rt = RUNTIME.lock().take();
    rt.is_none_or(|rt| rt.shut_down(dev))
}
