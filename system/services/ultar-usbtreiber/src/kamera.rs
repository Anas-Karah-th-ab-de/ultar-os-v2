//! A USB camera (USB Video Class: MJPEG, else YUY2 or NV12) behind the controller. Its node stays in the kernel
//! (`/dev/ultar/kamera`, `kamera-voll`) behind the camera bridge of the device handle
//! (`UPCI_CAM_*`); this process negotiates the stream, receives the isochronous or bulk payloads, puts the
//! pictures together (`ultar_uvc`, shared with the kernel's driver) and hands each finished one to the kernel. One
//! camera per controller is served (the bridge has one place).
//!
//! * Plugged in: only the descriptors are read and the camera is announced.
//! * While a program holds the node: probe and commit at 15 pictures a second, the alternate
//!   setting that carries the payload the camera asked for, [`TDS`] transfers queued; only every
//!   [`IRQ_EVERY`]th one raises an interrupt (the others are seen with it).
//! * The program asks for the other picture size (call or photo): the stream starts again.

use crate::arena::{Ring, PAGE};
use crate::geraete::{known, Usb, UsbDevice};
use crate::xhci::Controller;
use std::collections::VecDeque;
use std::io;
use ultar_hal_pci::Wanted;
use ultar_usbtreiber::uvc::{self, Alt, Frames, Layout, Payload};
use ultar_usbtreiber::{iso_interval, trb, Event};

/// Isochronous transfer block and its flags: interrupt on completion, on a short packet, block
/// the interrupt of the event, start as soon as possible.
const TRB_ISOCH: u32 = 5;
/// Transfer block of a bulk endpoint, and the endpoint types isochronous IN and bulk IN.
const TRB_NORMAL: u32 = 1;
const ISO_IN: u32 = 5;
const BULK_IN: u32 = 6;
const IOC: u32 = 1 << 5;
const ISP: u32 = 1 << 2;
const BEI: u32 = 1 << 9;
const SIA: u32 = 1 << 31;
/// Transfers queued while streaming (at high speed with a packet every microframe: 8 ms).
const TDS: usize = 64;
/// One transfer in this many raises an interrupt.
const IRQ_EVERY: usize = 8;
/// Ring underrun or overrun: the ring ran empty before its blocks were queued again.
const OVERRUN: u32 = 15;
const UNDERRUN: u32 = 14;

/// A running stream.
struct Stream {
    alt: Alt,
    dci: u32,
    ring: Ring,
    /// What it was started for.
    wanted: Wanted,
    pages: Vec<usize>,
    /// Bytes of one transfer and its place in the pages.
    td: usize,
    room: usize,
    inflight: VecDeque<(u64, usize)>,
    /// Of a bulk endpoint: the payload that arrives.
    payload: Option<Payload>,
    /// Transfers completed, lost or with an error.
    seen: [u32; 2],
}

impl Stream {
    fn place(&self, i: usize) -> usize {
        let per_page = PAGE / self.room;
        self.pages[i / per_page] + i % per_page * self.room
    }

    fn arm(&mut self, c: &Controller, i: usize) {
        let burst = u32::from(self.alt.mps >> 11 & 3);
        // (a bulk payload ends with any transfer: each one is reported)
        let quiet = if self.alt.bulk || (i + 1).is_multiple_of(IRQ_EVERY) {
            0
        } else {
            BEI
        };
        let kind = if self.alt.bulk {
            TRB_NORMAL << 10
        } else {
            TRB_ISOCH << 10 | burst << 16 | SIA
        };
        let control = kind | IOC | ISP | quiet;
        let at = c.a.addr(self.place(i));
        let t = self.ring.push(&c.a, (at, self.td as u32, control));
        self.inflight.push_back((t, i));
    }
}

pub(crate) struct Camera {
    layout: Layout,
    stream: Option<Stream>,
    frames: Frames,
    /// Starting failed for this wish: not tried again before it changes.
    refused: Option<Wanted>,
}

impl Camera {
    pub(crate) fn has(&self, dci: u32) -> bool {
        self.stream.as_ref().is_some_and(|s| s.dci == dci)
    }

    pub(crate) fn pages(&self) -> Vec<usize> {
        let of = |s: &Stream| {
            s.pages
                .iter()
                .copied()
                .chain([s.ring.page])
                .collect::<Vec<_>>()
        };
        self.stream.iter().flat_map(of).collect()
    }

    /// A transfer of the stream ended: take its payload and queue it again.
    pub(crate) fn done(&mut self, c: &Controller, slot: u32, e: &Event) {
        let Some(s) = self.stream.as_mut() else {
            return;
        };
        let Some(at) = s.inflight.iter().position(|t| t.0 == e.param) else {
            if matches!(e.code(), UNDERRUN | OVERRUN) {
                s.seen[1] += 1;
                self.frames.put(&[], false);
                c.doorbell(slot, s.dci);
            }
            return;
        };
        // blocks before it ended without a report of their own (missed service): a piece is lost
        for k in 0..=at {
            let Some((_, i)) = s.inflight.pop_front() else {
                break;
            };
            let ok = k == at && e.ok();
            s.seen[usize::from(!ok)] += 1;
            let (mut payload, mut read) = (Vec::new(), false);
            if ok {
                let n = s.td.saturating_sub(e.left() as usize);
                payload = vec![0u8; n];
                read = c.a.read(s.place(i), &mut payload);
            }
            match s.payload.as_mut() {
                Some(p) => p.add(&payload, payload.len() < s.td, read, &mut self.frames),
                None => self.frames.put(&payload, read),
            }
            s.arm(c, i);
        }
        c.doorbell(slot, s.dci);
    }
}

impl Usb<'_> {
    /// Announces the camera of the configuration `cd`, if it has one: what to say in the log.
    pub(crate) fn camera_attach(&mut self, d: &mut UsbDevice, cd: &[u8]) -> Option<String> {
        let layout = uvc::layout(cd)?;
        if self.devs.iter().any(|o| o.camera.is_some()) {
            return Some("kamera (eine zweite wird nicht bedient)".into());
        }
        let small = (layout.frame.1, layout.frame.2);
        let full = (layout.full.1, layout.full.2);
        let kind = layout.kind.name();
        if let Err(e) = self.c.dev.cam_attach(small, full) {
            return Some(format!("kamera (nicht angemeldet: {e})"));
        }
        d.camera = Some(Camera {
            layout,
            stream: None,
            frames: Frames::default(),
            refused: None,
        });
        Some(format!(
            "kamera {}x{} (voll {}x{}, {kind})",
            small.0, small.1, full.0, full.1
        ))
    }

    /// Starts, restarts or stops the stream as a program opens, changes or closes the node;
    /// hands finished pictures to the kernel.
    pub fn camera(&mut self) {
        let Some(i) = self.devs.iter().position(|d| d.camera.is_some()) else {
            return;
        };
        let want = self.c.dev.cam_state().unwrap_or(Wanted::Nothing);
        let (running, refused) = match self.devs[i].camera.as_ref() {
            Some(cam) => (cam.stream.as_ref().map(|s| s.wanted), cam.refused),
            None => return,
        };
        let now = running.unwrap_or(Wanted::Nothing);
        if want != now && refused != Some(want) {
            let mut d = self.devs.swap_remove(i);
            if running.is_some() {
                self.camera_stop(&mut d);
            }
            if want != Wanted::Nothing {
                self.camera_start(&mut d, want);
            }
            self.devs.push(d);
            let devs = &self.devs;
            self.c.reclaim(&|s, e| known(devs, s, e));
        }
        let Some(cam) = self.devs.iter_mut().find_map(|d| d.camera.as_mut()) else {
            return;
        };
        if want == Wanted::Nothing {
            cam.refused = None;
        }
        const _: () = assert!(uvc::PICTURE_MAX == ultar_hal_pci::MAX_PICTURE);
        if let Some(pic) = cam.frames.ready.take() {
            if let Err(e) = self.c.dev.cam_deliver(&pic) {
                ultar_hal_pci::meldung!("usbtreiber: kamera: bild abgelehnt: {e}");
            }
        }
    }

    fn camera_start(&mut self, d: &mut UsbDevice, want: Wanted) {
        let Some(mut l) = d.camera.as_ref().map(|c| c.layout.clone()) else {
            return;
        };
        if want == Wanted::Full {
            l.frame = l.full;
        }
        let started = self.camera_stream(d, &l, want);
        let Some(cam) = d.camera.as_mut() else { return };
        match started {
            Ok(mut s) => {
                cam.frames.begin(l.kind, (l.frame.1, l.frame.2));
                for i in 0..TDS {
                    s.arm(&self.c, i);
                }
                self.c.doorbell(d.slot, s.dci);
                ultar_hal_pci::meldung!(
                    "usbtreiber: kamera laeuft: {}x{} {}, einstellung {} ({} byte je intervall)",
                    l.frame.1,
                    l.frame.2,
                    l.kind.name(),
                    s.alt.alt,
                    s.alt.payload()
                );
                cam.stream = Some(s);
            }
            Err(e) => {
                ultar_hal_pci::meldung!("usbtreiber: kamera: {e}");
                cam.refused = Some(want);
            }
        }
    }

    /// Probe and commit, then the first alternate setting that carries the payload and that the
    /// controller grants.
    fn camera_stream(&mut self, d: &mut UsbDevice, l: &Layout, want: Wanted) -> io::Result<Stream> {
        let payload = self
            .camera_negotiate(d, l)
            .ok_or_else(|| io::Error::other("probe/commit abgelehnt"))?;
        for alt in uvc::alt_order(&l.alts, payload) {
            let dci = (alt.ep as u32 & 0xf) * 2 + 1;
            let td = if alt.bulk {
                PAGE
            } else {
                alt.payload().clamp(1, PAGE)
            };
            let room = td.next_power_of_two().min(PAGE);
            let ring = Ring::new(&mut self.c.a)?;
            let mut s = Stream {
                alt,
                dci,
                ring,
                wanted: want,
                pages: Vec::new(),
                td,
                room,
                inflight: VecDeque::new(),
                payload: alt.bulk.then(|| Payload::new(payload)),
                seen: [0; 2],
            };
            for _ in 0..TDS.div_ceil(PAGE / room) {
                match self.c.a.page() {
                    Ok(p) => s.pages.push(p),
                    Err(e) => {
                        self.release_stream(&s);
                        return Err(e);
                    }
                }
            }
            let iso = (iso_interval(d.speed, alt.interval), ISO_IN);
            let (iv, kind) = if alt.bulk { (0, BULK_IN) } else { iso };
            self.endpoint_context(d, (dci, s.ring.page, iv, alt.mps as u32, kind), None);
            let addr = self.c.a.addr(d.inp);
            if self
                .command(addr, trb::CONFIG_EP << 10 | d.slot << 24)
                .is_none()
            {
                self.release_stream(&s);
                continue;
            }
            // (a bulk camera has only setting 0, and that is selected)
            let chosen = alt.bulk && alt.alt == 0
                || self
                    .control(d, (0x01, 11, alt.alt as u16, l.vs as u16, 0))
                    .is_some();
            if !chosen {
                self.drop_endpoint(d, dci);
                self.release_stream(&s);
                continue;
            }
            return Ok(s);
        }
        Err(io::Error::other("keine einstellung traegt den strom"))
    }

    /// VS_PROBE (set, get) and VS_COMMIT: the payload per interval the camera needs. Before that
    /// alternate setting 0 is selected, though it is the one there is: some cameras refuse every
    /// video request until they got a SET_INTERFACE (the XBox Live Vision Cam, everything built
    /// with TinyUSB). Whether they take it does not matter: one with a single setting may refuse it.
    fn camera_negotiate(&mut self, d: &mut UsbDevice, l: &Layout) -> Option<usize> {
        let len = uvc::probe_len(l.uvc);
        let p = uvc::probe(len, l.format, l.frame.0);
        let (n, vs) = (len as u16, l.vs as u16);
        self.control(d, (0x01, 11, 0, vs, 0));
        self.c.a.write(d.buf, &p);
        self.control(d, (0x21, uvc::SET_CUR, uvc::VS_PROBE << 8, vs, n))?;
        self.control(d, (0xA1, uvc::GET_CUR, uvc::VS_PROBE << 8, vs, n))?;
        let mut got = vec![0u8; len];
        self.c.a.read(d.buf, &mut got);
        // commit what the camera answered
        self.c.a.write(d.buf, &got);
        self.control(d, (0x21, uvc::SET_CUR, uvc::VS_COMMIT << 8, vs, n))?;
        Some(uvc::max_payload(&got))
    }

    fn camera_stop(&mut self, d: &mut UsbDevice) {
        let Some(cam) = d.camera.as_mut() else { return };
        let Some(s) = cam.stream.take() else { return };
        let k = cam.frames.counts;
        cam.frames.reset();
        ultar_hal_pci::meldung!(
            "usbtreiber: kamera steht: {} uebertragungen, {} verloren oder mit fehler; {} byte, {} bilder, {} verworfen",
            s.seen[0], s.seen[1], k[0], k[1], k[2]
        );
        let vs = cam.layout.vs as u16;
        self.drop_endpoint(d, s.dci);
        if s.alt.bulk {
            // it stops at the endpoint's CLEAR_FEATURE(ENDPOINT_HALT) (UVC 1.1 §4.3.1.1)
            self.control(d, (0x02, 1, 0, u16::from(s.alt.ep), 0));
        } else {
            self.control(d, (0x01, 11, 0, vs, 0));
        }
        self.release_stream(&s);
    }

    fn release_stream(&mut self, s: &Stream) {
        for page in s.pages.iter().copied().chain([s.ring.page]) {
            self.c.a.release(page);
        }
    }
}
