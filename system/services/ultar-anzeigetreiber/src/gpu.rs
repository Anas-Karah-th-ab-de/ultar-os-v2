//! The virtio-gpu behind the handle: one control queue, answered synchronously (no interrupt: the
//! driver waits at most [`TIMEOUT`] for each answer), a 2D resource on the kernel's picture memory.

use crate::Screen;
use std::io;
use std::time::{Duration, Instant};
use ultar_anzeigetreiber as rules;
use ultar_hal_pci::virtio::{Queue, Transport, NO_VECTOR};
use ultar_hal_pci::{Device, DmaBuffer, Registers};

/// Longest wait for an answer; a device that does not answer is not driven on (init restarts).
const TIMEOUT: Duration = Duration::from_millis(250);
const CTRL_QUEUE: u16 = 0;
const QUEUE_LEN: u16 = 16;
/// Device configuration: events read, events clear, scanouts.
const CFG_EVENTS_READ: usize = 0;
const CFG_EVENTS_CLEAR: usize = 4;
const CFG_NUM_SCANOUTS: usize = 8;
const EVENT_DISPLAY: u32 = 1;
const PAGE: usize = 4096;

fn other(text: String) -> io::Error {
    io::Error::other(text)
}

pub struct Gpu<'a> {
    ctrl: Queue<'a>,
    /// Page 0: the request, page 1: the answer.
    cmd: DmaBuffer<'a>,
    config: Option<Registers>,
    pub features: u64,
    pub scanouts: u32,
    pub scanout: u32,
    pub preferred: (u32, u32),
    pub edid: Vec<u8>,
    /// Resource shown (0: none), its mode.
    pub resource: u32,
    pub mode: (u32, u32),
    _transport: Transport<'a>,
}

impl<'a> Gpu<'a> {
    /// Negotiates and reads the display; the device is ready afterwards.
    pub fn start(dev: &'a Device) -> io::Result<Gpu<'a>> {
        // memory decode and bus mastering on, the line interrupt off (the driver looks, it is not woken)
        let cmd = dev.config_read(0x04, 2)? as u16;
        dev.set_command(cmd | 1 << 1 | 1 << 2 | 1 << 10)?;
        let transport = Transport::open(dev)?;
        let features = transport.negotiate(rules::F_EDID)?;
        let ctrl = transport.queue(CTRL_QUEUE, QUEUE_LEN, NO_VECTOR)?;
        let config = transport.device_config(12).ok();
        let scanouts = config
            .as_ref()
            .and_then(|c| c.read32(CFG_NUM_SCANOUTS))
            .unwrap_or(1)
            .clamp(1, rules::SCANOUTS_MAX);
        let cmd = dev.dma(2)?;
        transport.ready();
        let mut gpu = Gpu {
            ctrl,
            cmd,
            config,
            features,
            scanouts,
            scanout: 0,
            preferred: rules::FALLBACK_MODE,
            edid: Vec::new(),
            resource: 0,
            mode: (0, 0),
            _transport: transport,
        };
        gpu.read_display(true)?;
        gpu.read_edid()?;
        Ok(gpu)
    }

    /// Sends `request`, waits for an answer of `want` at least `answer_len` bytes long.
    fn run(&mut self, request: &[u8], answer_len: usize, want: u32) -> io::Result<Vec<u8>> {
        if !self.cmd.write_bytes(0, request) || !self.cmd.write_bytes(PAGE, &[0u8; rules::HDR]) {
            return Err(other(format!(
                "anfrage von {} bytes passt nicht",
                request.len()
            )));
        }
        let (req, ans) = (self.cmd.device_address(0), self.cmd.device_address(PAGE));
        self.ctrl.offer_pair(
            (0, req, request.len() as u32, false),
            (1, ans, answer_len as u32, true),
        );
        self.ctrl.kick();
        let start = Instant::now();
        let (id, written) = loop {
            if let Some(used) = self.ctrl.next_used(answer_len as u32)? {
                break used;
            }
            if start.elapsed() > TIMEOUT {
                return Err(other(format!(
                    "keine antwort auf {:#06x} in {} ms",
                    rules::kind(request),
                    TIMEOUT.as_millis()
                )));
            }
            std::thread::yield_now();
        };
        if id != 0 {
            return Err(other(format!("antwort auf eine andere anfrage ({id})")));
        }
        let mut answer = vec![0u8; answer_len];
        self.cmd.read_bytes(PAGE, &mut answer);
        let kind = rules::kind(&answer);
        if kind != want {
            return Err(other(format!(
                "geraet antwortet {kind:#06x} auf {:#06x}",
                rules::kind(request)
            )));
        }
        if (written as usize) < answer_len {
            return Err(other(format!("antwort von {written} bytes ist zu kurz")));
        }
        Ok(answer)
    }

    fn plain(&mut self, request: &[u8]) -> io::Result<()> {
        self.run(request, rules::HDR, rules::RESP_OK_NODATA)
            .map(|_| ())
    }

    /// The host's wish (`choose`: also the first enabled scanout).
    pub fn read_display(&mut self, choose: bool) -> io::Result<()> {
        let a = self.run(
            &rules::get_display_info(),
            rules::DISPLAY_INFO_LEN,
            rules::RESP_OK_DISPLAY_INFO,
        )?;
        if choose {
            self.scanout = (0..self.scanouts)
                .find(|i| rules::display_one(&a, *i).is_some())
                .unwrap_or(0);
        }
        self.preferred = rules::display_one(&a, self.scanout).unwrap_or(rules::FALLBACK_MODE);
        Ok(())
    }

    /// The monitor's EDID where the device offers it (kept empty otherwise).
    pub fn read_edid(&mut self) -> io::Result<()> {
        self.edid.clear();
        if self.features & rules::F_EDID == 0 {
            return Ok(());
        }
        let a = self.run(
            &rules::get_edid(self.scanout),
            rules::EDID_RESP_LEN,
            rules::RESP_OK_EDID,
        )?;
        self.edid = rules::edid_of(&a).unwrap_or_default();
        Ok(())
    }

    /// Shows `mode` from the picture memory `pic` (a new resource; the old one goes once the new
    /// one is shown).
    fn show(&mut self, pic: &DmaBuffer<'_>, mode: (u32, u32)) -> io::Result<()> {
        if !rules::fits(mode, pic.len() as u64) {
            return Err(other(format!(
                "{}x{} passt nicht in den bildspeicher",
                mode.0, mode.1
            )));
        }
        let (old, id) = (self.resource, if self.resource == 1 { 2 } else { 1 });
        self.plain(&rules::create_2d(id, mode))?;
        let bytes = rules::bytes_of(mode) as u32;
        let shown = self
            .plain(&rules::attach_backing(id, pic.device_address(0), bytes))
            .and_then(|()| self.plain(&rules::set_scanout(self.scanout, id, mode)));
        if let Err(e) = shown {
            let _ = self.plain(&rules::unref(id));
            return Err(e);
        }
        if old != 0 {
            self.plain(&rules::unref(old))?;
        }
        self.resource = id;
        self.mode = mode;
        Ok(())
    }

    /// Lines `y..y + rows` to the host and onto the screen.
    fn send(&mut self, y: u32, rows: u32) -> io::Result<()> {
        let (id, width) = (self.resource, self.mode.0);
        self.plain(&rules::transfer(id, width, y, rows))?;
        self.plain(&rules::flush(id, width, y, rows))
    }

    /// The device's "display changed" event: the wish and the EDID are read again. `true`: it came.
    fn display_event(&mut self) -> io::Result<bool> {
        let Some(c) = self.config.as_ref() else {
            return Ok(false);
        };
        if c.read32(CFG_EVENTS_READ).unwrap_or(0) & EVENT_DISPLAY == 0 {
            return Ok(false);
        }
        c.write32(CFG_EVENTS_CLEAR, EVENT_DISPLAY);
        self.read_display(false)?;
        self.read_edid()?;
        Ok(true)
    }
}

impl Screen for Gpu<'_> {
    fn name(&self) -> String {
        format!("virtio-gpu, scanout {} von {}", self.scanout, self.scanouts)
    }
    fn wish(&self) -> (u32, u32) {
        self.preferred
    }
    fn edid(&self) -> &[u8] {
        &self.edid
    }
    fn limit(&self) -> u64 {
        u64::MAX
    }
    fn mode(&self) -> (u32, u32) {
        self.mode
    }
    fn set_mode(&mut self, pic: &DmaBuffer<'_>, mode: (u32, u32)) -> io::Result<()> {
        self.show(pic, mode)
    }
    fn present(&mut self, _pic: &DmaBuffer<'_>, y: u32, rows: u32) -> io::Result<()> {
        if self.resource == 0 {
            return Ok(());
        }
        self.send(y, rows)
    }
    fn changed(&mut self) -> io::Result<bool> {
        self.display_event()
    }
}
