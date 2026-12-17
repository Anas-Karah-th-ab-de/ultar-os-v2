//! The devices at the controller's root ports: address, descriptors, and boot keyboards and mice
//! whose reports go to the kernel as virtual input devices (`/dev/ultar/uinput`). Hubs, storage,
//! sound, cameras and network adapters are not driven here yet – such a device is addressed, named
//! in the log and left alone.

use crate::arena::Ring;
use crate::xhci::Controller;
use std::io;
use std::path::PathBuf;
use std::time::Duration;
use ultar_hal_linux::uinput::{Shape, VirtualInput};
use ultar_usbtreiber::{
    boot_device, ep0_packet, input, interfaces, interval, port, port_keep, trb, Boot, Event,
    Interface,
};

/// Failed reports in a row after which an endpoint is left alone.
const ERRORS_MAX: u32 = 8;

fn err(what: &str) -> io::Error {
    io::Error::other(what.to_owned())
}

struct Endpoint {
    dci: u32,
    ring: Ring,
    buf: usize,
    len: u32,
    kind: Boot,
    last: [u8; 8],
    errors: u32,
    out: VirtualInput,
}

struct UsbDevice {
    slot: u32,
    port: u32,
    out: usize,
    inp: usize,
    buf: usize,
    ep0: Ring,
    eps: Vec<Endpoint>,
}

pub struct Usb<'a> {
    pub c: Controller<'a>,
    devs: Vec<UsbDevice>,
    uinput: PathBuf,
    pub reports_in: u64,
}

fn known(devs: &[UsbDevice], slot: u32, dci: u32) -> bool {
    devs.iter()
        .any(|d| d.slot == slot && d.eps.iter().any(|e| e.dci == dci))
}

impl<'a> Usb<'a> {
    pub fn new(c: Controller<'a>, uinput: PathBuf) -> Usb<'a> {
        Usb {
            c,
            devs: Vec::new(),
            uinput,
            reports_in: 0,
        }
    }

    fn command(&mut self, param: u64, control: u32) -> Option<Event> {
        let devs = &self.devs;
        self.c.command(&|s, d| known(devs, s, d), param, control)
    }

    fn control(&mut self, d: &mut UsbDevice, req: (u8, u8, u16, u16, u16)) -> Option<usize> {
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
            let has = self.devs.iter().any(|d| d.port == p);
            match (port(sc).connected, has) {
                (false, true) => self.detach(p),
                (true, false) => match self.attach(p) {
                    Ok(what) => eprintln!("usbtreiber: anschluss {p}: {what}"),
                    Err(e) => eprintln!("usbtreiber: anschluss {p}: {e}"),
                },
                _ => {}
            }
        }
    }

    fn attach(&mut self, p: u32) -> io::Result<String> {
        let speed = self
            .enable_port(p)
            .ok_or_else(|| err("geraet meldet sich nicht"))?;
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
            port: p,
            out,
            inp,
            buf,
            ep0,
            eps: Vec::new(),
        };
        match self.enumerate(&mut d, speed) {
            Ok(what) => {
                self.devs.push(d);
                Ok(what)
            }
            Err(e) => {
                self.discard(d);
                Err(e)
            }
        }
    }

    fn ictx(&self, base: usize, idx: usize) -> usize {
        base + idx * self.c.ctx
    }

    /// Address, descriptors, configuration; binds the boot devices among its interfaces.
    fn enumerate(&mut self, d: &mut UsbDevice, speed: u32) -> io::Result<String> {
        let a = &self.c.a;
        a.w64(self.c.dcbaa + d.slot as usize * 8, a.addr(d.out));
        a.w32(d.inp + 4, 0b11);
        let (sc, e0) = (self.ictx(d.inp, 1), self.ictx(d.inp, 2));
        a.w32(sc, 1 << 27 | speed << 20);
        a.w32(sc + 4, d.port << 16);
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
        let mut what = format!(
            "{:04x}:{:04x}",
            u16::from_le_bytes([head[8], head[9]]),
            u16::from_le_bytes([head[10], head[11]])
        );
        let (value, ifs) = self.configuration(d)?;
        self.control(d, (0x00, 9, value as u16, 0, 0))
            .ok_or_else(|| err("konfiguration setzen fehlgeschlagen"))?;
        for i in &ifs {
            let Some((kind, addr, packet, b_interval)) = boot_device(i) else {
                continue;
            };
            self.bind(d, speed, i, (kind, addr, packet, b_interval))?;
            what = format!(
                "{} {what}",
                if kind == Boot::Keyboard {
                    "tastatur"
                } else {
                    "maus"
                }
            );
        }
        if d.eps.is_empty() {
            what = format!(
                "{what} (klasse {:02x?}, kein treiber in diesem prozess)",
                ifs.iter().map(|i| i.class).collect::<Vec<_>>()
            );
        }
        Ok(what)
    }

    /// The first configuration: its value and interfaces.
    fn configuration(&mut self, d: &mut UsbDevice) -> io::Result<(u8, Vec<Interface>)> {
        let missing = || err("konfiguration fehlt");
        self.control(d, (0x80, 6, 0x0200, 0, 9))
            .filter(|n| *n >= 9)
            .ok_or_else(missing)?;
        let mut head = [0u8; 9];
        self.c.a.read(d.buf, &mut head);
        let total = u16::from_le_bytes([head[2], head[3]]).clamp(9, 4096);
        let got = self
            .control(d, (0x80, 6, 0x0200, 0, total))
            .ok_or_else(missing)?;
        let mut cd = vec![0u8; got.min(total as usize)];
        self.c.a.read(d.buf, &mut cd);
        Ok((head[5], interfaces(&cd)))
    }

    /// The input context that adds the interrupt endpoint `dci` to the device's configuration.
    fn endpoint_context(&self, d: &UsbDevice, dci: u32, ring: usize, interval: u32, mp: u32) {
        let a = &self.c.a;
        a.zero(d.inp);
        a.w32(d.inp + 4, 1 | 1 << dci);
        let sc = self.ictx(d.inp, 1);
        for w in 0..4 {
            a.w32(sc + w * 4, a.r32(d.out + w * 4));
        }
        let entries = dci.max((a.r32(d.out) >> 27) & 0x1f);
        a.w32(sc, a.r32(sc) & !(0x1f << 27) | entries << 27);
        let ec = self.ictx(d.inp, dci as usize + 1);
        a.w32(ec, interval << 16);
        a.w32(ec + 4, 3 << 1 | 7 << 3 | mp << 16);
        a.w64(ec + 8, a.addr(ring) | 1);
        a.w32(ec + 16, mp << 16 | mp.min(8));
    }

    /// Adds the report endpoint, sets the boot protocol, creates the input device, queues the first report.
    fn bind(
        &mut self,
        d: &mut UsbDevice,
        speed: u32,
        i: &Interface,
        (kind, addr, packet, b_interval): (Boot, u8, u16, u8),
    ) -> io::Result<()> {
        let dci = (addr as u32 & 0xf) * 2 + 1;
        if d.eps.iter().any(|e| e.dci == dci) {
            return Ok(());
        }
        let (ring, buf) = (Ring::new(&mut self.c.a)?, self.c.a.page()?);
        let mp = packet as u32;
        self.endpoint_context(d, dci, ring.page, interval(speed, b_interval), mp);
        let done = self
            .command(self.c.a.addr(d.inp), trb::CONFIG_EP << 10 | d.slot << 24)
            .is_some();
        let (shape, name) = match kind {
            Boot::Keyboard => (Shape::Keyboard, "USB-Tastatur (Treiberprozess)"),
            Boot::Mouse => (Shape::Mouse, "USB-Maus (Treiberprozess)"),
        };
        let out = done.then(|| VirtualInput::create_at(&self.uinput, shape, name));
        let Some(Ok(out)) = out else {
            self.c.a.release(ring.page);
            self.c.a.release(buf);
            return Err(err(if done {
                "eingabegeraet anlegen fehlgeschlagen"
            } else {
                "endpunkt einrichten fehlgeschlagen"
            }));
        };
        self.control(d, (0x21, 0x0b, 0, i.number as u16, 0));
        self.control(d, (0x21, 0x0a, 0, i.number as u16, 0));
        let mut ep = Endpoint {
            dci,
            ring,
            buf,
            len: mp.min(8),
            kind,
            last: [0; 8],
            errors: 0,
            out,
        };
        ep.ring
            .push(&self.c.a, trb::normal(self.c.a.addr(buf), ep.len));
        self.c.doorbell(d.slot, dci);
        d.eps.push(ep);
        Ok(())
    }

    /// The reports the controller completed: events to the kernel, the buffer queued again.
    pub fn reports(&mut self) {
        while let Some(e) = self.c.reports.pop_front() {
            let Some(d) = self.devs.iter_mut().find(|d| d.slot == e.slot()) else {
                continue;
            };
            let slot = d.slot;
            let Some(ep) = d.eps.iter_mut().find(|p| p.dci == e.ep()) else {
                continue;
            };
            if e.ok() {
                let n = (ep.len.saturating_sub(e.left()) as usize).min(8);
                let mut now = [0u8; 8];
                self.c.a.read(ep.buf, &mut now[..n]);
                let events = match ep.kind {
                    Boot::Keyboard => input::keyboard(&ep.last, &now[..n]),
                    Boot::Mouse => input::mouse(ep.last[0], &now[..n]),
                };
                if n >= 3 {
                    ep.last = now;
                }
                // the kernel limits the rate of a virtual device: what it refuses is dropped
                let _ = ep.out.send(&events);
                ep.errors = 0;
                self.reports_in += 1;
            } else {
                ep.errors += 1;
                if ep.errors > ERRORS_MAX {
                    eprintln!(
                        "usbtreiber: slot {slot} endpunkt {}: {ERRORS_MAX} fehler in folge, ruht",
                        ep.dci
                    );
                    continue;
                }
                self.c.reset_endpoint(&|_, _| false, slot, ep.dci, &ep.ring);
            }
            ep.ring
                .push(&self.c.a, trb::normal(self.c.a.addr(ep.buf), ep.len));
            self.c.doorbell(slot, ep.dci);
        }
    }

    fn detach(&mut self, p: u32) {
        while let Some(i) = self.devs.iter().position(|d| d.port == p) {
            let d = self.devs.swap_remove(i);
            eprintln!("usbtreiber: anschluss {p}: geraet weg (slot {})", d.slot);
            self.discard(d);
        }
    }

    /// Gives the slot and the pages back; the input devices go with the endpoints.
    fn discard(&mut self, d: UsbDevice) {
        self.command(0, trb::DISABLE_SLOT << 10 | d.slot << 24);
        self.c.a.w64(self.c.dcbaa + d.slot as usize * 8, 0);
        for page in [d.out, d.inp, d.buf, d.ep0.page]
            .into_iter()
            .chain(d.eps.iter().flat_map(|e| [e.ring.page, e.buf]))
        {
            self.c.a.release(page);
        }
    }

    pub fn devices(&self) -> usize {
        self.devs.len()
    }
}
