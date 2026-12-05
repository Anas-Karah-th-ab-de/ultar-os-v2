//! Befehlspuffer: aufzeichnen, abschicken, warten (Fence mit Timeout, kein Dauerpollen).
//!
//! Ein [`Recorder`] kann einmal aufgezeichnet und beliebig oft abgeschickt werden
//! (ganzer Token = ein Befehlspuffer). Zwischen abhaengigen Kernen `barrier()` aufrufen.

use std::sync::Arc;
use std::time::Duration;

use ash::vk;

use crate::buffer::{Buffer, RawBuffer};
use crate::ctx::{verr, Ctx, Dev, VkError, VkResult};
use crate::pipeline::{Kernel, RawKernel};

/// Push-Konstanten in Shader-Reihenfolge (`scalar`-Auslegung: natuerliche Ausrichtung je Typ)
#[derive(Default, Clone)]
pub struct Push(pub Vec<u8>);

impl Push {
    /// Leere Push-Konstanten
    pub fn new() -> Self {
        Push(Vec::with_capacity(64))
    }
    fn align(&mut self, a: usize) {
        while !self.0.len().is_multiple_of(a) {
            self.0.push(0);
        }
    }
    /// haengt einen u64 an (8-Byte-ausgerichtet)
    pub fn u64(mut self, v: u64) -> Self {
        self.align(8);
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }
    /// haengt einen u32 an (4-Byte-ausgerichtet)
    pub fn u32(mut self, v: u32) -> Self {
        self.align(4);
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }
    /// haengt einen f32 an (4-Byte-ausgerichtet)
    pub fn f32(mut self, v: f32) -> Self {
        self.align(4);
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }
}

/// Ein Kopierbereich fuer [`Recorder::copy`] (Bytes)
#[derive(Clone, Copy, Debug)]
pub struct CopyRegion {
    /// Versatz in der Quelle
    pub src_offset: u64,
    /// Versatz im Ziel
    pub dst_offset: u64,
    /// Laenge
    pub size: u64,
}

const MAX_QUERIES: u32 = 1024;

/// Ein Befehlspuffer mit eigenem Pool, Fence und Zeitstempel-Abfragen
pub struct Recorder {
    dev: Arc<Dev>,
    pool: vk::CommandPool,
    cb: vk::CommandBuffer,
    fence: vk::Fence,
    qpool: vk::QueryPool,
    nq: u32,
    open: bool,
    pending: bool,
    /// Kerne und Puffer der laufenden Aufzeichnung (leben mindestens bis zur naechsten Aufzeichnung)
    kernels: Vec<Arc<RawKernel>>,
    buffers: Vec<Arc<RawBuffer>>,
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
    /// Neuer Befehlspuffer auf diesem Geraet
    pub fn recorder(&self) -> VkResult<Recorder> {
        Recorder::new(&self.dev)
    }
}

/// Vulkan-Objekte eines Recorders (bei Fehlern in `new` wieder freigegeben)
struct Parts {
    pool: vk::CommandPool,
    cb: vk::CommandBuffer,
    fence: vk::Fence,
    qpool: vk::QueryPool,
}

fn create_parts(d: &ash::Device, qfam: u32, p: &mut Parts) -> VkResult<()> {
    let pool_ci = vk::CommandPoolCreateInfo::default()
        .queue_family_index(qfam)
        .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER);
    // SAFETY: gueltiges Geraet, Strukturen ohne Zeiger; jedes erzeugte Objekt landet sofort in `p` und
    // wird bei einem spaeteren Fehler von `destroy_parts` freigegeben.
    unsafe {
        p.pool = d.create_command_pool(&pool_ci, None)?;
        let ai = vk::CommandBufferAllocateInfo::default()
            .command_pool(p.pool)
            .level(vk::CommandBufferLevel::PRIMARY)
            .command_buffer_count(1);
        p.cb = d
            .allocate_command_buffers(&ai)?
            .first()
            .copied()
            .ok_or_else(|| VkError("kein Befehlspuffer".into()))?;
        p.fence = d.create_fence(&vk::FenceCreateInfo::default(), None)?;
        let qci = vk::QueryPoolCreateInfo::default()
            .query_type(vk::QueryType::TIMESTAMP)
            .query_count(MAX_QUERIES);
        p.qpool = d.create_query_pool(&qci, None)?;
    }
    Ok(())
}

fn destroy_parts(d: &ash::Device, p: &Parts) {
    // SAFETY: nichts davon ist abgeschickt oder anderswo bekannt; Null-Griffe ignoriert Vulkan. Der
    // Befehlspuffer wird mit seinem Pool freigegeben.
    unsafe {
        d.destroy_query_pool(p.qpool, None);
        d.destroy_fence(p.fence, None);
        d.destroy_command_pool(p.pool, None);
    }
}

impl Recorder {
    /// Neuer Befehlspuffer auf `dev`
    pub fn new(dev: &Arc<Dev>) -> VkResult<Recorder> {
        let mut p = Parts {
            pool: vk::CommandPool::null(),
            cb: vk::CommandBuffer::null(),
            fence: vk::Fence::null(),
            qpool: vk::QueryPool::null(),
        };
        if let Err(e) = create_parts(&dev.device, dev.qfam, &mut p) {
            destroy_parts(&dev.device, &p);
            return Err(e);
        }
        Ok(Recorder {
            dev: dev.clone(),
            pool: p.pool,
            cb: p.cb,
            fence: p.fence,
            qpool: p.qpool,
            nq: 0,
            open: false,
            pending: false,
            kernels: vec![],
            buffers: vec![],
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
        // SAFETY: der Befehlspuffer ist nicht in Ausfuehrung (`pending` falsch, d. h. die Fence wurde
        // abgewartet); Pool und Puffer gehoeren nur diesem Recorder (`&mut self`).
        unsafe {
            d.reset_command_buffer(self.cb, vk::CommandBufferResetFlags::empty())?;
            d.begin_command_buffer(self.cb, &vk::CommandBufferBeginInfo::default())?;
            d.cmd_reset_query_pool(self.cb, self.qpool, 0, MAX_QUERIES);
        }
        self.kernels.clear();
        self.buffers.clear();
        self.nq = 0;
        self.n_dispatch = 0;
        self.marks.clear();
        self.open = true;
        Ok(())
    }

    fn same_device(&self, other: &Arc<Dev>) {
        assert!(
            Arc::ptr_eq(&self.dev, other),
            "Kern/Puffer eines anderen Geraets"
        );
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
        self.same_device(&k.raw.dev);
        let d = &self.dev.device;
        // SAFETY: Aufzeichnung offen (geprueft), Pipeline und Layout vom selben Geraet (geprueft) und bis
        // zur naechsten Aufzeichnung in `self.kernels` festgehalten; die Push-Daten passen in den Bereich
        // des Layouts (geprueft).
        unsafe {
            d.cmd_bind_pipeline(self.cb, vk::PipelineBindPoint::COMPUTE, k.raw.pipeline);
            if !push.0.is_empty() {
                d.cmd_push_constants(
                    self.cb,
                    k.raw.layout,
                    vk::ShaderStageFlags::COMPUTE,
                    0,
                    &push.0,
                );
            }
            d.cmd_dispatch(self.cb, groups[0], groups[1], groups[2]);
        }
        self.kernels.push(k.raw.clone());
        self.n_dispatch += 1;
    }

    /// Alle vorherigen Schreibzugriffe (Kerne, fill) werden fuer folgende Kerne sichtbar
    pub fn barrier(&mut self) {
        if self.no_barriers {
            return;
        }
        assert!(self.open, "begin() fehlt");
        let mb = [vk::MemoryBarrier::default()
            .src_access_mask(vk::AccessFlags::SHADER_WRITE | vk::AccessFlags::TRANSFER_WRITE)
            .dst_access_mask(
                vk::AccessFlags::SHADER_READ
                    | vk::AccessFlags::SHADER_WRITE
                    | vk::AccessFlags::TRANSFER_WRITE,
            )];
        let st = vk::PipelineStageFlags::COMPUTE_SHADER | vk::PipelineStageFlags::TRANSFER;
        // SAFETY: Aufzeichnung offen (geprueft), die Barriere zeigt nur auf `mb`.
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

    /// Fuellt `size` Bytes ab `off` mit dem 32-Bit-Wert `v` (danach `barrier()`).
    /// `off` und `size` muessen Vielfache von 4 sein und im Puffer liegen.
    pub fn fill(&mut self, b: &Buffer, off: u64, size: u64, v: u32) {
        assert!(self.open, "begin() fehlt");
        assert!(
            off.is_multiple_of(4)
                && size.is_multiple_of(4)
                && off.checked_add(size).is_some_and(|e| e <= b.size),
            "fill: {size} B ab {off} passt nicht in {} B",
            b.size
        );
        self.same_device(&b.raw.dev);
        // SAFETY: Aufzeichnung offen, Puffer vom selben Geraet mit TRANSFER_DST, Bereich ausgerichtet und
        // innerhalb (geprueft); der Puffer bleibt bis zur naechsten Aufzeichnung in `self.buffers`.
        unsafe {
            self.dev
                .device
                .cmd_fill_buffer(self.cb, b.raw.buf, off, size, v)
        };
        self.buffers.push(b.raw.clone());
    }

    /// Kopiert Bereiche von `src` nach `dst` (danach `barrier()`); jeder Bereich muss in beiden Puffern liegen
    pub fn copy(&mut self, src: &Buffer, dst: &Buffer, regions: &[CopyRegion]) -> VkResult<()> {
        assert!(self.open, "begin() fehlt");
        self.same_device(&src.raw.dev);
        self.same_device(&dst.raw.dev);
        let inside =
            |off: u64, len: u64, b: &Buffer| off.checked_add(len).is_some_and(|e| e <= b.size);
        let mut regs = Vec::with_capacity(regions.len());
        for r in regions {
            if r.size == 0
                || !inside(r.src_offset, r.size, src)
                || !inside(r.dst_offset, r.size, dst)
            {
                return verr(format!(
                    "Kopie {} B von {} nach {} passt nicht ({} B → {} B)",
                    r.size, r.src_offset, r.dst_offset, src.size, dst.size
                ));
            }
            regs.push(vk::BufferCopy {
                src_offset: r.src_offset,
                dst_offset: r.dst_offset,
                size: r.size,
            });
        }
        if regs.is_empty() {
            return Ok(());
        }
        // im selben Puffer duerfen sich Quell- und Zielbereiche nicht ueberlappen
        let overlap = |a: &vk::BufferCopy, b: &vk::BufferCopy| {
            a.src_offset < b.dst_offset + b.size && b.dst_offset < a.src_offset + a.size
        };
        if Arc::ptr_eq(&src.raw, &dst.raw)
            && regs.iter().any(|a| regs.iter().any(|b| overlap(a, b)))
        {
            return verr("Kopie innerhalb eines Puffers mit ueberlappenden Bereichen");
        }
        // SAFETY: Aufzeichnung offen, beide Puffer vom selben Geraet mit TRANSFER_SRC/DST, alle Bereiche
        // nicht leer und innerhalb (geprueft); beide Puffer bleiben bis zur naechsten Aufzeichnung festgehalten.
        unsafe {
            self.dev
                .device
                .cmd_copy_buffer(self.cb, src.raw.buf, dst.raw.buf, &regs)
        };
        self.buffers.push(src.raw.clone());
        self.buffers.push(dst.raw.clone());
        Ok(())
    }

    /// Zeitstempel nach allen vorherigen Befehlen; liefert den Index fuer `times_ns`
    pub fn timestamp(&mut self) -> u32 {
        assert!(self.open, "begin() fehlt");
        assert!(self.nq < MAX_QUERIES);
        // SAFETY: Aufzeichnung offen, Abfrage `nq` liegt im Pool (geprueft) und wurde in `begin` zurueckgesetzt.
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

    /// Beendet die Aufzeichnung (mehrfacher Aufruf schadet nicht)
    pub fn end(&mut self) -> VkResult<()> {
        if self.open {
            // SAFETY: der Befehlspuffer ist in Aufzeichnung (`open`) und gehoert nur diesem Recorder.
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
        let queue = self.dev.queue();
        // SAFETY: der Befehlspuffer ist beendet und nicht in Ausfuehrung (`pending` falsch), die Fence ist
        // nicht in Benutzung; die Queue ist waehrend des Aufrufs gesperrt (externe Synchronisation). Alle
        // aufgezeichneten Kerne und Puffer sind in `self` festgehalten.
        unsafe {
            d.reset_fences(&[self.fence])?;
            d.queue_submit(*queue, &si, self.fence)?;
        }
        self.pending = true;
        Ok(())
    }

    /// Wartet blockierend (Fence) hoechstens `timeout`
    pub fn wait(&mut self, timeout: Duration) -> VkResult<()> {
        if !self.pending {
            return Ok(());
        }
        // SAFETY: die Fence gehoert diesem Recorder und ist abgeschickt.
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
        // SAFETY: Abfragen 0..nq liegen im Pool und wurden aufgezeichnet; `raw` hat genau nq Eintraege zu
        // 64 Bit (TYPE_64). WAIT wartet auf die Ergebnisse.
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
        if self.wait(Duration::from_secs(60)).is_err() {
            // keine Antwort binnen 60 s: auf das ganze Geraet warten (bei Geraeteverlust kehrt das sofort
            // zurueck), damit Pool, Fence und festgehaltene Objekte nicht mehr in Benutzung sind
            self.dev.wait_idle();
        }
        let p = Parts {
            pool: self.pool,
            cb: self.cb,
            fence: self.fence,
            qpool: self.qpool,
        };
        destroy_parts(&self.dev.device, &p);
    }
}
