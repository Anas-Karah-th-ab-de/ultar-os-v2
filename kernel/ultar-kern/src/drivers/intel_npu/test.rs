//! NPUTEST - the driver's self test on real hardware: power cycle (N0), firmware start and
//! heartbeat (N1), a job with fill, copy and fence on the NPU's DMA engines (N2), power-down, and
//! a second start to show that the cycle repeats. Ends with `NPUTEST: ALLES OK` or
//! `NPUTEST: FEHLER (<list>)`.

use super::run::{self, Npu};
use super::DEVICE;
use crate::kprintln;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use ultar_intel_npu::ctx::Kind;
use ultar_intel_npu::job::{copy_desc, CmdBuf};
use ultar_intel_npu::mem::Mem;
use ultar_intel_npu::{power, state};

/// Failed checks, collected.
struct Report {
    fails: Vec<&'static str>,
}

impl Report {
    fn check(&mut self, ok: bool, what: &'static str, detail: &str) {
        kprintln!(
            "NPUTEST: {} {what}{}{detail}",
            if ok { "ok  " } else { "FAIL" },
            if detail.is_empty() { "" } else { ": " }
        );
        if !ok {
            self.fails.push(what);
        }
    }
}

/// N0: fuses, power-up to a running IP block, hardware version, power-down.
fn power_cycle(npu: &mut Npu, r: &mut Report) {
    match state::read(&mut npu.mmio) {
        Ok(f) => r.check(
            f.ratios.pn != 0 && f.ratios.max >= f.ratios.min,
            "clock fuses",
            &format!("{f}"),
        ),
        Err(e) => return r.check(false, "clock fuses", &format!("{e}")),
    }
    let t0 = crate::arch::uptime_ns();
    let up = power::up(&mut npu.mmio, &npu.ratios);
    let us = (crate::arch::uptime_ns() - t0) / 1000;
    match up {
        Ok(_) => {
            r.check(true, "power-up", &format!("{us} us"));
            let v = power::hw_version(&mut npu.mmio);
            let ok = v.is_some_and(|v| v.sku() == npu.model.sku);
            let detail = v.map_or(String::from("all ones"), |v| {
                format!("{:#06x} rev {}", v.sku(), v.revision)
            });
            r.check(
                ok,
                "IP block answers with the expected hardware version",
                &detail,
            );
        }
        Err(e) => r.check(false, "power-up", &format!("{e}")),
    }
    // down in every case: a half powered NPU must not stay behind
    let down = power::down(&mut npu.mmio, &npu.ratios).map_err(|e| format!("{e}"));
    let after = state::read(&mut npu.mmio).map_err(|e| format!("{e}"));
    match (down, after) {
        (Ok(()), Ok(f)) => r.check(!f.ready, "power-down", &format!("{f}")),
        (Err(e), _) | (_, Err(e)) => r.check(false, "power-down", &e),
    }
}

/// What the test job leaves in memory.
const SRC_WORD: u32 = 0x5a17_0000;
const FILL: u32 = 0xa5a5_5a5a;
const FENCE: u64 = 0x0123_4567_89ab_cdef;

/// N2: one job with fill, copy and fence; checks the memory the NPU wrote.
fn job(r: &mut Report) {
    let res = run::with_running(|dev, hw| -> Result<String, String> {
        let e = |e: ultar_intel_npu::Error| format!("{e}");
        let ssid = dev.context_open(hw, &mut super::hw::KMem).map_err(e)?;
        let buf = dev
            .buffer(&mut super::hw::KMem, ssid, Kind::User, 4)
            .map_err(e)?;
        let (cmd, src, dst, misc) = (buf.va, buf.va + 0x1000, buf.va + 0x2000, buf.va + 0x3000);
        let p = |va: u64| buf.phys + (va - buf.va);
        let words: Vec<u8> = (0..256u32)
            .flat_map(|i| (SRC_WORD + i).to_le_bytes())
            .collect();
        let m = &mut super::hw::KMem;
        m.write(p(src), &words);
        m.write(p(misc + 64), &copy_desc(src, dst, 1024).0);
        let mut c = CmdBuf::new();
        c.fill(dst + 2048, 1024, FILL)
            .copy(misc + 64, 1)
            .fence_signal(misc, FENCE);
        let t0 = crate::arch::uptime_ns();
        let id = match dev.submit(
            hw,
            m,
            ssid,
            ultar_intel_npu::layout::Buffer {
                va: cmd,
                phys: buf.phys,
                pages: 1,
            },
            &mut c,
        ) {
            Ok(id) => id,
            Err(x) => {
                let d = dev.diagnose(hw, &mut super::hw::KMem);
                return Err(format!(
                    "submit: {x}; MMU {:?}, GERROR {:#x}, log: {}",
                    d.mmu_events,
                    d.mmu_gerror,
                    d.log.trim()
                ));
            }
        };
        let status = dev.wait_job(hw, m, id, 2_000_000).map_err(|x| {
            let d = dev.diagnose(hw, &mut super::hw::KMem);
            format!("{x}; MMU {:?}, log: {}", d.mmu_events, d.log.trim())
        })?;
        let us = (crate::arch::uptime_ns() - t0) / 1000;
        let mut back = alloc::vec![0u8; 1024];
        m.read(p(dst), &mut back);
        let copied = back == words[..1024];
        m.read(p(dst + 2048), &mut back);
        let filled = back.chunks(4).all(|w| w == FILL.to_le_bytes());
        let fence = m.read_u64(p(misc));
        dev.context_close(hw, m, ssid);
        if status != 0 || !copied || !filled || fence != FENCE {
            return Err(format!(
                "status {status:#x}, copy {copied}, fill {filled}, fence {fence:#x}"
            ));
        }
        Ok(format!("job {id} done in {us} us: fill, copy 1 KiB, fence"))
    });
    match res.and_then(|x| x) {
        Ok(t) => r.check(true, "job on the NPU (fill, copy, fence)", &t),
        Err(t) => r.check(false, "job on the NPU (fill, copy, fence)", &t),
    }
}

/// N1: start the firmware (inside the guard) and ask for the heartbeat.
fn firmware(r: &mut Report, round: u32) {
    match run::ensure_running() {
        Ok(us) => {
            let v = DEVICE
                .lock()
                .as_ref()
                .and_then(|n| n.dev.as_ref().map(|d| String::from(d.firmware_version())));
            r.check(
                true,
                "firmware boot",
                &format!("round {round}, {us} us, {}", v.unwrap_or_default()),
            );
        }
        Err(e) => return r.check(false, "firmware boot", &e),
    }
    let hb = run::with_running(|dev, hw| dev.heartbeat(hw, &mut super::hw::KMem));
    match hb {
        Ok(Ok(n)) => r.check(true, "heartbeat of the compute engine", &format!("{n}")),
        Ok(Err(e)) => r.check(false, "heartbeat of the compute engine", &format!("{e}")),
        Err(e) => r.check(false, "heartbeat of the compute engine", &e),
    }
}

fn power_down(r: &mut Report) {
    let mut g = DEVICE.lock();
    let Some(npu) = g.as_mut() else { return };
    let res = run::stop(npu);
    let after = state::read(&mut npu.mmio);
    let ok = res.is_ok() && after.as_ref().is_ok_and(|f| !f.ready);
    let detail = match (res, after) {
        (Err(e), _) => e,
        (_, Ok(f)) => format!("{f}; {} interrupt(s) so far", super::irq::count()),
        (_, Err(e)) => format!("{e}"),
    };
    r.check(ok, "firmware stopped, NPU powered down", &detail);
}

/// NPUTEST.
pub fn selftest() {
    {
        let mut g = DEVICE.lock();
        let Some(npu) = g.as_mut() else {
            kprintln!("NPUTEST: no Intel NPU bound ({})", super::guard::text());
            return;
        };
        let mut r = Report { fails: Vec::new() };
        // a program before the test (`/dev/accel/accel0`) may have left the firmware running: the
        // power cycle below switches the NPU off under it, so stop it properly first – else the
        // first round takes the firmware for running and reads only ones (Beelink, 14.12.2026)
        if npu.dev.is_some() {
            if let Err(e) = run::stop(npu) {
                kprintln!("NPUTEST: note: firmware of an earlier user not stopped: {e}");
            }
        }
        power_cycle(npu, &mut r);
        drop(g);
        for round in 1..=2 {
            firmware(&mut r, round);
            if round == 1 {
                job(&mut r);
            }
            power_down(&mut r);
        }
        if r.fails.is_empty() {
            kprintln!("NPUTEST: ALLES OK");
        } else {
            kprintln!("NPUTEST: FEHLER ({})", r.fails.join("; "));
        }
    }
}
