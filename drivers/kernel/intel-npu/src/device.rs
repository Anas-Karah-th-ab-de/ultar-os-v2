//! A whole NPU 3720 brought to a running firmware (stage N1) and fed with jobs (stage N2).
//!
//! [`Device::prepare`] builds everything in memory: the MMU's tables, the firmware's run-time
//! memory with the image, the shared buffers (IPC, logs) and a job context. [`Device::boot`]
//! starts a powered NPU: MMU on, boot parameters, snooping and substream ids as the firmware
//! expects, the processor out of reset at the entry point, then the firmware's "BOOT" message.
//! Afterwards jobs go through a job queue with a doorbell (OS scheduling).
//! Order and values as the Linux `ivpu` driver describes them (`ivpu_drv.c` `ivpu_boot`,
//! `ivpu_fw.c`, `ivpu_hw_ip.c`, `ivpu_job.c`, `ivpu_jsm_msg.c`).

use crate::bootparams::{self, Areas, Sched, Silicon};
use crate::fw::{self, Image, IMAGE_OFFSET};
use crate::hw::{Hw, Reg};
use crate::ident::{Model, Range};
use crate::ipc::{self, jsm, Ipc, Msg, Received};
use crate::job::{CmdBuf, JobQueue};
use crate::layout::{self, Buffer, Region};
use crate::mem::{Mem, PAGE};
use crate::mmu::{Event, Mmu, PageTable, SSID_GLOBAL, SSID_RESERVED, SSID_USER};
use crate::regs::*;
use crate::{Error, Result};
use alloc::string::String;
use alloc::vec::Vec;

/// How long the firmware may take to send its boot message.
pub const BOOT_TIMEOUT_US: u64 = 5_000_000;
/// How long a request may take.
const JSM_TIMEOUT_US: u64 = 1_000_000;
/// Doorbell of the driver's job queue (0 is not used).
pub const DOORBELL: u32 = 1;
/// Pages of the run-time memory allocated per physical run (2 MiB).
const RUN_PAGES: u64 = 512;

/// The firmware's memory in the global context.
struct FwMem {
    image: Image,
    runs: Vec<Buffer>,
    boot_params: Buffer,
    version: Buffer,
    shave: Option<Buffer>,
}

/// Contexts and their address ranges.
struct Contexts {
    global: PageTable,
    reserved: PageTable,
    user: PageTable,
    global_region: Region,
    user_region: Region,
}

/// A prepared (and later running) NPU.
pub struct Device {
    model: Model,
    silicon: Silicon,
    mmu: Mmu,
    ctx: Contexts,
    fw: FwMem,
    logs: (Buffer, Buffer),
    ipc: Ipc,
    jobq: Option<JobQueue>,
    next_job: u32,
    /// Job completions that arrived while waiting for something else: (job id, status).
    done: Vec<(u32, u32)>,
    /// Buffers handed out in the job context (given back by [`Device::release`]).
    user_bufs: Vec<Buffer>,
}

/// Status of a finished job (0: success).
pub type JobStatus = u32;

fn fw_memory(mem: &mut impl Mem, table: &mut PageTable, file: &[u8], image: &Image) -> Result<FwMem> {
    let one = |mem: &mut _, table: &mut PageTable, va| -> Result<Buffer> {
        let runs = layout::map_fixed(mem, table, va, 1, 1)?;
        Ok(runs[0])
    };
    let boot_params = one(mem, table, image.boot_params_address)?;
    let version = one(mem, table, image.version_address)?;
    let pages = image.runtime_size / PAGE;
    let runs = layout::map_fixed(mem, table, image.load_address, pages, RUN_PAGES)?;
    let vfile = &file[fw::HEADER_SIZE..IMAGE_OFFSET];
    mem.write(version.phys, vfile);
    Ok(FwMem {
        image: image.clone(),
        runs,
        boot_params,
        version,
        shave: None,
    })
}

impl Device {
    /// Builds tables, memory and buffers for `file` (an NPU firmware) on `model`.
    pub fn prepare(mem: &mut impl Mem, model: Model, silicon: Silicon, file: &[u8]) -> Result<Device> {
        let image = fw::parse(file, &model)?;
        let mmu = Mmu::new(mem)?;
        let mut ctx = Contexts {
            global: PageTable::new(mem)?,
            reserved: PageTable::new(mem)?,
            user: PageTable::new(mem)?,
            global_region: Region::new(model.global),
            user_region: Region::new(model.user),
        };
        let mut fw = fw_memory(mem, &mut ctx.global, file, &image)?;
        if image.shave_nn_size != 0 {
            let mut shave = Region::new(model.shave);
            let pages = (image.shave_nn_size as u64).div_ceil(PAGE);
            fw.shave = Some(shave.buffer(mem, &mut ctx.global, pages)?);
        }
        let g = &mut ctx.global_region;
        let tx = g.buffer(mem, &mut ctx.global, 4)?;
        let rx = g.buffer(mem, &mut ctx.global, 4)?;
        let crit = g.buffer(mem, &mut ctx.global, 128)?;
        let verbose = g.buffer(mem, &mut ctx.global, 256)?;
        mmu.link_streams(mem);
        mmu.set_context(mem, SSID_GLOBAL, ctx.global.pgd)?;
        mmu.set_context(mem, SSID_RESERVED, ctx.reserved.pgd)?;
        mmu.set_context(mem, SSID_USER, ctx.user.pgd)?;
        let dev = Device {
            model,
            silicon,
            mmu,
            ctx,
            fw,
            logs: (crit, verbose),
            ipc: Ipc::new(tx, rx),
            jobq: None,
            next_job: 0,
            done: Vec::new(),
            user_bufs: Vec::new(),
        };
        Ok(dev)
    }

    /// The firmware's version text.
    pub fn firmware_version(&self) -> &str {
        &self.fw.image.version
    }

    /// The parsed firmware header.
    pub fn image(&self) -> &Image {
        &self.fw.image
    }

    /// Copies the image into the run-time memory (zeroing the rest), before every cold boot.
    fn load_image(&mut self, mem: &mut impl Mem, file: &[u8]) -> Result<()> {
        for r in &self.fw.runs {
            mem.zero(r.phys, r.size());
        }
        let size = self.fw.image.image_size as usize;
        let img = file
            .get(IMAGE_OFFSET..IMAGE_OFFSET + size)
            .ok_or(Error::Firmware("image longer than the file"))?;
        layout::write_runs(mem, &self.fw.runs, self.fw.image.load_address, img)
    }

    fn areas(&self) -> Areas {
        Areas {
            global: self.model.global,
            user: self.model.user,
            ipc_rx: self.ipc.rx(),
            log_crit: self.logs.0,
            log_verbose: self.logs.1,
            shave_start: self.model.shave.start,
            shave_nn: self.fw.shave.map_or(0, |b| b.va),
        }
    }

    /// Starts the firmware on a powered NPU and waits for its boot message.
    pub fn boot(&mut self, hw: &mut impl Hw, mem: &mut impl Mem, file: &[u8], system_time_us: u64) -> Result<()> {
        self.load_image(mem, file)?;
        self.mmu.enable(hw, mem)?;
        let bp = bootparams::cold(&self.silicon, &self.areas(), Sched::Os, system_time_us);
        mem.write(self.fw.boot_params.phys, &bp.0);
        self.jobq = None;
        self.done.clear();
        // page table walks do not snoop; substream ids valid for the processor and DMA
        hw.rmw(TCU_PTW_OVERRIDES, PTW_AW_NOSNOOP, PTW_NOSNOOP_OVERRIDE_EN | PTW_AR_NOSNOOP);
        hw.rmw(TBU_MMUSSIDV, 0, TBU_SSID_VALID);
        start_cpu(hw, self.fw.image.entry_point);
        let r = ipc::wait_for(&mut self.ipc, hw, mem, BOOT_TIMEOUT_US, |m| m.channel == ipc::CHAN_BOOT, |_| {});
        match r {
            Ok(m) if m.data_addr == ipc::BOOT_MSG => {}
            Ok(m) => return Err(Error::Check { what: "boot message", reg: HOST_IPC_FIFO_ATM, val: m.data_addr }),
            Err(e) => return Err(e),
        }
        hw.write(ICB_CLEAR_0, u32::MAX);
        hw.write(ICB_CLEAR_1, u32::MAX);
        Ok(())
    }
}

/// Takes the processor out of reset at `entry` (`soc_cpu_boot_37xx`).
fn start_cpu(hw: &mut impl Hw, entry: u64) {
    let mut v = hw.read(LEON_RT_VEC);
    v = (v | RT_VEC_RSTRUN0) & !RT_VEC_RSTVEC;
    hw.write(LEON_RT_VEC, v);
    hw.write(LEON_RT_VEC, v | RT_VEC_RESUME0);
    hw.write(LEON_RT_VEC, v & !RT_VEC_RESUME0);
    let addr = (entry >> 9) as u32;
    hw.write(LOADING_ADDRESS_LO, addr);
    hw.write(LOADING_ADDRESS_LO, addr | LOADING_DONE);
}

/// What the driver sees when something went wrong.
#[derive(Debug, Default)]
pub struct Diagnosis {
    /// Faults the MMU reported.
    pub mmu_events: Vec<Event>,
    /// The MMU's global error register.
    pub mmu_gerror: u32,
    /// Pending interrupt sources of the IP block.
    pub icb_status: u32,
    /// Readable text of the firmware's critical log.
    pub log: String,
    /// The MMU's identification and what it was given ([`Mmu::state`]).
    pub mmu_state: String,
}

impl Device {
    /// Sends `req` on `channel` and waits for an answer of type `answer` to it.
    pub fn request(&mut self, hw: &mut impl Hw, mem: &mut impl Mem, channel: u16, req: &Msg, answer: u32) -> Result<Msg> {
        let id = self.ipc.send(hw, mem, channel, req);
        let done = &mut self.done;
        let r = ipc::wait_for(
            &mut self.ipc,
            hw,
            mem,
            JSM_TIMEOUT_US,
            |m| m.msg.as_ref().is_some_and(|x| x.kind == answer && x.request_id == id),
            |m| note_job_done(done, &m),
        )?;
        let msg = r.msg.ok_or(Error::Invalid("answer without message"))?;
        match msg.result {
            0 => Ok(msg),
            code => Err(Error::Rejected { what: "request", code }),
        }
    }

    /// Heartbeat counter of the compute engine (the firmware's scheduler is alive).
    pub fn heartbeat(&mut self, hw: &mut impl Hw, mem: &mut impl Mem) -> Result<u64> {
        let req = Msg::new(jsm::QUERY_ENGINE_HB);
        let m = self.request(hw, mem, ipc::CHAN_ASYNC, &req, jsm::QUERY_ENGINE_HB_DONE)?;
        Ok(m.get32(8) as u64 | (m.get32(12) as u64) << 32)
    }

    /// A zeroed buffer of `pages` pages in the job context.
    pub fn user_buffer(&mut self, mem: &mut impl Mem, pages: u64) -> Result<Buffer> {
        let c = &mut self.ctx;
        let b = c.user_region.buffer(mem, &mut c.user, pages)?;
        self.user_bufs.push(b);
        Ok(b)
    }

    /// Makes later changes of the job context's page table visible to the NPU.
    pub fn flush_user(&mut self, hw: &mut impl Hw, mem: &mut impl Mem) -> Result<()> {
        self.mmu.invalidate_context(hw, mem, SSID_USER)
    }

    /// The job queue, registered with the firmware on first use.
    fn queue(&mut self, hw: &mut impl Hw, mem: &mut impl Mem) -> Result<()> {
        if self.jobq.is_some() {
            return Ok(());
        }
        // the queue itself lies in the firmware's own (global) context – the firmware reads it there;
        // the context named in the request is the one the queued jobs run in
        let c = &mut self.ctx;
        let buf = c.global_region.buffer(mem, &mut c.global, 1)?;
        self.user_bufs.push(buf);
        let mut req = Msg::new(jsm::REGISTER_DB);
        req.put32(0, DOORBELL).put64(8, buf.va).put32(16, buf.size() as u32).put32(20, SSID_USER);
        self.mmu.invalidate_context(hw, mem, SSID_GLOBAL)?;
        self.mmu.invalidate_context(hw, mem, SSID_USER)?;
        self.request(hw, mem, ipc::CHAN_ASYNC, &req, jsm::REGISTER_DB_DONE)?;
        self.jobq = Some(JobQueue::new(buf)?);
        Ok(())
    }

    /// Writes `cmds` into `buf` (a job context buffer), queues it and rings the doorbell.
    /// Returns the job id.
    pub fn submit(&mut self, hw: &mut impl Hw, mem: &mut impl Mem, buf: Buffer, cmds: &mut CmdBuf) -> Result<u32> {
        let bytes = cmds.finish(buf.va);
        if bytes.len() as u64 + 64 > buf.size() {
            return Err(Error::Invalid("command buffer larger than its buffer"));
        }
        mem.write(buf.phys, bytes);
        self.queue(hw, mem)?;
        self.next_job = self.next_job.wrapping_add(1).max(1);
        let id = self.next_job;
        let q = self.jobq.as_mut().ok_or(Error::Invalid("no job queue"))?;
        q.push(mem, buf.va, id)?;
        hw.write(Reg(DOORBELL_0.0, DOORBELL_0.1 + DOORBELL * DOORBELL_STRIDE), DOORBELL_SET);
        Ok(id)
    }

    /// Waits until job `id` finished; its status (0: success).
    pub fn wait_job(&mut self, hw: &mut impl Hw, mem: &mut impl Mem, id: u32, timeout_us: u64) -> Result<JobStatus> {
        if let Some(i) = self.done.iter().position(|d| d.0 == id) {
            return Ok(self.done.remove(i).1);
        }
        let done = &mut self.done;
        let r = ipc::wait_for(
            &mut self.ipc,
            hw,
            mem,
            timeout_us,
            |m| job_done(m).is_some_and(|d| d.0 == id),
            |m| note_job_done(done, &m),
        )?;
        job_done(&r).map(|d| d.1).ok_or(Error::Invalid("job message"))
    }

    /// Collects what explains a failure (MMU faults, interrupt state, the firmware's log).
    pub fn diagnose(&mut self, hw: &mut impl Hw, mem: &mut impl Mem) -> Diagnosis {
        Diagnosis {
            mmu_events: self.mmu.events(hw, mem),
            mmu_gerror: Mmu::global_errors(hw),
            icb_status: hw.read(ICB_STATUS_0),
            log: log_text(mem, self.logs.0, 2048),
            mmu_state: self.mmu.state(hw, mem),
        }
    }

    /// Gives every page back (after [`Device::stop`] and the power-down).
    pub fn release(self, mem: &mut impl Mem) {
        let ipc = self.ipc.buffers();
        let fixed = [self.fw.boot_params, self.fw.version, self.logs.0, self.logs.1, ipc.0, ipc.1];
        let all = self.fw.runs.iter().chain(&fixed).chain(&self.user_bufs).chain(&self.fw.shave);
        for b in all {
            mem.free(b.phys, b.pages as usize);
        }
        self.ctx.global.free(mem);
        self.ctx.reserved.free(mem);
        self.ctx.user.free(mem);
        self.mmu.free(mem);
    }

    /// Turns the MMU off before the NPU is powered down (memory stays prepared for the next boot).
    pub fn stop(&mut self, hw: &mut impl Hw) {
        self.jobq = None;
        let _ = self.mmu.disable(hw);
    }
}

fn job_done(m: &Received) -> Option<(u32, u32)> {
    let msg = m.msg.as_ref()?;
    (msg.kind == jsm::JOB_DONE).then(|| (msg.get32(8), msg.get32(12)))
}

fn note_job_done(done: &mut Vec<(u32, u32)>, m: &Received) {
    if let Some(d) = job_done(m) {
        if done.len() < 256 {
            done.push(d);
        }
    }
}

/// Printable text of a firmware log buffer (`struct vpu_tracing_buffer_header`, then text).
pub fn log_text(mem: &mut impl Mem, buf: Buffer, max: usize) -> String {
    let mut h = [0u8; 128];
    mem.read(buf.phys, &mut h);
    let write = crate::mem::get_u32(&h, 68) as u64;
    let header = u16::from_le_bytes([h[86], h[87]]) as u64;
    if header == 0 || header >= buf.size() {
        return String::new();
    }
    let len = write.min(buf.size() - header) as usize;
    let from = len.saturating_sub(max);
    let mut text = alloc::vec![0u8; len - from];
    mem.read(buf.phys + header + from as u64, &mut text);
    text.iter()
        .map(|b| match b {
            b'\n' | b' '..=b'~' => *b as char,
            _ => ' ',
        })
        .collect()
}

/// Address range helper for tests and the kernel: whether `r` contains `va`.
pub fn in_range(r: &Range, va: u64) -> bool {
    r.holds(va, 1)
}
