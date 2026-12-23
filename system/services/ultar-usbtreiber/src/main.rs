//! `ultar-usbtreiber`: drives a USB host controller (xHCI) from user mode through the Ultar kernel's
//! device handle, hands boot keyboards and mice to the kernel as virtual input devices and carries
//! the frames of a CDC-ECM network adapter between it and the kernel's network stack and the sound
//! of a USB sound card between it and the kernel's sound node. Without
//! a controller the kernel leaves to user mode (`\ultar\treiberprozess` names none) it ends with
//! success: there is nothing to drive.

mod arena;
mod bluetooth;
mod eingabe;
mod funktionen;
mod geraete;
mod hubs;
mod kamera;
mod netz;
mod speicher;
mod tablett;
mod ton;
mod ton_rueck;
mod xhci;

use std::io;
use std::path::Path;
use std::process::ExitCode;
use ultar_hal_pci::Device;

/// PCI class of an xHCI controller: serial bus, USB, interface 0x30.
const XHCI: u32 = 0x0c_0330;

fn say(text: &str) {
    ultar_hal_pci::meldung!("usbtreiber: {text}");
}

fn fail(what: &str, e: io::Error) -> io::Error {
    io::Error::new(e.kind(), format!("{what}: {e}"))
}

/// The first controller no other driver process holds and the kernel does not keep.
fn bind() -> io::Result<Option<(Device, ultar_hal_pci::Address)>> {
    let found = ultar_hal_pci::find_class(XHCI);
    let mut kept = 0;
    for at in &found {
        match Device::bind(*at) {
            Ok(d) => return Ok(Some((d, *at))),
            // EPERM/EACCES: the kernel keeps it or it is outside the window; EBUSY: another process holds it
            Err(e) if matches!(e.raw_os_error(), Some(1 | 13)) => kept += 1,
            Err(e) if e.raw_os_error() == Some(16) => {}
            Err(e) => return Err(fail("binden", e)),
        }
    }
    say(&format!(
        "kein freier controller ({} gefunden, {kept} behaelt der kern) - nichts zu tun",
        found.len()
    ));
    Ok(None)
}

fn run() -> io::Result<()> {
    let Some((dev, at)) = bind()? else {
        return Ok(());
    };
    let uinput = ultar_hal_linux::uinput::node(Path::new("/"))
        .ok_or_else(|| io::Error::other("kein uinput-knoten"))?;
    let c = xhci::Controller::open(&dev).map_err(|e| fail("xhci", e))?;
    say(&format!(
        "{:02x}:{:02x}.{} xhci gebunden: {} anschluesse, {} slots, kontext {} byte",
        at.bus, at.dev, at.func, c.ports, c.max_slots, c.ctx
    ));
    let mut usb = geraete::Usb::new(c, eingabe::Inputs::start(uinput)?);
    // what crosses the block bridge; allocated before a disk is announced
    let mut block = vec![0u8; ultar_hal_pci::BLK_MAX];
    usb.rndis_first = std::env::args().any(|a| a == "--rndis-zuerst");
    usb.scan();
    usb.hubs();
    usb.reports();
    usb.net_send();
    let r = loop {
        if let Err(e) = dev.wait() {
            break Err(fail("warten", e));
        }
        // first of all: a request of the kernel's block layer waits on a processor
        usb.store_serve(&mut block);
        if !usb.c.alive() {
            break Err(io::Error::other(
                "geraet nicht vertrauenswuerdig: controller steht oder ist weg",
            ));
        }
        usb.c.acknowledge();
        usb.c.pump(&|_, _| true);
        usb.reports();
        usb.ports();
        usb.hubs();
        usb.reports();
        usb.hubs();
        usb.net_send();
        usb.sound();
        usb.camera();
        usb.bluetooth();
        usb.store_serve(&mut block);
    };
    let (rx, tx) = usb.net_frames();
    say(&format!(
        "ende mit {} geraet(en) nach {} berichten, {rx}/{tx} rahmen, {}/{} plattenauftraegen, {} verworfenen ereignissen",
        usb.devices(),
        usb.reports_in,
        usb.store_served.0,
        usb.store_served.1,
        usb.c.dropped
    ));
    usb.c.stop();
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
