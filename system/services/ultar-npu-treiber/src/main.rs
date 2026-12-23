//! The Intel NPU driven by a process instead of by the kernel (ADR `adr-treiber-benutzermodus`,
//! OFFEN-PLAN 7.24 e): the kernel driver's logic (`ultar_intel_npu`, the same crate) over the
//! device handle `/dev/ultar/pci` – BAR 0 (the NPU's own subsystems) and BAR 4 (power, clock,
//! reset) mapped, every buffer of the firmware and of the NPU's MMU tables in the NPU's own IOMMU
//! domain, the firmware read from `/lib/firmware/intel/vpu`. `/dev/accel/accel0` stays in the
//! kernel with every check of the programs' requests and their buffers; what the NPU must do
//! (contexts, mappings in its MMU, jobs, status, reset) arrives over the NPU bridge and is answered
//! here. The NPU is powered with the first use and powered down after 30 s without a job; contexts
//! and their mappings survive that. Without an NPU the kernel leaves to user mode it ends with
//! success.

mod mem;

use mem::{Card, Regs};
use std::io;
use std::process::ExitCode;
use std::time::{Duration, Instant};
use ultar_hal_pci::{Address, Device};
use ultar_intel_npu::bootparams::Silicon;
use ultar_intel_npu::device::Device as Npu;
use ultar_intel_npu::ident::{self, Model};
use ultar_intel_npu::pll::Ratios;
use ultar_intel_npu::uapi::{Errno, Facts};
use ultar_intel_npu::wire::{self, Answer, Request, MAX_RECORD};
use ultar_intel_npu::{power, regs, state, Hw};

/// Where the firmware lies in the system.
const FIRMWARE: &str = "/lib/firmware/intel/vpu/vpu_37xx_v1.bin";
/// Power down after this long without a request.
const IDLE_OFF: Duration = Duration::from_secs(30);
/// … unless a job still runs, then after this long.
const BUSY_OFF: Duration = Duration::from_secs(150);
/// Without a request the loop looks at least this often whether the NPU may be powered down.
const IDLE_LOOK_MS: i32 = 1000;

fn say(s: &str) {
    ultar_hal_pci::meldung!("ultar-npu-treiber: {s}");
}

/// The NPU: registers, memory, facts and the running firmware.
struct State {
    regs: Regs,
    card: Card,
    model: Model,
    ratios: Ratios,
    silicon: Silicon,
    firmware: Vec<u8>,
    dev: Option<Npu>,
    generation: u64,
    last_use: Instant,
}

impl State {
    /// Powers up and boots the firmware (no-op while it runs).
    fn start(&mut self) -> Result<(), String> {
        if self.dev.as_ref().is_some_and(Npu::powered) {
            return Ok(());
        }
        let mut dev = match self.dev.take() {
            Some(d) => d,
            None => Npu::prepare(&mut self.card, self.model, self.silicon, &self.firmware)
                .map_err(|e| format!("firmware: {e}"))?,
        };
        let t0 = Instant::now();
        let up = power::up(&mut self.regs, &self.ratios).map_err(|e| format!("einschalten: {e}"));
        let now = self.regs.now_us();
        let booted = up.and_then(|_| {
            dev.boot(&mut self.regs, &mut self.card, &self.firmware, now)
                .map_err(|e| format!("firmware-start: {e}"))
        });
        if let Err(e) = booted {
            dev.stop(&mut self.regs);
            let _ = power::down(&mut self.regs, &self.ratios);
            // contexts keep their memory for the next try
            match dev.contexts() {
                0 => dev.release(&mut self.card),
                _ => self.dev = Some(dev),
            }
            say(&e);
            return Err(e);
        }
        say(&format!(
            "firmware laeuft nach {} µs ({})",
            t0.elapsed().as_micros(),
            dev.firmware_version().split('*').next().unwrap_or("")
        ));
        self.dev = Some(dev);
        Ok(())
    }

    /// Stops the firmware and powers down; memory stays while contexts live.
    fn stop(&mut self) {
        let Some(mut dev) = self.dev.take() else {
            return;
        };
        if dev.powered() {
            dev.stop(&mut self.regs);
            if let Err(e) = power::down(&mut self.regs, &self.ratios) {
                say(&format!("ausschalten: {e}"));
            }
            self.generation += 1;
        }
        match dev.contexts() {
            0 => dev.release(&mut self.card),
            _ => self.dev = Some(dev),
        }
    }

    /// The running NPU with its registers and memory (started if needed).
    fn running(&mut self) -> Result<(&mut Npu, &mut Regs, &mut Card), Errno> {
        self.start().map_err(|_| Errno::NoDev)?;
        let dev = self.dev.as_mut().ok_or(Errno::NoDev)?;
        Ok((dev, &mut self.regs, &mut self.card))
    }

    fn facts(&mut self) -> Answer {
        if self.start().is_err() {
            return Answer::Err(Errno::NoDev);
        }
        let Some(dev) = self.dev.as_ref() else {
            return Answer::Err(Errno::NoDev);
        };
        Answer::Facts(Facts {
            device_id: u32::from(self.silicon.device_id),
            revision: self.silicon.revision,
            clock_hz: u64::from(ultar_intel_npu::pll::ratio_to_mhz(self.ratios.max)) * 1_000_000,
            tile_config: self.silicon.tile_fuse,
            sku: self.silicon.sku,
            fw_api: dev.image().api_table.to_vec(),
            user_base: self.model.user.start,
            dma_range: true,
        })
    }

    /// The status of job `id`; a fault of the NPU's MMU ends every job (fresh firmware next time).
    fn done(&mut self, id: u32) -> Answer {
        let (regs, card) = (&mut self.regs, &mut self.card);
        let Some(dev) = self.dev.as_mut() else {
            return Answer::Done(None);
        };
        if dev.poll(regs, card).is_err() {
            return Answer::Done(None);
        }
        let faults = dev.faults(regs, card);
        if !faults.is_empty() {
            say(&format!(
                "MMU-fehler {faults:x?} - auftraege abgebrochen, neuer start mit dem naechsten auftrag"
            ));
            self.stop();
            return Answer::Done(None);
        }
        Answer::Done(dev.take_done(id))
    }

    /// A program's pages (device addresses the kernel entered) into a context's NPU addresses.
    fn map(&mut self, req: Request) -> Answer {
        let Request::Map {
            ssid,
            kind,
            read_only,
            coherent,
            runs,
        } = req
        else {
            return Answer::Err(Errno::Inval);
        };
        let Some(dev) = self.dev.as_mut() else {
            return Answer::Err(Errno::NoDev);
        };
        let pages = wire::pages(&runs);
        match dev.map(&mut self.card, ssid, kind, &pages, read_only, coherent) {
            Ok(va) => Answer::U64(va),
            Err(ultar_intel_npu::Error::NoMemory) => Answer::Err(Errno::NoMem),
            Err(_) => Answer::Err(Errno::NoSpc),
        }
    }

    fn execute(&mut self, req: Request) -> Answer {
        self.last_use = Instant::now();
        let u32_or = |r: Result<u32, Errno>| r.map_or_else(Answer::Err, Answer::U32);
        match req {
            Request::Facts => self.facts(),
            Request::Open => u32_or(self.running().and_then(|(dev, regs, card)| {
                dev.context_open(regs, card).map_err(|_| Errno::Busy)
            })),
            Request::Close(ssid) => {
                if let Some(dev) = self.dev.as_mut() {
                    dev.context_close(&mut self.regs, &mut self.card, ssid);
                }
                Answer::Ok
            }
            map @ Request::Map { .. } => self.map(map),
            Request::Unmap {
                ssid,
                kind,
                va,
                pages,
            } => {
                if let Some(dev) = self.dev.as_mut() {
                    let _ = dev.unmap(&mut self.regs, &mut self.card, ssid, kind, va, pages);
                }
                Answer::Ok
            }
            Request::Submit { ssid, cmd } => {
                u32_or(self.running().and_then(|(dev, regs, card)| {
                    dev.submit_at(regs, card, ssid, cmd).map_err(|e| {
                        say(&format!("auftrag: {e}"));
                        Errno::Busy
                    })
                }))
            }
            Request::Done(id) => self.done(id),
            Request::Generation => Answer::U64(self.generation),
            Request::Reset => {
                self.stop();
                Answer::Ok
            }
            Request::Heartbeat => match self.running() {
                Ok((dev, regs, card)) => dev
                    .heartbeat(regs, card)
                    .map_or(Answer::Err(Errno::NoDev), Answer::U64),
                Err(e) => Answer::Err(e),
            },
            Request::Text => Answer::Text(self.text()),
        }
    }

    fn text(&mut self) -> String {
        let running = match &self.dev {
            Some(d) if d.powered() => format!("firmware laeuft, {} kontext(e)", d.contexts()),
            Some(d) => format!("aus, {} kontext(e) behalten", d.contexts()),
            None => String::from("aus bis zur ersten nutzung"),
        };
        format!(
            "{}: {running}; neustarts {}",
            self.model.name, self.generation
        )
    }

    /// Powers down after a while without a request (a job still running keeps it on, not for ever).
    fn idle(&mut self) {
        let Some(dev) = self.dev.as_mut() else {
            return;
        };
        let quiet = self.last_use.elapsed();
        if !dev.powered() || quiet < IDLE_OFF {
            return;
        }
        if dev.outstanding() > 0 && quiet < BUSY_OFF {
            let _ = dev.poll(&mut self.regs, &mut self.card);
            if dev.outstanding() > 0 {
                return;
            }
        }
        say("ausgeschaltet (ruhig)");
        self.stop();
    }
}

/// Binds the first NPU the kernel leaves to user mode.
fn bind() -> io::Result<Option<(Device, Model, Address)>> {
    let mut seen = 0;
    for id in [ident::DEVICE_MTL, ident::DEVICE_ARL, ident::DEVICE_LNL] {
        for at in ultar_hal_pci::find_all(ident::VENDOR, id) {
            seen += 1;
            match Device::bind(at) {
                Ok(d) => {
                    let model = ident::lookup(id).map_err(|e| io::Error::other(format!("{e}")))?;
                    return Ok(Some((d, model, at)));
                }
                // EPERM: the kernel keeps it (no switch, or it cannot isolate it); EBUSY: another process
                Err(e) if matches!(e.raw_os_error(), Some(1) | Some(16)) => {}
                Err(e) => return Err(e),
            }
        }
    }
    say(&format!("keine npu frei ({seen} gefunden) - nichts zu tun"));
    Ok(None)
}

/// Requests of the kernel until the handle fails.
fn serve(dev: &Device, st: &mut State) -> io::Result<()> {
    let mut record = vec![0u8; MAX_RECORD];
    loop {
        let mut busy = false;
        while let Some(n) = dev.npu_next(&mut record)? {
            let Some((id, req)) = wire::decode_request(&record[..n]) else {
                say(&format!("auftrag nicht lesbar ({n} bytes) - verworfen"));
                continue;
            };
            let answer = wire::encode_answer(id, &st.execute(req));
            match dev.npu_done(&answer) {
                // the kernel no longer waits (EINVAL: too late) or keeps too many: dropped
                Err(e) if matches!(e.raw_os_error(), Some(22) | Some(11)) => {
                    say(&format!("antwort {id} vom kern abgelehnt: {e}"));
                }
                r => r?,
            }
            busy = true;
        }
        st.idle();
        if !busy {
            // the next request wakes this thread at once (bit 57 of the handle); the time out only
            // lets an idle NPU be powered down
            dev.npu_wait(IDLE_LOOK_MS)?;
        }
    }
}

fn run() -> io::Result<()> {
    let Some((d, model, at)) = bind()? else {
        return Ok(());
    };
    let dev: &'static Device = Box::leak(Box::new(d));
    let info = dev.info()?;
    dev.set_command(dev.config_read(0x04, 2)? as u16 | 0b110)?;
    let mut regs = Regs::map(dev, &info)?;
    let facts = state::read(&mut regs).map_err(|e| io::Error::other(format!("{e}")))?;
    let silicon = Silicon {
        bus: u32::from(at.bus),
        revision: u32::from(info.class[3]),
        device_id: info.device,
        tile_fuse: model.disabled_tiles(facts.tile_fuse),
        sku: model.sku,
        ratios: facts.ratios,
        telemetry: (
            regs.read(regs::TELEMETRY_OFFSET),
            regs.read(regs::TELEMETRY_SIZE),
            regs.read(regs::TELEMETRY_ENABLE),
        ),
    };
    let firmware =
        std::fs::read(FIRMWARE).map_err(|e| io::Error::other(format!("{FIRMWARE}: {e}")))?;
    say(&format!("{}: {facts}; firmware {FIRMWARE}", model.name));
    let mut st = State {
        regs,
        card: Card::new(dev),
        model,
        ratios: facts.ratios,
        silicon,
        firmware,
        dev: None,
        generation: 0,
        last_use: Instant::now(),
    };
    dev.npu_attach()?;
    say("accel/accel0 ueber die npu-bruecke bereit");
    serve(dev, &mut st)
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            say(&format!("FEHLER: {e}"));
            ExitCode::FAILURE
        }
    }
}
