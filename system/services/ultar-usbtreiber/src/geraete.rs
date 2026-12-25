//! The devices at the controller's root ports: address, descriptors, and boot keyboards and mice
//! whose reports go to the kernel as virtual input devices (`/dev/ultar/uinput`). Hubs: `hubs.rs`,
//! network: `netz.rs`, storage: `speicher.rs`, sound, cameras and Bluetooth: `funktionen.rs`;
//! any other device is addressed, named in the log and left alone.

use crate::arena::Ring;
use crate::bluetooth::Bluetooth;
use crate::eingabe::{Inputs, Out};
use crate::kamera::Camera;
use crate::netz::Net;
use crate::speicher::Store;
use crate::ton::Sound;
use crate::xhci::Controller;
use std::io;
use std::time::Duration;
use ultar_hal_linux::uinput::Shape;
use ultar_usbtreiber::hid::{self, Pointer};
use ultar_usbtreiber::hub::{HubInfo, Place};
use ultar_usbtreiber::{
    boot_device, ecm, ep0_packet, input, interfaces, interval, port, port_keep, trb, Boot, Event,
    Interface,
};

/// Failed reports in a row after which an endpoint is left alone.
const ERRORS_MAX: u32 = 8;
/// Configurations of a device looked at for a network function.
const CONFIGS_MAX: u8 = 4;
/// Bytes of a report passed on.
const REPORT_MAX: usize = 64;

fn err(what: &str) -> io::Error {
    io::Error::other(what.to_owned())
}

/// What an interrupt endpoint is for.
pub(crate) enum Kind {
    /// Reports of a boot keyboard or mouse, sent on as events of a virtual input device.
    Input(Boot, Out),
    /// A hub saying that one of its ports changed.
    Hub,
    /// A network adapter saying that its link changed.
    Notify,
    /// Reports of a pointer with absolute coordinates, placed by its report descriptor.
    Tablet(Pointer, Out),
}

pub(crate) struct Endpoint {
    pub(crate) dci: u32,
    pub(crate) ring: Ring,
    pub(crate) buf: usize,
    pub(crate) len: u32,
    pub(crate) kind: Kind,
    pub(crate) last: [u8; 8],
    pub(crate) errors: u32,
}

pub(crate) struct UsbDevice {
    pub(crate) slot: u32,
    pub(crate) place: Place,
    pub(crate) speed: u32,
    pub(crate) out: usize,
    pub(crate) inp: usize,
    pub(crate) buf: usize,
    pub(crate) ep0: Ring,
    pub(crate) eps: Vec<Endpoint>,
    /// What its hub descriptor said, if it is a hub whose ports are served.
    pub(crate) hub: Option<HubInfo>,
    /// Its network function, if it is an adapter this process drives.
    pub(crate) net: Option<Net>,
    /// Its storage function, if this process drives it as a disk of the kernel.
    pub(crate) store: Option<Store>,
    /// Its sound card, if this process serves it behind the kernel's node.
    pub(crate) sound: Option<Sound>,
    /// Its camera, if this process serves it behind the kernel's node.
    pub(crate) camera: Option<Camera>,
    /// Its Bluetooth controller, if this process serves it behind the kernel's node.
    pub(crate) bt: Option<Bluetooth>,
    /// Configurations it offers.
    pub(crate) configs: u8,
}

pub struct Usb<'a> {
    pub c: Controller<'a>,
    pub(crate) devs: Vec<UsbDevice>,
    inputs: Inputs,
    pub reports_in: u64,
    /// A disk was announced over the block bridge; its requests served and failed.
    pub(crate) store_attached: bool,
    pub store_served: (u64, u64),
    /// Slots of hubs whose ports want a look.
    pub(crate) hub_todo: Vec<u32>,
    /// Prefer RNDIS where an adapter offers it and the standard class (`--rndis-zuerst`).
    pub rndis_first: bool,
}

impl Endpoint {
    /// Passes on the report that just arrived (`left`: bytes of the buffer the device did not
    /// fill); `true` if it is a hub asking for a look at its ports.
    fn deliver(&mut self, c: &Controller, net: Option<&mut Net>, left: u32) -> bool {
        let got = (self.len.saturating_sub(left) as usize).min(REPORT_MAX);
        let mut b = [0u8; REPORT_MAX];
        c.a.read(self.buf, &mut b[..got]);
        // the kernel limits the rate of a virtual device: what it refuses is dropped
        match &mut self.kind {
            Kind::Input(boot, out) => {
                let n = got.min(8);
                let events = match boot {
                    Boot::Keyboard => input::keyboard(&self.last, &b[..n]),
                    Boot::Mouse => input::mouse(self.last[0], &b[..n]),
                };
                if n >= 3 {
                    self.last.copy_from_slice(&b[..8]);
                }
                let _ = out.send(&events);
            }
            Kind::Hub => return true,
            Kind::Notify => {
                if let Some(net) = net {
                    net.notice(c, &b[..got.min(16)]);
                }
            }
            Kind::Tablet(pointer, out) => {
                if let Some((events, held)) = hid::events(pointer, self.last[0], &b[..got]) {
                    self.last[0] = held;
                    let _ = out.send(&events);
                }
            }
        }
        false
    }
}

pub(crate) fn known(devs: &[UsbDevice], slot: u32, dci: u32) -> bool {
    let net = |d: &UsbDevice| d.net.as_ref().is_some_and(|n| n.has(dci));
    let iso = |d: &UsbDevice| crate::funktionen::owns(d, dci);
    devs.iter()
        .any(|d| d.slot == slot && (net(d) || iso(d) || d.eps.iter().any(|e| e.dci == dci)))
}

impl<'a> Usb<'a> {
    pub fn new(c: Controller<'a>, inputs: Inputs) -> Usb<'a> {
        Usb {
            c,
            devs: Vec::new(),
            inputs,
            store_attached: false,
            store_served: (0, 0),
            reports_in: 0,
            hub_todo: Vec::new(),
            rndis_first: false,
        }
    }

    pub(crate) fn command(&mut self, param: u64, control: u32) -> Option<Event> {
        let devs = &self.devs;
        self.c.command(&|s, d| known(devs, s, d), param, control)
    }

    pub(crate) fn control(
        &mut self,
        d: &mut UsbDevice,
        req: (u8, u8, u16, u16, u16),
    ) -> Option<usize> {
        let devs = &self.devs;
        self.c
            .control(&|s, e| known(devs, s, e), d.slot, &mut d.ep0, req, d.buf)
    }

    /// Resets the port if it is not enabled yet and acknowledges its changes; the speed of the device.
    fn enable_port(&mut self, p: u32) -> Option<u32> {
        let sc = self.c.portsc(p);
        if !port(sc).connected {
            return None;
        }
        if !port(sc).enabled {
            self.c.set_portsc(p, port_keep(sc) | 1 << 4);
            self.c.until(500, |c| c.portsc(p) & (1 << 21 | 2) != 0);
            std::thread::sleep(Duration::from_millis(20));
        }
        let sc = self.c.portsc(p);
        self.c.set_portsc(p, port_keep(sc) | 0x7f << 17);
        port(sc).enabled.then_some(port(sc).speed)
    }

    /// Every port once (start), then whenever the controller reports a change.
    pub fn scan(&mut self) {
        self.c.changed = (1..=self.c.ports).collect();
        self.ports();
    }

    pub fn ports(&mut self) {
        for p in std::mem::take(&mut self.c.changed) {
            let sc = self.c.portsc(p);
            self.c.set_portsc(p, port_keep(sc) | 0x7f << 17);
            let has = self.devs.iter().any(|d| d.place.root == p);
            match (port(sc).connected, has) {
                (false, true) => self.detach_under(&Place::root(p)),
                (true, false) => match self.enable_port(p) {
                    Some(speed) => self.attach(Place::root(p), speed),
                    None => ultar_hal_pci::meldung!(
                        "usbtreiber: anschluss {p}: geraet meldet sich nicht"
                    ),
                },
                _ => {}
            }
        }
    }

    /// Attaches the device at `place` and says in the log what it is.
    pub(crate) fn attach(&mut self, place: Place, speed: u32) {
        match self.attach_at(place, speed) {
            Ok(what) => ultar_hal_pci::meldung!("usbtreiber: anschluss {}: {what}", place.name()),
            Err(e) => ultar_hal_pci::meldung!("usbtreiber: anschluss {}: {e}", place.name()),
        }
    }

    fn attach_at(&mut self, place: Place, speed: u32) -> io::Result<String> {
        let slot = self
            .command(0, trb::ENABLE_SLOT << 10)
            .map(|e| e.slot())
            .filter(|s| (1..=self.c.max_slots).contains(s));
        let slot = slot.ok_or_else(|| err("kein slot"))?;
        let pages = (|| {
            Ok::<_, io::Error>((
                self.c.a.page()?,
                self.c.a.page()?,
                self.c.a.page()?,
                Ring::new(&mut self.c.a)?,
            ))
        })();
        let Ok((out, inp, buf, ep0)) = pages else {
            self.command(0, trb::DISABLE_SLOT << 10 | slot << 24);
            return Err(err("kein DMA-Speicher"));
        };
        let mut d = UsbDevice {
            slot,
            place,
            speed,
            out,
            inp,
            buf,
            ep0,
            eps: Vec::new(),
            hub: None,
            net: None,
            store: None,
            sound: None,
            camera: None,
            bt: None,
            configs: 1,
        };
        match self.enumerate(&mut d, speed) {
            Ok(what) => {
                if d.hub.is_some() {
                    self.hub_todo.push(d.slot);
                }
                self.devs.push(d);
                Ok(what)
            }
            Err(e) => {
                self.discard(d);
                Err(e)
            }
        }
    }

    pub(crate) fn ictx(&self, base: usize, idx: usize) -> usize {
        base + idx * self.c.ctx
    }

    /// Gives the device its address and reads its device descriptor: `vendor:product`.
    fn address(&mut self, d: &mut UsbDevice, speed: u32) -> io::Result<String> {
        let a = &self.c.a;
        a.w64(self.c.dcbaa + d.slot as usize * 8, a.addr(d.out));
        a.w32(d.inp + 4, 0b11);
        let (sc, e0) = (self.ictx(d.inp, 1), self.ictx(d.inp, 2));
        a.w32(sc, 1 << 27 | speed << 20 | d.place.route & 0xf_ffff);
        a.w32(sc + 4, d.place.root << 16);
        a.w32(sc + 8, d.place.tt_slot | d.place.tt_port << 8);
        let packet = ep0_packet(speed);
        a.w32(e0 + 4, 3 << 1 | 4 << 3 | packet << 16);
        a.w64(e0 + 8, a.addr(d.ep0.page) | 1);
        a.w32(e0 + 16, 8);
        self.command(self.c.a.addr(d.inp), trb::ADDRESS << 10 | d.slot << 24)
            .ok_or_else(|| err("adresse vergeben fehlgeschlagen"))?;
        std::thread::sleep(Duration::from_millis(10));
        let mut head = [0u8; 18];
        self.control(d, (0x80, 6, 0x0100, 0, 8))
            .ok_or_else(|| err("geraetebeschreibung fehlt"))?;
        self.c.a.read(d.buf, &mut head[..8]);
        let real = head[7] as u32;
        if speed <= 2 && real != packet && matches!(real, 8 | 16 | 32 | 64) {
            self.c.a.zero(d.inp);
            self.c.a.w32(d.inp + 4, 0b10);
            self.c.a.w32(e0 + 4, 3 << 1 | 4 << 3 | real << 16);
            self.command(self.c.a.addr(d.inp), trb::EVAL_CTX << 10 | d.slot << 24);
        }
        self.control(d, (0x80, 6, 0x0100, 0, 18))
            .filter(|n| *n >= 12)
            .ok_or_else(|| err("geraetebeschreibung fehlt"))?;
        self.c.a.read(d.buf, &mut head);
        d.configs = head[17].max(1);
        let id = |at: usize| u16::from_le_bytes([head[at], head[at + 1]]);
        Ok(format!("{:04x}:{:04x}", id(8), id(10)))
    }

    /// Address, descriptors, configuration; binds the boot devices among its interfaces and
    /// starts a hub.
    fn enumerate(&mut self, d: &mut UsbDevice, speed: u32) -> io::Result<String> {
        let mut what = self.address(d, speed)?;
        let cd = self.configuration(d)?;
        let ifs = interfaces(&cd);
        self.control(d, (0x00, 9, cd[5] as u16, 0, 0))
            .ok_or_else(|| err("konfiguration setzen fehlgeschlagen"))?;
        for i in &ifs {
            let Some((kind, addr, packet, b_interval)) = boot_device(i) else {
                continue;
            };
            self.bind(d, i, (kind, addr, packet, b_interval))?;
            what = format!(
                "{} {what}",
                if kind == Boot::Keyboard {
                    "tastatur"
                } else {
                    "maus"
                }
            );
        }
        for i in &ifs {
            if self.tablet_start(d, i)? {
                what = format!("tablett {what}");
            }
        }
        if let Some(n) = self.hub_start(d, &ifs)? {
            what = format!("hub mit {n} anschluessen {what}");
        }
        if let Some(net) = self.net_start(d, &cd)? {
            what = format!("{net} {what}");
        }
        if let Some(store) = self.store_start(d, &ifs)? {
            what = format!("{store} {what}");
        }
        if let Some(sound) = self.sound_attach(d, &cd) {
            what = format!("{sound} {what}");
        }
        if let Some(camera) = self.camera_attach(d, &cd) {
            what = format!("{camera} {what}");
        }
        if let Some(bt) = self.bt_start(d, &cd)? {
            what = format!("{bt} {what}");
        }
        let served = d.net.is_some() || d.store.is_some() || crate::funktionen::any(d);
        if d.eps.is_empty() && !served {
            what = format!(
                "{what} (klasse {:02x?}, kein treiber in diesem prozess)",
                ifs.iter().map(|i| i.class).collect::<Vec<_>>()
            );
        }
        Ok(what)
    }

    /// The configuration to use: the first one, or another one if that has the network function
    /// this driver prefers (an adapter that speaks the standard class and a vendor's protocol is
    /// driven by the standard).
    fn configuration(&mut self, d: &mut UsbDevice) -> io::Result<Vec<u8>> {
        let mut all = vec![self.config_descriptor(d, 0)?];
        for i in 1..d.configs.min(CONFIGS_MAX) {
            if let Ok(cd) = self.config_descriptor(d, i) {
                all.push(cd);
            }
        }
        let pick = ecm::choose(&all, self.rndis_first);
        Ok(all.swap_remove(pick))
    }

    /// The configuration descriptor number `index` with everything that belongs to it.
    fn config_descriptor(&mut self, d: &mut UsbDevice, index: u8) -> io::Result<Vec<u8>> {
        let missing = || err("konfiguration fehlt");
        let get = 0x0200 | index as u16;
        self.control(d, (0x80, 6, get, 0, 9))
            .filter(|n| *n >= 9)
            .ok_or_else(missing)?;
        let mut head = [0u8; 9];
        self.c.a.read(d.buf, &mut head);
        let total = u16::from_le_bytes([head[2], head[3]]).clamp(9, 4096);
        let got = self
            .control(d, (0x80, 6, get, 0, total))
            .filter(|n| *n >= 9)
            .ok_or_else(missing)?;
        let mut cd = vec![0u8; got.min(total as usize)];
        self.c.a.read(d.buf, &mut cd);
        Ok(cd)
    }

    /// The input context that adds the endpoint `dci` of type `kind` (7: interrupt in, 6: bulk in,
    /// 2: bulk out) to the device's configuration;
    /// for a hub also what the slot says about it (hub bit, ports, think time of its translator).
    pub(crate) fn endpoint_context(
        &self,
        d: &UsbDevice,
        (dci, ring, interval, mp, kind): (u32, usize, u32, u32, u32),
        hub: Option<HubInfo>,
    ) {
        let a = &self.c.a;
        a.zero(d.inp);
        a.w32(d.inp + 4, 1 | 1 << dci);
        let sc = self.ictx(d.inp, 1);
        for w in 0..4 {
            a.w32(sc + w * 4, a.r32(d.out + w * 4));
        }
        let entries = dci.max((a.r32(d.out) >> 27) & 0x1f);
        a.w32(sc, a.r32(sc) & !(0x1f << 27) | entries << 27);
        if let Some(h) = hub {
            a.w32(sc, a.r32(sc) | 1 << 26);
            a.w32(sc + 4, a.r32(sc + 4) & 0x00ff_ffff | h.ports << 24);
            a.w32(sc + 8, a.r32(sc + 8) & !(3 << 16) | h.think << 16);
        }
        let ec = self.ictx(d.inp, dci as usize + 1);
        a.w32(ec, interval << 16);
        a.w64(ec + 8, a.addr(ring) | 1);
        if kind == 1 || kind == 5 {
            // isochronous: no error retries, high-speed packets per microframe as Max Burst, the
            // payload of one service interval (without it some controllers grant no bandwidth)
            let (packet, mult) = (mp & 0x7ff, mp >> 11 & 3);
            a.w32(ec + 4, kind << 3 | mult << 8 | packet << 16);
            let esit = packet * (mult + 1);
            return a.w32(ec + 16, esit << 16 | esit);
        }
        a.w32(ec + 4, 3 << 1 | kind << 3 | mp << 16);
        // periodic: payload per interval and a short report; bulk: an average frame
        a.w32(
            ec + 16,
            if kind == 7 {
                mp << 16 | mp.min(8)
            } else {
                1024
            },
        );
    }

    /// Adds the interrupt-IN endpoint `(address, packet, interval)` and creates the input device its
    /// reports go to: `(context index, ring, buffer, device)`; `None` if the endpoint is in use.
    pub(crate) fn input_endpoint(
        &mut self,
        d: &mut UsbDevice,
        (addr, packet, b_interval): (u8, u16, u8),
        shape: Shape,
        name: &str,
    ) -> io::Result<Option<(u32, Ring, usize, Out)>> {
        let dci = (addr as u32 & 0xf) * 2 + 1;
        if d.eps.iter().any(|e| e.dci == dci) {
            return Ok(None);
        }
        let (ring, buf) = (Ring::new(&mut self.c.a)?, self.c.a.page()?);
        let spec = (
            dci,
            ring.page,
            interval(d.speed, b_interval),
            packet as u32,
            7,
        );
        self.endpoint_context(d, spec, None);
        let done = self
            .command(self.c.a.addr(d.inp), trb::CONFIG_EP << 10 | d.slot << 24)
            .is_some();
        let out = done.then(|| self.inputs.create(shape, name));
        let Some(Ok(out)) = out else {
            self.c.a.release(ring.page);
            self.c.a.release(buf);
            return Err(err(if done {
                "eingabegeraet anlegen fehlgeschlagen"
            } else {
                "endpunkt einrichten fehlgeschlagen"
            }));
        };
        Ok(Some((dci, ring, buf, out)))
    }

    /// Binds a boot keyboard or mouse: endpoint, input device, boot protocol, first report.
    fn bind(
        &mut self,
        d: &mut UsbDevice,
        i: &Interface,
        (kind, addr, packet, b_interval): (Boot, u8, u16, u8),
    ) -> io::Result<()> {
        let (shape, name) = match kind {
            Boot::Keyboard => (Shape::Keyboard, "USB-Tastatur (Treiberprozess)"),
            Boot::Mouse => (Shape::Mouse, "USB-Maus (Treiberprozess)"),
        };
        let made = self.input_endpoint(d, (addr, packet, b_interval), shape, name)?;
        let Some((dci, ring, buf, out)) = made else {
            return Ok(());
        };
        self.control(d, (0x21, 0x0b, 0, i.number as u16, 0));
        self.control(d, (0x21, 0x0a, 0, i.number as u16, 0));
        let ep = Endpoint {
            dci,
            ring,
            buf,
            len: (packet as u32).min(8),
            kind: Kind::Input(kind, out),
            last: [0; 8],
            errors: 0,
        };
        self.add_endpoint(d, ep);
        Ok(())
    }

    /// Queues the first transfer of an interrupt endpoint and keeps it with its device.
    pub(crate) fn add_endpoint(&mut self, d: &mut UsbDevice, mut ep: Endpoint) {
        ep.ring
            .push(&self.c.a, trb::normal(self.c.a.addr(ep.buf), ep.len));
        self.c.doorbell(d.slot, ep.dci);
        d.eps.push(ep);
    }

    /// The reports the controller completed: events to the kernel, the buffer queued again.
    pub fn reports(&mut self) {
        while let Some(e) = self.c.reports.pop_front() {
            let Some(d) = self.devs.iter_mut().find(|d| d.slot == e.slot()) else {
                continue;
            };
            let slot = d.slot;
            if let Some(net) = d.net.as_mut().filter(|n| n.has(e.ep())) {
                net.done(&mut self.c, slot, &e);
                continue;
            }
            if crate::funktionen::done(d, &mut self.c, &e) {
                continue;
            }
            let Some(ep) = d.eps.iter_mut().find(|p| p.dci == e.ep()) else {
                continue;
            };
            if e.ok() {
                if ep.deliver(&self.c, d.net.as_mut(), e.left()) {
                    self.hub_todo.push(slot);
                }
                ep.errors = 0;
                self.reports_in += 1;
            } else {
                ep.errors += 1;
                if ep.errors > ERRORS_MAX {
                    ultar_hal_pci::meldung!(
                        "usbtreiber: slot {slot} endpunkt {}: {ERRORS_MAX} fehler in folge, ruht",
                        ep.dci
                    );
                    continue;
                }
                // reports of other endpoints that come meanwhile stay queued for this loop
                self.c.reset_endpoint(&|_, _| true, slot, ep.dci, &ep.ring);
            }
            ep.ring
                .push(&self.c.a, trb::normal(self.c.a.addr(ep.buf), ep.len));
            self.c.doorbell(slot, ep.dci);
        }
    }

    /// Removes the device at `place` and everything behind it.
    pub(crate) fn detach_under(&mut self, place: &Place) {
        while let Some(i) = self.devs.iter().position(|d| d.place.below(place)) {
            let d = self.devs.swap_remove(i);
            ultar_hal_pci::meldung!(
                "usbtreiber: anschluss {}: geraet weg (slot {})",
                d.place.name(),
                d.slot
            );
            self.hub_todo.retain(|s| *s != d.slot);
            self.discard(d);
        }
    }

    /// Gives the slot and the pages back; the input devices go with the endpoints.
    fn discard(&mut self, d: UsbDevice) {
        if d.net.is_some() {
            let _ = self.c.dev.net_link(false, 0);
        }
        if d.store.is_some() && self.store_attached {
            // the kernel unmounts what was on it; the next stick is a new disk
            self.store_attached = false;
            let _ = self.c.dev.blk_detach();
        }
        let functions = self.functions_gone(&d);
        self.command(0, trb::DISABLE_SLOT << 10 | d.slot << 24);
        self.c.a.w64(self.c.dcbaa + d.slot as usize * 8, 0);
        for page in [d.out, d.inp, d.buf, d.ep0.page]
            .into_iter()
            .chain(d.eps.iter().flat_map(|e| [e.ring.page, e.buf]))
            .chain(d.net.iter().flat_map(|n| n.pages()))
            .chain(d.store.iter().flat_map(|s| s.pages()))
            .chain(functions)
        {
            self.c.a.release(page);
        }
    }

    pub fn devices(&self) -> usize {
        self.devs.len()
    }
}
