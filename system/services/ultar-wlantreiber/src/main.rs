//! Intel Wi-Fi driven by a process instead of by the kernel (ADR `adr-treiber-benutzermodus`,
//! SECURITY-AUDIT V-07, OFFEN-PLAN 7.24 b): the kernel driver `gen-iwl`'s code (`ultar-iwl-pcie`,
//! the same crate) over the device handle `/dev/ultar/pci`. BAR 0 mapped, every DMA buffer in the
//! card's own IOMMU domain, the firmware read from `/lib/firmware`. The frames of `wlan0` cross the
//! frame bridge, the station's management (scan, connect, keys) the WLAN bridge: nl80211 and the
//! network stack stay in the kernel, the parsing of what comes over the air runs here, in a process
//! without rights. A firmware crash ends the process; the kernel resets the card and init starts it
//! again. Without a card it may take it ends with success.

use std::collections::BTreeMap;
use std::io;
use std::process::ExitCode;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use ultar_hal_pci::{Address, Device, DmaBuffer, Registers, MAX_FRAME, WLAN_MAX_RECORD};
use ultar_iwl_pcie::{boot, cards, dev as station, ht, wire, Platform};

/// A round of the loop without work waits this long (the card is polled, as in the kernel).
const IDLE_US: u64 = 500;
/// Received frames handed over per round at most (the kernel's queue holds 256).
const RX_BATCH: usize = 64;

fn say(s: &str) {
    ultar_hal_pci::meldung!("ultar-wlantreiber: {s}");
}

/// The card as the driver's platform: its registers, its DMA buffers by device address.
struct Card {
    dev: &'static Device,
    regs: Registers,
    bufs: Mutex<BTreeMap<u64, DmaBuffer<'static>>>,
    start: Instant,
}

impl Card {
    /// The buffer that holds `addr..addr + n`, and the offset in it.
    fn with<R>(&self, addr: u64, n: usize, f: impl FnOnce(&DmaBuffer, usize) -> R) -> Option<R> {
        let bufs = self.bufs.lock().ok()?;
        let (base, b) = bufs.range(..=addr).next_back()?;
        let off = (addr - base) as usize;
        (off.checked_add(n)? <= b.len()).then(|| f(b, off))
    }
}

impl Platform for Card {
    fn now_ms(&self) -> u64 {
        self.start.elapsed().as_millis() as u64
    }
    fn pause(&self) {
        std::hint::spin_loop()
    }
    fn sleep_us(&self, us: u64) {
        std::thread::sleep(Duration::from_micros(us))
    }
    fn log(&self, line: &str) {
        say(line)
    }
    fn read32(&self, off: u64) -> u32 {
        if (off as usize) < self.regs.len() {
            return self.regs.read32(off as usize).unwrap_or(u32::MAX);
        }
        // beside the MSI-X table (interrupt causes at 0x2800): through the kernel
        self.dev.reg_read32(0, off).unwrap_or(u32::MAX)
    }
    fn write32(&self, off: u64, v: u32) {
        if (off as usize) < self.regs.len() {
            let _ = self.regs.write32(off as usize, v);
        } else {
            let _ = self.dev.reg_write32(0, off, v);
        }
    }
    fn dma(&self, pages: usize) -> Option<u64> {
        let b = self
            .dev
            .dma(pages)
            .map_err(|e| say(&format!("dma {pages} pages: {e}")))
            .ok()?;
        let addr = b.device_address(0);
        self.bufs.lock().ok()?.insert(addr, b);
        Some(addr)
    }
    fn dma_reset(&self) {
        if let Ok(mut bufs) = self.bufs.lock() {
            bufs.clear();
        }
    }
    fn dma_write(&self, addr: u64, bytes: &[u8]) {
        if self.with(addr, bytes.len(), |b, off| b.write_bytes(off, bytes)) != Some(true) {
            say(&format!(
                "dma write outside the buffers ({} bytes)",
                bytes.len()
            ));
        }
    }
    fn dma_read(&self, addr: u64, out: &mut [u8]) {
        let n = out.len();
        if self.with(addr, n, |b, off| b.read_bytes(off, out)) != Some(true) {
            out.fill(0);
        }
    }
    fn restart(&self) {
        // the kernel resets the card (FLR) when the handle goes, init starts the driver again
        say("firmware crashed - ending, the card starts afresh");
        std::process::exit(3);
    }
    fn wide(&self) -> bool {
        false
    }
}

/// Binds the first Intel Wi-Fi card the kernel leaves to user mode.
fn bind() -> io::Result<Option<(Device, Address, &'static str, &'static str)>> {
    let mut seen = 0;
    for &(id, name, prefix) in cards::KNOWN {
        for at in ultar_hal_pci::find_all(0x8086, id) {
            seen += 1;
            match Device::bind(at) {
                Ok(d) => return Ok(Some((d, at, name, prefix))),
                // EPERM: the kernel keeps it (no switch, or it cannot isolate it); EBUSY: another process
                Err(e) if matches!(e.raw_os_error(), Some(1) | Some(16)) => {}
                Err(e) => return Err(e),
            }
        }
    }
    say(&format!(
        "keine wlan-karte frei ({seen} gefunden) - nichts zu tun"
    ));
    Ok(None)
}

/// The newest firmware for `prefix` and the PNVM file, from `/lib/firmware`.
fn firmware(prefix: &str) -> io::Result<(String, Vec<u8>, Option<Vec<u8>>)> {
    let names: Vec<String> = std::fs::read_dir("/lib/firmware")?
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .collect();
    let best = cards::newest(names.iter().map(String::as_str), prefix)
        .ok_or_else(|| io::Error::other(format!("keine firmware {prefix}*.ucode")))?;
    let fw = std::fs::read(format!("/lib/firmware/{best}"))?;
    let pnvm = cards::pnvm(names.iter().map(String::as_str), prefix)
        .and_then(|n| std::fs::read(format!("/lib/firmware/{n}")).ok());
    Ok((best, fw, pnvm))
}

/// A record the kernel refused (`EINVAL`: it did not parse there) is named and dropped; any other
/// error ends the driver.
fn refused(r: io::Result<()>, what: &str) -> io::Result<()> {
    match r {
        Err(e) if e.raw_os_error() == Some(22) => {
            say(&format!("{what} vom kern abgelehnt: {e}"));
            Ok(())
        }
        r => r,
    }
}

/// Frames, requests and events between the card and the kernel until the handle fails.
fn serve(dev: &Device) -> io::Result<()> {
    let mut frame = vec![0u8; MAX_FRAME];
    let mut record = vec![0u8; WLAN_MAX_RECORD];
    let mut last_link = None;
    loop {
        let mut busy = false;
        station::poll();
        // received frames to the kernel
        let rx: Vec<Vec<u8>> =
            station::with(|w| (0..RX_BATCH).map_while(|_| w.rx_eth.pop_front()).collect())
                .unwrap_or_default();
        for (i, f) in rx.iter().enumerate() {
            dev.net_deliver(f, i + 1 < rx.len())?;
            busy = true;
        }
        // frames of the kernel to the card (while its data queue has room)
        while station::with(|w| !w.busy()).unwrap_or(false) {
            let Some(n) = dev.net_fetch(&mut frame)? else {
                break;
            };
            if let Some(Err(e)) = station::with(|w| w.send_eth(&frame[..n], true)) {
                station::with(|w| w.note(&format!("tx refused: {e}")));
            }
            busy = true;
        }
        // what nl80211 asks
        while let Some(n) = dev.wlan_next(&mut record)? {
            let answer = match wire::decode_request(&record[..n]) {
                Some((id, req)) => wire::encode_answer(id, &wire::execute(req)),
                None => continue,
            };
            refused(dev.wlan_done(&answer), "antwort")?;
            busy = true;
        }
        // what the card reported
        while let Some(e) = station::try_next_event() {
            refused(dev.wlan_event(&wire::encode_event(&e)), "ereignis")?;
            busy = true;
        }
        let link = station::with(|w| {
            let open = w.ap.as_ref().filter(|a| a.authorized);
            // (as an access point the link is up as long as the network of its own runs)
            open.map(|a| ht::mode(&a.radio).2)
                .or(w.hosting.on().then_some(0))
        })
        .flatten();
        if link != last_link {
            dev.net_link(link.is_some(), link.unwrap_or(0))?;
            last_link = link;
        }
        if !busy {
            std::thread::sleep(Duration::from_micros(IDLE_US));
        }
    }
}

/// The front pages of BAR 0 up to the first page with MSI-X structures (the kernel maps none of
/// those; the registers beside them go through `reg_read32`/`reg_write32`).
fn map_front(dev: &Device, size: usize) -> io::Result<Registers> {
    let mut len = size;
    loop {
        match dev.map_bar(0, 0, len) {
            Ok(r) => return Ok(r),
            Err(e) if len > 0x1000 && e.raw_os_error() == Some(13) => len = (len / 2).max(0x1000),
            Err(e) => return Err(io::Error::other(format!("BAR 0 ({len} bytes): {e}"))),
        }
    }
}

fn run() -> io::Result<()> {
    let Some((d, at, name, prefix)) = bind()? else {
        return Ok(());
    };
    let dev: &'static Device = Box::leak(Box::new(d));
    let info = dev.info()?;
    let bar = info.bars[0];
    if bar.io || !bar.mappable || bar.size < 0x4000 {
        return Err(io::Error::other(format!(
            "BAR 0 nicht nutzbar ({} bytes)",
            bar.size
        )));
    }
    dev.set_command(dev.config_read(0x04, 2)? as u16 | 0b110)?;
    let regs = map_front(dev, bar.size as usize)?;
    let card: &'static Card = Box::leak(Box::new(Card {
        dev,
        regs,
        bufs: Mutex::new(BTreeMap::new()),
        start: Instant::now(),
    }));
    ultar_iwl_pcie::set_platform(card);
    let (file, fw, pnvm) = firmware(prefix)?;
    say(&format!(
        "{:02x}:{:02x}.{} {name}: start mit /lib/firmware/{file}",
        at.bus, at.dev, at.func
    ));
    let (report, live) = boot::start(&fw, pnvm.as_deref());
    report.lines().for_each(say);
    let t = live.ok_or_else(|| io::Error::other("firmware startet nicht"))?;
    let mac =
        station::install(t).map_err(|e| io::Error::other(format!("grundeinstellungen: {e}")))?;
    let nic = dev.wlan_attach(mac)?;
    say(&format!(
        "wlan0 bereit (schnittstelle {nic}, {} dma-puffer)",
        card.bufs.lock().map(|b| b.len()).unwrap_or(0)
    ));
    serve(dev)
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
