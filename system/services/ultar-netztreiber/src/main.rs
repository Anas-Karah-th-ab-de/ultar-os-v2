//! `ultar-netztreiber`: drives a virtio network card or an Intel E610 from user mode (see the
//! crate's documentation). Without the card, or when the kernel keeps it (`\ultar\treiberprozess`
//! does not name it and it is not in the kernel's `USER_MODE`), it ends with success: there is
//! nothing to drive. `--e610` drives the first free E610 port, `--adresse 0000:bb:dd.f` one named
//! port, `--e1000` the first free card of the Intel e1000e family (or an 8254x the owner's switch
//! names), `--rtl8139` the first free Realtek RTL8139, `--vmxnet3` the first free VMware vmxnet3,
//! `--igb` the first free card of the Intel igb family, `--ixgbe` the first free 82599/X540/X550, `--rtl8168` the first free Realtek
//! RTL8168/8111/8169/8101 (only where the owner's switch names it).

mod e1000;
mod e610;
mod rtl8139;
mod rtl8168;
mod vmxnet3;

use std::io;
use std::process::ExitCode;
use std::time::Instant;
use ultar_hal_pci::virtio::{status, Queue, Transport};
use ultar_hal_pci::{Device, DmaBuffer, Registers, NET_PENDING};
use ultar_netztreiber::sendewache::RingWatch;
use ultar_netztreiber::{frame_in, own_address, sendable, Free, BUF, F_MAC, F_STATUS, HDR, QUEUE};

const VENDOR: u16 = 0x1af4;
/// virtio-net: modern only, and transitional (driven through its modern interface).
const DEVICES: [u16; 2] = [0x1041, 0x1000];
/// MSI-X entries: the queues, configuration changes.
const ENTRY_QUEUES: u16 = 0;
const ENTRY_CONFIG: u16 = 1;

fn say(text: &str) {
    ultar_hal_pci::meldung!("netztreiber: {text}");
}

fn fail(what: &str, e: io::Error) -> io::Error {
    io::Error::new(e.kind(), format!("{what}: {e}"))
}

fn untrusted(what: &str) -> io::Error {
    io::Error::other(format!("geraet nicht vertrauenswuerdig: {what}"))
}

struct Card<'a> {
    dev: &'a Device,
    transport: Transport<'a>,
    /// Device configuration (MAC, status) when the device has one.
    config: Option<Registers>,
    features: u64,
    rx: Queue<'a>,
    tx: Queue<'a>,
    rx_bufs: DmaBuffer<'a>,
    tx_bufs: DmaBuffer<'a>,
    tx_free: Free,
    frames_in: u64,
    frames_out: u64,
    watch: RingWatch,
}

impl<'a> Card<'a> {
    fn open(dev: &'a Device) -> io::Result<Card<'a>> {
        let transport = Transport::open(dev).map_err(|e| fail("virtio", e))?;
        let features = transport.negotiate(F_MAC | F_STATUS)?;
        transport
            .messages(2, ENTRY_CONFIG)
            .map_err(|e| fail("unterbrechungen", e))?;
        let mut rx = transport
            .queue(0, QUEUE, ENTRY_QUEUES)
            .map_err(|e| fail("empfangsschlange", e))?;
        let tx = transport
            .queue(1, QUEUE, ENTRY_QUEUES)
            .map_err(|e| fail("sendeschlange", e))?;
        let pages = |q: &Queue| (q.size() as usize * BUF).div_ceil(4096);
        let rx_bufs = dev.dma(pages(&rx)).map_err(|e| fail("dma (empfang)", e))?;
        let tx_bufs = dev.dma(pages(&tx)).map_err(|e| fail("dma (senden)", e))?;
        for i in 0..rx.size() {
            rx.offer(
                i,
                rx_bufs.device_address(i as usize * BUF),
                BUF as u32,
                true,
            );
        }
        let config = transport.device_config(8).ok();
        let tx_free = Free::new(tx.size());
        Ok(Card {
            dev,
            transport,
            config,
            features,
            rx,
            tx,
            rx_bufs,
            tx_bufs,
            tx_free,
            frames_in: 0,
            frames_out: 0,
            watch: RingWatch::sending(),
        })
    }

    fn mac(&self) -> io::Result<[u8; 6]> {
        let mut mac = [0u8; 6];
        if let (Some(c), true) = (&self.config, self.features & F_MAC != 0) {
            for (i, m) in mac.iter_mut().enumerate() {
                *m = c.read8(i).unwrap_or(0);
            }
        }
        if own_address(mac) {
            Ok(mac)
        } else {
            Err(io::Error::other(format!(
                "geraet ohne brauchbare adresse ({mac:02x?})"
            )))
        }
    }

    /// Without `VIRTIO_NET_F_STATUS` the link is always up (§5.1.4).
    fn link(&self) -> bool {
        match (&self.config, self.features & F_STATUS != 0) {
            (Some(c), true) => c.read16(6).unwrap_or(0) & 1 != 0,
            _ => true,
        }
    }

    /// Frames the card received go to the kernel; their buffers go back to the card.
    fn receive(&mut self) -> io::Result<()> {
        let mut frames: Vec<Vec<u8>> = Vec::new();
        while let Some((id, len)) = self.rx.next_used(BUF as u32)? {
            // a report that is no frame costs the frame, not the driver
            if let Some(range) = frame_in(len) {
                let mut f = vec![0u8; range.len()];
                if self
                    .rx_bufs
                    .read_bytes(id as usize * BUF + range.start, &mut f)
                {
                    frames.push(f);
                }
            }
            self.rx.offer(
                id,
                self.rx_bufs.device_address(id as usize * BUF),
                BUF as u32,
                true,
            );
        }
        if frames.is_empty() {
            return Ok(());
        }
        self.rx.kick();
        let last = frames.len() - 1;
        for (i, f) in frames.iter().enumerate() {
            self.dev
                .net_deliver(f, i != last)
                .map_err(|e| fail("rahmen an den kern", e))?;
        }
        self.frames_in += frames.len() as u64;
        Ok(())
    }

    /// Send buffers the card finished are free again; frames the kernel wants sent go out while
    /// buffers are free (the rest waits for the card's next message).
    fn send(&mut self) -> io::Result<()> {
        while let Some((id, _)) = self.tx.next_used(BUF as u32)? {
            if !self.tx_free.give(id) {
                return Err(untrusted("sendepuffer gemeldet, der nicht unterwegs war"));
            }
        }
        let mut frame = [0u8; BUF];
        let mut sent = false;
        while !self.tx_free.is_empty() {
            let Some(n) = self
                .dev
                .net_fetch(&mut frame[..BUF - HDR])
                .map_err(|e| fail("rahmen vom kern", e))?
            else {
                break;
            };
            if !sendable(n) {
                continue;
            }
            let Some(i) = self.tx_free.take() else { break };
            let at = i as usize * BUF;
            self.tx_bufs.write_bytes(at, &[0u8; HDR]);
            self.tx_bufs.write_bytes(at + HDR, &frame[..n]);
            self.tx
                .offer(i, self.tx_bufs.device_address(at), (HDR + n) as u32, false);
            self.frames_out += 1;
            sent = true;
        }
        if sent {
            self.tx.kick();
        }
        Ok(())
    }

    fn run(&mut self) -> io::Result<()> {
        let mut link = self.link();
        self.dev
            .net_link(link, 0)
            .map_err(|e| fail("verbindung melden", e))?;
        self.transport.ready();
        self.rx.kick();
        loop {
            let mask = self.dev.wait().map_err(|e| fail("warten", e))?;
            if self.transport.status() & status::NEEDS_RESET != 0 {
                return Err(untrusted("verlangt einen neustart"));
            }
            if mask & (1 << ENTRY_CONFIG) != 0 && self.link() != link {
                link = !link;
                self.dev
                    .net_link(link, 0)
                    .map_err(|e| fail("verbindung melden", e))?;
                say(if link {
                    "verbindung da"
                } else {
                    "verbindung weg"
                });
            }
            if mask & (1 << ENTRY_QUEUES) != 0 {
                self.receive()?;
            }
            if mask & (NET_PENDING | 1 << ENTRY_QUEUES) != 0 {
                self.send()?;
                let (sent, busy) = (self.frames_out, self.tx_free.taken());
                self.watch
                    .look(link, sent, |n| n < sent - busy, Instant::now())?;
            }
        }
    }
}

/// The card at `--adresse`, if one was named.
fn named() -> Option<ultar_hal_pci::Address> {
    let args: Vec<String> = std::env::args().collect();
    let i = args.iter().position(|a| a == "--adresse")?;
    ultar_hal_pci::Address::parse(args.get(i + 1)?)
}

/// Binds the named E610 port or, without `--adresse`, the first port no other driver process holds
/// (each port has its own service: `netztreiber-e610.toml`, `netztreiber-e610-b.toml`).
fn bind_e610(
    named: Option<ultar_hal_pci::Address>,
) -> io::Result<Option<(Device, ultar_hal_pci::Address)>> {
    let ports: Vec<_> = match named {
        Some(at) => vec![at],
        None => ultar_netztreiber::e610::DEVICES
            .iter()
            .flat_map(|&d| ultar_hal_pci::find_all(0x8086, d))
            .collect(),
    };
    let mut kept = 0;
    for at in &ports {
        match Device::bind(*at) {
            Ok(d) => return Ok(Some((d, *at))),
            // EPERM: the kernel keeps it; EBUSY: the other port's driver process holds it
            Err(e) if e.raw_os_error() == Some(1) => kept += 1,
            Err(e) if e.raw_os_error() == Some(16) && named.is_none() => {}
            // EIO: the kernel stopped this port's DMA until the restart (HW-11) - try the next port
            Err(e) if e.raw_os_error() == Some(5) => stopped(*at),
            Err(e) => return Err(fail("binden", e)),
        }
    }
    say(&format!(
        "e610: kein freier port ({} gefunden, {kept} behaelt der kern) - nichts zu tun",
        ports.len()
    ));
    Ok(None)
}

fn run_e610(named: Option<ultar_hal_pci::Address>) -> io::Result<()> {
    let Some((dev, at)) = bind_e610(named)? else {
        return Ok(());
    };
    let device = dev.info().map_err(|e| fail("e610", e))?.device;
    drive_ixgbe(&dev, at, device, "e610")
}

/// Binds the first older ixgbe card (82599, X540, X550, X552, X553) no other driver process holds;
/// the kernel keeps it where it cannot isolate it (then `gen-ixgbe` runs it).
fn run_ixgbe() -> io::Result<()> {
    let cards: Vec<_> = ultar_netztreiber::e610::DEVICES_LINKS
        .iter()
        .flat_map(|&d| {
            ultar_hal_pci::find_all(0x8086, d)
                .into_iter()
                .map(move |a| (a, d))
        })
        .collect();
    let addrs: Vec<_> = cards.iter().map(|c| c.0).collect();
    let Some((dev, at)) = bind_first("ixgbe", &addrs)? else {
        return Ok(());
    };
    let device = cards.iter().find(|c| c.0 == at).map_or(0, |c| c.1);
    drive_ixgbe(&dev, at, device, "ixgbe")
}

/// Sets up the bound ixgbe-family card (E610 or older) and drives it until it ends.
fn drive_ixgbe(
    dev: &Device,
    at: ultar_hal_pci::Address,
    device: u16,
    what: &str,
) -> io::Result<()> {
    let mut card = e610::Card::open(dev, device).map_err(|e| fail(what, e))?;
    let nic = dev
        .net_attach(card.mac)
        .map_err(|e| fail("schnittstelle anmelden", e))?;
    say(&format!(
        "{:02x}:{:02x}.{} {what} ({device:04x}) gebunden, schnittstelle eth{nic}, mac {:02x?}, {}",
        at.bus, at.dev, at.func, card.mac, card.kind
    ));
    let r = card.run();
    say(&format!(
        "ende nach {} empfangenen und {} gesendeten rahmen",
        card.traffic.received, card.traffic.sent
    ));
    card.stop();
    r
}

/// Binds the first card of the e1000e family (then of the 8254x) no other driver process holds.
/// The kernel keeps the card (EPERM) where it cannot isolate it – then its own driver runs it – and
/// an 8254x unless the owner's switch names it.
fn run_e1000() -> io::Result<()> {
    let family = &ultar_netztreiber::e1000::DEVICES;
    let cards: Vec<_> = family
        .iter()
        .chain(&ultar_netztreiber::e1000::DEVICES_8254X)
        .flat_map(|&d| ultar_hal_pci::find_all(0x8086, d))
        .collect();
    let Some((dev, at)) = bind_first("e1000", &cards)? else {
        return Ok(());
    };
    drive_e1000(&dev, at, "e1000")
}

/// Sets up the bound card of the e1000 or igb family and drives it until it ends.
fn drive_e1000(dev: &Device, at: ultar_hal_pci::Address, what: &str) -> io::Result<()> {
    let mut card = e1000::Card::open(dev).map_err(|e| fail(what, e))?;
    let nic = dev
        .net_attach(card.mac)
        .map_err(|e| fail("schnittstelle anmelden", e))?;
    say(&format!(
        "{:02x}:{:02x}.{} {what} gebunden, schnittstelle eth{nic}, mac {:02x?}",
        at.bus, at.dev, at.func, card.mac
    ));
    let r = card.run();
    say(&format!(
        "ende nach {} empfangenen und {} gesendeten rahmen",
        card.traffic.received, card.traffic.sent
    ));
    card.stop();
    r
}

/// A card whose DMA the kernel stopped (`EIO` on binding, HW-11): said, then the next one is tried,
/// so a stopped port does not keep the other port of the same card without a driver.
fn stopped(at: ultar_hal_pci::Address) {
    say(&format!(
        "{:02x}:{:02x}.{}: dma vom kern gestoppt (EIO) - kein binden bis zum neustart, naechste karte",
        at.bus, at.dev, at.func
    ));
}

/// Binds the first of `cards` no other driver process holds; `None` (said why) when there is none.
fn bind_first(
    what: &str,
    cards: &[ultar_hal_pci::Address],
) -> io::Result<Option<(Device, ultar_hal_pci::Address)>> {
    let mut kept = 0;
    for at in cards {
        match Device::bind(*at) {
            Ok(d) => return Ok(Some((d, *at))),
            // EPERM: the kernel keeps it; EBUSY: another driver process holds it
            Err(e) if e.raw_os_error() == Some(1) => kept += 1,
            Err(e) if e.raw_os_error() == Some(16) => {}
            // EIO: the kernel stopped this card's DMA until the restart (HW-11) - try the next card
            Err(e) if e.raw_os_error() == Some(5) => stopped(*at),
            Err(e) => return Err(fail("binden", e)),
        }
    }
    say(&format!(
        "{what}: keine freie karte ({} gefunden, {kept} behaelt der kern) - nichts zu tun",
        cards.len()
    ));
    Ok(None)
}

/// Binds the first RTL8139 no other driver process holds (the kernel keeps it where it cannot
/// isolate it: then `gen-rtl8139` runs it).
fn run_rtl8139() -> io::Result<()> {
    let cards: Vec<_> = ultar_netztreiber::rtl8139::DEVICES
        .iter()
        .flat_map(|&(v, d)| ultar_hal_pci::find_all(v, d))
        .collect();
    let Some((dev, at)) = bind_first("rtl8139", &cards)? else {
        return Ok(());
    };
    let mut card = rtl8139::Card::open(&dev).map_err(|e| fail("rtl8139", e))?;
    let nic = dev
        .net_attach(card.mac)
        .map_err(|e| fail("schnittstelle anmelden", e))?;
    say(&format!(
        "{:02x}:{:02x}.{} rtl8139 gebunden, schnittstelle eth{nic}, mac {:02x?}, leitungsunterbrechung",
        at.bus, at.dev, at.func, card.mac
    ));
    let r = card.run();
    say(&format!(
        "ende nach {} empfangenen und {} gesendeten rahmen ({} empfangsneustarts)",
        card.frames_in, card.frames_out, card.restarts
    ));
    card.stop();
    r
}

/// Binds the first RTL8168/8111/8169/8101 no other driver process holds (the kernel keeps it where
/// the owner's switch does not name it or it cannot isolate it: then `gen-rtl8168` runs it).
fn run_rtl8168() -> io::Result<()> {
    let cards: Vec<_> = rtl8168::DEVICES
        .iter()
        .flat_map(|&(v, d)| {
            ultar_hal_pci::find_all(v, d)
                .into_iter()
                .map(move |a| (a, d))
        })
        .collect();
    let addrs: Vec<_> = cards.iter().map(|c| c.0).collect();
    let Some((dev, at)) = bind_first("rtl8168", &addrs)? else {
        return Ok(());
    };
    let device = cards.iter().find(|c| c.0 == at).map_or(0, |c| c.1);
    let mut card = rtl8168::Card::open(&dev, device).map_err(|e| fail("rtl8168", e))?;
    let nic = dev
        .net_attach(card.mac)
        .map_err(|e| fail("schnittstelle anmelden", e))?;
    say(&format!(
        "{:02x}:{:02x}.{} rtl8168 ({device:04x}) gebunden, schnittstelle eth{nic}, mac {:02x?}",
        at.bus, at.dev, at.func, card.mac
    ));
    let r = card.run();
    say(&format!(
        "ende nach {} empfangenen und {} gesendeten rahmen ({} verworfen)",
        card.frames_in, card.frames_out, card.dropped
    ));
    card.stop();
    r
}

/// Binds the first VMware vmxnet3 no other driver process holds (the kernel keeps it where it cannot
/// isolate it – VMware without a virtual IOMMU: then its driver `vmxnet3` runs it).
fn run_vmxnet3() -> io::Result<()> {
    let cards = ultar_hal_pci::find_all(0x15ad, 0x07b0);
    let Some((dev, at)) = bind_first("vmxnet3", &cards)? else {
        return Ok(());
    };
    let mut card = vmxnet3::Card::open(&dev).map_err(|e| fail("vmxnet3", e))?;
    let nic = dev
        .net_attach(card.mac)
        .map_err(|e| fail("schnittstelle anmelden", e))?;
    say(&format!(
        "{:02x}:{:02x}.{} vmxnet3 gebunden, schnittstelle eth{nic}, mac {:02x?}",
        at.bus, at.dev, at.func, card.mac
    ));
    let r = card.run();
    say(&format!(
        "ende nach {} empfangenen und {} gesendeten rahmen",
        card.frames.received, card.frames.sent
    ));
    card.stop();
    r
}

/// Binds the first card of the igb family (82576, I350; I210/I211 where the owner's switch names
/// them) no other driver process holds – the e1000 register sequence with the igb queue steps.
fn run_igb() -> io::Result<()> {
    let family = &ultar_netztreiber::e1000::DEVICES_IGB;
    let cards: Vec<_> = family
        .iter()
        .chain(&ultar_netztreiber::e1000::DEVICES_I210)
        .flat_map(|&d| ultar_hal_pci::find_all(0x8086, d))
        .collect();
    let Some((dev, at)) = bind_first("igb", &cards)? else {
        return Ok(());
    };
    drive_e1000(&dev, at, "igb")
}

fn run() -> io::Result<()> {
    if std::env::args().any(|a| a == "--igb") {
        return run_igb();
    }
    if std::env::args().any(|a| a == "--vmxnet3") {
        return run_vmxnet3();
    }
    if std::env::args().any(|a| a == "--e1000") {
        return run_e1000();
    }
    if std::env::args().any(|a| a == "--ixgbe") {
        return run_ixgbe();
    }
    if std::env::args().any(|a| a == "--rtl8168") {
        return run_rtl8168();
    }
    if std::env::args().any(|a| a == "--rtl8139") {
        return run_rtl8139();
    }
    let virtio = DEVICES.iter().find_map(|&d| ultar_hal_pci::find(VENDOR, d));
    let e610 = std::env::args().any(|a| a == "--e610") || named().is_some();
    let Some(at) = virtio.filter(|_| !e610) else {
        return if e610 {
            run_e610(named())
        } else {
            say("keine virtio-netzkarte - nichts zu tun");
            Ok(())
        };
    };
    let dev = match Device::bind(at) {
        Ok(d) => d,
        Err(e) if e.raw_os_error() == Some(1) => {
            say(&format!("{:02x}:{:02x}.{}: der kern behaelt das geraet (\\ultar\\treiberprozess nennt es nicht) - nichts zu tun", at.bus, at.dev, at.func));
            return Ok(());
        }
        Err(e) => return Err(fail("binden", e)),
    };
    let mut card = Card::open(&dev)?;
    let mac = card.mac()?;
    let nic = dev
        .net_attach(mac)
        .map_err(|e| fail("schnittstelle anmelden", e))?;
    say(&format!(
        "{:02x}:{:02x}.{} gebunden, schnittstelle eth{nic}, warteschlangen {}/{}, merkmale {:#x}",
        at.bus,
        at.dev,
        at.func,
        card.rx.size(),
        card.tx.size(),
        card.features
    ));
    let r = card.run();
    say(&format!(
        "ende nach {} empfangenen und {} gesendeten rahmen",
        card.frames_in, card.frames_out
    ));
    card.transport.reset();
    r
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
