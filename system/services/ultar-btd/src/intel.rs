//! Intel controllers (BE200, AX2xx …) start in a bootloader without radio: the host reads what
//! the controller is, sends the signed firmware image in pieces ("secure send"), tells the
//! controller to start it, and then sends the device configuration (DDC). Without this the
//! controller answers HCI but never finds or connects anything.
//!
//! The sequence and the layouts follow the description in the Linux `btintel` driver
//! (`btintel_read_version_tlv`, `btintel_download_fw_tlv`, `btintel_boot`, `btintel_load_ddc_config`);
//! the code is written for this service. The firmware files are Intel's (linux-firmware,
//! `intel/ibt-<cnvi>-<cnvr>.sfi` and `.ddc`) and are only passed on.

use crate::runner::{Wait, Waker};
use crate::stack::hci;
use std::time::{Duration, Instant};

/// Vendor command: reset (starts the downloaded image).
pub const OP_RESET: u16 = 0xfc01;
/// Vendor command: read version (with parameter 0xff: as a list of type-length-value entries).
pub const OP_READ_VERSION: u16 = 0xfc05;
/// Vendor command: one piece of the firmware.
pub const OP_SECURE_SEND: u16 = 0xfc09;
/// Vendor command inside the image that carries the boot address.
const OP_BOOT_PARAMS: u16 = 0xfc0e;
/// Vendor command: one entry of the device configuration.
pub const OP_DDC_WRITE: u16 = 0xfc8b;
/// Vendor event code, and its sub-events "started" and "download result".
const EV_VENDOR: u8 = 0xff;
const SUB_BOOTED: u8 = 0x02;
const SUB_DOWNLOADED: u8 = 0x06;
const EV_COMMAND_COMPLETE: u8 = 0x0e;

/// Image types the controller reports.
const IMG_BOOTLOADER: u8 = 0x01;
const IMG_INTERMEDIATE: u8 = 0x02;
const IMG_OPERATIONAL: u8 = 0x03;
/// Hardware variants from this one on load an intermediate loader first.
const VARIANT_TWO_STAGE: u32 = 0x1e;
/// Layout of an image: an RSA header, for newer controllers an ECDSA header after it.
const RSA_HEADER: usize = 644;
const ECDSA_HEADER: usize = 320;
/// Largest payload of one secure-send command (after the piece type).
const PIECE: usize = 252;

/// A way to the controller, as the service's transport offers it.
pub trait Link {
    /// One H4 packet out.
    fn send(&mut self, packet: &[u8]) -> bool;
    /// One H4 packet, waiting at most `timeout`.
    fn receive(&mut self, timeout: Duration) -> Option<Vec<u8>>;
}

/// What the controller said about itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Version {
    /// Platform identifiers (file name parts come from these).
    pub cnvi_top: u32,
    /// Radio identifier.
    pub cnvr_top: u32,
    /// Bluetooth part (hardware variant in bits 16..22).
    pub cnvi_bt: u32,
    /// What runs: 1 bootloader, 2 intermediate loader, 3 operational firmware.
    pub image: u8,
    /// Signature kind of the image the bootloader wants: 0 RSA, 1 ECDSA.
    pub sbe: u8,
    /// Firmware id for the file name of two-stage controllers (empty: none).
    pub fw_id: String,
}

impl Version {
    /// Parses the answer's parameters after the status octet; `None` if it is not the list form.
    pub fn parse(mut p: &[u8]) -> Option<Version> {
        let mut v = Version::default();
        let mut seen = 0;
        while p.len() >= 2 {
            let (kind, len) = (p[0], p[1] as usize);
            let val = p.get(2..2 + len)?;
            let word = || {
                val.get(..4)
                    .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            };
            match kind {
                0x10 => v.cnvi_top = word()?,
                0x11 => v.cnvr_top = word()?,
                0x12 => v.cnvi_bt = word()?,
                0x1c => v.image = *val.first()?,
                0x2f => v.sbe = *val.first()?,
                0x50 => {
                    v.fw_id = val
                        .iter()
                        .take_while(|b| **b != 0)
                        .filter(|b| b.is_ascii_alphanumeric())
                        .map(|b| *b as char)
                        .collect()
                }
                _ => {}
            }
            seen += usize::from(matches!(kind, 0x10 | 0x11 | 0x1c));
            p = &p[2 + len..];
        }
        (seen == 3).then_some(v)
    }

    fn variant(&self) -> u32 {
        (self.cnvi_bt >> 16) & 0x3f
    }

    /// File name without ending for the image to send now.
    pub fn file_stem(&self) -> String {
        // type (12 bits) and step (4 bits) packed and byte-swapped, as the files are named
        let pack = |top: u32| (((top & 0xfff) << 4 | (top >> 24) & 0xf) as u16).swap_bytes();
        let base = format!(
            "intel/ibt-{:04x}-{:04x}",
            pack(self.cnvi_top),
            pack(self.cnvr_top)
        );
        if self.variant() >= VARIANT_TWO_STAGE && self.image == IMG_BOOTLOADER {
            format!("{base}-iml")
        } else if self.variant() >= VARIANT_TWO_STAGE && !self.fw_id.is_empty() {
            format!("{base}-{}", self.fw_id)
        } else {
            base
        }
    }
}

/// How the bring-up ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Not an Intel controller of this kind (nothing was changed).
    NotIntel,
    /// The firmware ran already.
    Running,
    /// Firmware sent and started (the files used).
    Loaded(Vec<String>),
    /// It failed: why. The controller stays without radio.
    Failed(String),
}

fn wait_for(
    link: &mut dyn Link,
    limit: Duration,
    mut want: impl FnMut(&[u8]) -> bool,
) -> Option<Vec<u8>> {
    let end = Instant::now() + limit;
    loop {
        let left = end
            .checked_duration_since(Instant::now())
            .filter(|d| !d.is_zero())?;
        let Some(p) = link.receive(left.min(Duration::from_millis(100))) else {
            continue;
        };
        if p.first() == Some(&hci::H4_EVT) && want(&p[1..]) {
            return Some(p[1..].to_vec());
        }
    }
}

/// Sends a command and returns the parameters of its "command complete" after the status octet.
fn command(
    link: &mut dyn Link,
    opcode: u16,
    params: &[u8],
    limit: Duration,
) -> Result<Vec<u8>, String> {
    if !link.send(&hci::command(opcode, params)) {
        return Err(format!("command {opcode:#06x} not sent"));
    }
    let [lo, hi] = opcode.to_le_bytes();
    let ev = wait_for(link, limit, |e| {
        e.len() >= 6 && e[0] == EV_COMMAND_COMPLETE && e[3] == lo && e[4] == hi
    })
    .ok_or_else(|| format!("no answer to command {opcode:#06x}"))?;
    match ev[5] {
        0 => Ok(ev[6..].to_vec()),
        status => Err(format!(
            "command {opcode:#06x} refused (status {status:#04x})"
        )),
    }
}

/// Reads the controller's version; `Ok(None)`: not an Intel controller with this interface.
pub fn read_version(link: &mut dyn Link) -> Result<Option<Version>, String> {
    match command(link, OP_READ_VERSION, &[0xff], Duration::from_secs(2)) {
        Ok(p) => Ok(Version::parse(&p)),
        Err(_) => Ok(None),
    }
}

fn secure_send(link: &mut dyn Link, kind: u8, data: &[u8]) -> Result<(), String> {
    for piece in data.chunks(PIECE) {
        let mut params = Vec::with_capacity(1 + piece.len());
        params.push(kind);
        params.extend_from_slice(piece);
        command(link, OP_SECURE_SEND, &params, Duration::from_secs(2))?;
    }
    Ok(())
}

/// Sends the image's commands in pieces that end on a command boundary and on a multiple of
/// four octets (the controller demands both). Returns the boot address found on the way.
fn send_payload(link: &mut dyn Link, body: &[u8]) -> Result<u32, String> {
    let (mut at, mut start, mut boot) = (0usize, 0usize, 0u32);
    while at + 3 <= body.len() {
        let opcode = u16::from_le_bytes([body[at], body[at + 1]]);
        let len = body[at + 2] as usize;
        let end = at + 3 + len;
        if end > body.len() {
            return Err("firmware image ends inside a command".into());
        }
        if opcode == OP_BOOT_PARAMS && len >= 4 {
            boot = u32::from_le_bytes([body[at + 3], body[at + 4], body[at + 5], body[at + 6]]);
        }
        at = end;
        if (at - start) % 4 == 0 {
            secure_send(link, 0x01, &body[start..at])?;
            start = at;
        }
    }
    match start == body.len() {
        true => Ok(boot),
        false => Err("firmware image does not end on a four-octet boundary".into()),
    }
}

/// Sends one image (`file`: a whole `.sfi`) to a controller in a loader; the boot address.
pub fn download(link: &mut dyn Link, v: &Version, file: &[u8]) -> Result<u32, String> {
    let word = |at: usize| {
        file.get(at..at + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    if file.len() <= RSA_HEADER || word(8) != Some(0x0001_0000) {
        return Err("not an Intel firmware image (RSA header)".into());
    }
    let body = match v.sbe {
        0 => {
            secure_send(link, 0x00, &file[..128])?;
            secure_send(link, 0x03, &file[128..384])?;
            secure_send(link, 0x02, &file[388..644])?;
            RSA_HEADER
        }
        1 => {
            let h = RSA_HEADER;
            if file.len() <= h + ECDSA_HEADER || word(h + 8) != Some(0x0002_0000) {
                return Err("firmware image without the ECDSA header this controller wants".into());
            }
            secure_send(link, 0x00, &file[h..h + 128])?;
            secure_send(link, 0x03, &file[h + 128..h + 224])?;
            secure_send(link, 0x02, &file[h + 224..h + 320])?;
            h + ECDSA_HEADER
        }
        other => return Err(format!("unknown signature kind {other}")),
    };
    let boot = send_payload(link, &file[body..])?;
    let done = wait_for(link, Duration::from_secs(5), |e| {
        e.len() >= 4 && e[0] == EV_VENDOR && e[2] == SUB_DOWNLOADED
    })
    .ok_or("the controller did not confirm the download")?;
    match done[3] {
        0 => Ok(boot),
        code => Err(format!(
            "the controller rejected the firmware (result {code:#04x})"
        )),
    }
}

/// Starts the downloaded image at `boot` and waits until it reports in.
pub fn boot(link: &mut dyn Link, boot: u32) -> Result<(), String> {
    let mut p = vec![0x00, 0x01, 0x00, 0x01];
    p.extend_from_slice(&boot.to_le_bytes());
    if !link.send(&hci::command(OP_RESET, &p)) {
        return Err("start command not sent".into());
    }
    wait_for(link, Duration::from_secs(5), |e| {
        e.len() >= 3 && e[0] == EV_VENDOR && e[2] == SUB_BOOTED
    })
    .map(|_| ())
    .ok_or_else(|| "the firmware did not report in after its start".into())
}

/// Sends the device configuration (`.ddc`: entries of a length octet, then that many octets).
pub fn configure(link: &mut dyn Link, mut ddc: &[u8]) -> Result<usize, String> {
    let mut n = 0;
    while let Some((&len, rest)) = ddc.split_first() {
        let len = len as usize;
        if len == 0 || rest.len() < len {
            return Err("device configuration cut off".into());
        }
        command(link, OP_DDC_WRITE, &ddc[..1 + len], Duration::from_secs(2))?;
        ddc = &rest[len..];
        n += 1;
    }
    Ok(n)
}

/// The whole bring-up. `file` returns a firmware file by name (`intel/ibt-….sfi`).
pub fn bring_up(link: &mut dyn Link, file: &dyn Fn(&str) -> Option<Vec<u8>>) -> Outcome {
    let mut v = match read_version(link) {
        Ok(Some(v)) => v,
        _ => return Outcome::NotIntel,
    };
    if v.image == IMG_OPERATIONAL {
        return Outcome::Running;
    }
    let mut used = Vec::new();
    // at most two images: an intermediate loader, then the firmware
    for _ in 0..2 {
        if !matches!(v.image, IMG_BOOTLOADER | IMG_INTERMEDIATE) {
            return Outcome::Failed(format!("unknown image type {:#04x}", v.image));
        }
        let name = format!("{}.sfi", v.file_stem());
        let Some(image) = file(&name) else {
            return Outcome::Failed(format!("firmware file {name} is missing"));
        };
        let started = download(link, &v, &image).and_then(|addr| boot(link, addr));
        if let Err(e) = started {
            return Outcome::Failed(format!("{name}: {e}"));
        }
        used.push(name);
        v = match read_version(link) {
            Ok(Some(v)) => v,
            _ => return Outcome::Failed("no version after the start of the firmware".into()),
        };
        if v.image == IMG_OPERATIONAL {
            break;
        }
    }
    if v.image != IMG_OPERATIONAL {
        return Outcome::Failed("the controller is still in a loader".into());
    }
    // the configuration is optional: without the file the firmware runs with its defaults
    let ddc = format!("{}.ddc", v.file_stem());
    if let Some(data) = file(&ddc) {
        match configure(link, &data) {
            Ok(_) => used.push(ddc),
            Err(e) => return Outcome::Failed(format!("{ddc}: {e}")),
        }
    }
    Outcome::Loaded(used)
}

/// A transport whose controller gets its firmware before the first packet of the host stack
/// passes: the stack then meets a controller with radio.
pub struct WithFirmware {
    inner: Box<dyn crate::runner::Transport>,
    dir: std::path::PathBuf,
    done: bool,
}

struct Over<'a>(&'a mut dyn crate::runner::Transport);

impl Link for Over<'_> {
    fn send(&mut self, packet: &[u8]) -> bool {
        self.0.write(packet).is_ok()
    }
    fn receive(&mut self, timeout: Duration) -> Option<Vec<u8>> {
        self.0.read(timeout).ok().flatten()
    }
}

impl WithFirmware {
    /// Wraps `inner`; firmware files are looked up below `dir` (`<dir>/intel/ibt-….sfi`).
    pub fn new(inner: Box<dyn crate::runner::Transport>, dir: std::path::PathBuf) -> Self {
        Self {
            inner,
            dir,
            done: false,
        }
    }

    fn prepare(&mut self) {
        if std::mem::replace(&mut self.done, true) {
            return;
        }
        let dir = self.dir.clone();
        let outcome = bring_up(&mut Over(self.inner.as_mut()), &|name| {
            std::fs::read(dir.join(name)).ok()
        });
        match outcome {
            Outcome::NotIntel => {}
            Outcome::Running => eprintln!("ultar-btd: Intel controller: firmware runs already"),
            Outcome::Loaded(files) => eprintln!(
                "ultar-btd: Intel controller: firmware started ({})",
                files.join(", ")
            ),
            Outcome::Failed(why) => eprintln!("ultar-btd: Intel controller without radio: {why}"),
        }
    }
}

impl crate::runner::Transport for WithFirmware {
    fn read(&mut self, timeout: Duration) -> std::io::Result<Option<Vec<u8>>> {
        self.prepare();
        self.inner.read(timeout)
    }
    fn read_or_wake(&mut self, timeout: Option<Duration>, waker: &Waker) -> std::io::Result<Wait> {
        self.prepare();
        self.inner.read_or_wake(timeout, waker)
    }
    fn write(&mut self, packet: &[u8]) -> std::io::Result<()> {
        self.prepare();
        self.inner.write(packet)
    }
}

#[cfg(test)]
#[path = "intel_tests.rs"]
mod tests;
