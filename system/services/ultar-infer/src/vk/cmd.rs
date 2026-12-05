//! Befehlspuffer: aufzeichnen, abschicken, warten (Fence mit Timeout, kein Dauerpollen).
//!
//! Ein [`Recorder`] kann einmal aufgezeichnet und beliebig oft abgeschickt werden
//! (ganzer Token = ein Befehlspuffer). Zwischen abhaengigen Kernen `barrier()` aufrufen.

use std::sync::Arc;
use std::time::Duration;

use ash::vk;

use super::buffer::Buffer;
use super::ctx::{verr, Ctx, Dev, VkResult};
use super::pipeline::Kernel;

/// Push-Konstanten in Shader-Reihenfolge (`scalar`-Auslegung: natuerliche Ausrichtung je Typ)
#[derive(Default, Clone)]
pub struct Push(pub Vec<u8>);

impl Push {
    pub fn new() -> Self {
        Push(Vec::with_capacity(64))
    }
    fn align(&mut self, a: usize) {
        while self.0.len() % a != 0 {
            self.0.push(0);
        }
    }
    pub fn u64(mut self, v: u64) -> Self {
        self.align(8);
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }
    pub fn u32(mut self, v: u32) -> Self {
        self.align(4);
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }
    pub fn f32(mut self, v: f32) -> Self {
        self.align(4);
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }
}

const MAX_QUERIES: u32 = 1024;

pub struct Recorder {
    dev: Arc<Dev>,
    pub cb: vk::CommandBuffer,
    fence: vk::Fence,
    qpool: vk::QueryPool,
    nq: u32,
    open: bool,
    pending: bool,
    /// Anzahl aufgezeichneter Dispatches (seit `begin`)
    pub n_dispatch: u32,
    /// Nur fuer Messungen: Barrieren weglassen (Ergebnisse dann falsch)
    pub no_barriers: bool,
    /// Zeitstempel-Marken (Index, Beschriftung) fuer Profile
    pub marks: Vec<(u32, &'static str)>,
    /// `mark()` schreibt nur bei `profiling = true` Zeitstempel
    pub profiling: bool,
}

impl Ctx {
    pub fn recorder(&self) -> VkResult<Recorder> {
        Recorder::new(&self.dev)
    }
}

impl Recorder {
    pub fn new(dev: &Arc<Dev>) -> VkResult<Recorder> {
        let d = &dev.device;
        let ai = vk::CommandBufferAllocateInfo::default()
            .command_pool(dev.cmd_pool)
            .level(vk::CommandBufferLevel::PRIMARY)
            .command_buffer_count(1);
        let cb = unsafe { d.allocate_command_buffers(&ai)? }[0];
        let fence = unsafe { d.create_fence(&vk::FenceCreateInfo::default(), None)? };
        let qci = vk::QueryPoolCreateInfo::default()
            .query_type(vk::QueryType::TIMESTAMP)
            .query_count(MAX_QUERIES);
        let qpool = unsafe { d.create_query_pool(&qci, None)? };
        Ok(Recorder {
            dev: dev.clone(),
            cb,
            fence,
            qpool,
            nq: 0,
            open: false,
            pending: false,
            n_dispatch: 0,
            no_barriers: false,
            marks: vec![],
            profiling: false,
        })
    }

    /// Beginnt eine neue Aufzeichnung (verwirft die alte)
    pub fn begin(&mut self) -> VkResult<()> {
        assert!(!self.pending, "Recorder laeuft noch – erst wait()");
        let d = &self.dev.device;
        unsafe {
            d.reset_command_buffer(self.cb, vk::CommandBufferResetFlags::empty())?;
            d.begin_command_buffer(self.cb, &vk::CommandBufferBeginInfo::default())?;
            d.cmd_reset_query_pool(self.cb, self.qpool, 0, MAX_QUERIES);
        }
        self.nq = 0;
        self.n_dispatch = 0;
        self.marks.clear();
        self.open = true;
        Ok(())
    }

    /// Zeichnet einen Kern auf. `groups` = Anzahl Arbeitsgruppen je Achse.
    pub fn dispatch(&mut self, k: &Kernel, groups: [u32; 3], push: &Push) {
        assert!(self.open, "begin() fehlt");
        assert!(
            push.0.len() as u32 <= k.push_size,
            "{}: Push {} > {}",
            k.name,
            push.0.len(),
            k.push_size
        );
        let d = &self.dev.device;
        unsafe {
            d.cmd_bind_pipeline(self.cb, vk::PipelineBindPoint::COMPUTE, k.pipeline);
            if !push.0.is_empty() {
                d.cmd_push_constants(self.cb, k.layout, vk::ShaderStageFlags::COMPUTE, 0, &push.0);
            }
            d.cmd_dispatch(self.cb, groups[0], groups[1], groups[2]);
        }
        self.n_dispatch += 1;
    }

    /// Alle vorherigen Schreibzugriffe (Kerne, fill) werden fuer folgende Kerne sichtbar
    pub fn barrier(&mut self) {
        if self.no_barriers {
            return;
        }
        let mb = [vk::MemoryBarrier::default()
            .src_access_mask(vk::AccessFlags::SHADER_WRITE | vk::AccessFlags::TRANSFER_WRITE)
            .dst_access_mask(
                vk::AccessFlags::SHADER_READ
                    | vk::AccessFlags::SHADER_WRITE
                    | vk::AccessFlags::TRANSFER_WRITE,
            )];
        let st = vk::PipelineStageFlags::COMPUTE_SHADER | vk::PipelineStageFlags::TRANSFER;
        unsafe {
            self.dev.device.cmd_pipeline_barrier(
                self.cb,
                st,
                st,
                vk::DependencyFlags::empty(),
                &mb,
                &[],
                &[],
            );
        }
    }

    /// Fuellt `size` Bytes ab `off` mit dem 32-Bit-Wert `v` (danach `barrier()`)
    pub fn fill(&mut self, b: &Buffer, off: u64, size: u64, v: u32) {
        unsafe {
            self.dev
                .device
                .cmd_fill_buffer(self.cb, b.buf, off, size, v)
        };
    }

    /// Zeitstempel nach allen vorherigen Befehlen; liefert den Index fuer `times_ns`
    pub fn timestamp(&mut self) -> u32 {
        assert!(self.nq < MAX_QUERIES);
        unsafe {
            self.dev.device.cmd_write_timestamp(
                self.cb,
                vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                self.qpool,
                self.nq,
            )
        };
        self.nq += 1;
        self.nq - 1
    }

    /// Zeitstempel mit Beschriftung: die Zeit bis zur naechsten Marke zaehlt fuer `label`
    pub fn mark(&mut self, label: &'static str) {
        if !self.profiling {
            return;
        }
        let q = self.timestamp();
        self.marks.push((q, label));
    }

    /// Summe je Beschriftung (ms) aus den Marken (nach `wait`)
    pub fn profile(&self) -> VkResult<Vec<(&'static str, f64)>> {
        let t = self.times_ns()?;
        let mut out: Vec<(&'static str, f64)> = vec![];
        for w in self.marks.windows(2) {
            let d = (t[w[1].0 as usize] - t[w[0].0 as usize]) / 1e6;
            match out.iter_mut().find(|(l, _)| *l == w[0].1) {
                Some(e) => e.1 += d,
                None => out.push((w[0].1, d)),
            }
        }
        Ok(out)
    }

    pub fn end(&mut self) -> VkResult<()> {
        if self.open {
            unsafe { self.dev.device.end_command_buffer(self.cb)? };
            self.open = false;
        }
        Ok(())
    }

    /// Schickt den (beendeten) Befehlspuffer ab; Rueckkehr sofort
    pub fn submit(&mut self) -> VkResult<()> {
        self.end()?;
        assert!(!self.pending, "schon abgeschickt");
        let d = &self.dev.device;
        let cbs = [self.cb];
        let si = [vk::SubmitInfo::default().command_buffers(&cbs)];
        unsafe {
            d.reset_fences(&[self.fence])?;
            d.queue_submit(self.dev.queue, &si, self.fence)?;
        }
        self.pending = true;
        Ok(())
    }

    /// Wartet blockierend (Fence) hoechstens `timeout`
    pub fn wait(&mut self, timeout: Duration) -> VkResult<()> {
        if !self.pending {
            return Ok(());
        }
        let r = unsafe {
            self.dev
                .device
                .wait_for_fences(&[self.fence], true, timeout.as_nanos() as u64)
        };
        match r {
            Ok(()) => {
                self.pending = false;
                Ok(())
            }
            Err(vk::Result::TIMEOUT) => verr(format!("Grafik antwortet nicht binnen {timeout:?}")),
            Err(e) => Err(e.into()),
        }
    }

    /// `submit` + `wait` (60 s)
    pub fn run(&mut self) -> VkResult<()> {
        self.submit()?;
        self.wait(Duration::from_secs(60))
    }

    /// Zeitstempel in Nanosekunden (nach `wait`)
    pub fn times_ns(&self) -> VkResult<Vec<f64>> {
        if self.nq == 0 {
            return Ok(vec![]);
        }
        let mut raw = vec![0u64; self.nq as usize];
        unsafe {
            self.dev.device.get_query_pool_results(
                self.qpool,
                0,
                &mut raw,
                vk::QueryResultFlags::TYPE_64 | vk::QueryResultFlags::WAIT,
            )?;
        }
        Ok(raw
            .iter()
            .map(|&t| t as f64 * self.dev.info.timestamp_ns)
            .collect())
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        let _ = self.wait(Duration::from_secs(60));
        unsafe {
            let d = &self.dev.device;
            d.destroy_query_pool(self.qpool, None);
            d.destroy_fence(self.fence, None);
            d.free_command_buffers(self.dev.cmd_pool, &[self.cb]);
        }
    }
}
