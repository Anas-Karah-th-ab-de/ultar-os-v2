//! Device nodes for privileged system services below `/dev/ultar/`:
//!
//! * `hciN` – the raw HCI transport of USB Bluetooth controller N (`hci.rs`), for the Bluetooth
//!   service; right [`Rights::BLUETOOTH`]; one open descriptor per controller;
//! * `uinput` – virtual keyboards, mice and tablets (`uinput.rs`), for the Bluetooth service and
//!   remote control; right [`Rights::INPUT_INJECT`].
//!
//! * `pcm` – the sound card's running streams (`pcm.rs`) for the call service; right
//!   [`Rights::SOUND`]; one open descriptor at a time.
//! * `pcm-usbN` (`mic-usbN` for a card that only records) – the streams of USB sound card N (`pcm.rs`, transport `gen_xhci/uac.rs`), same
//!   contract and right as `pcm`; one open descriptor per card.
//!   What all of these are (names, sockets): `/proc/ultar/ton` (`tonliste.rs`), same right.
//! * `pcm-mono` – the switch that sums both channels into each, `pcm-weg` – the one between the
//!   speakers and the socket (`pcm.rs`); right [`Rights::SOUND`].
//!
//! * `kamera`, `kamera2` … – the pictures of the USB cameras (`kamera.rs`) for the camera service;
//!   right [`Rights::CAMERA`]; one open descriptor per camera.
//!
//! * `/dev/dri/renderD128` – the GPU for programs (`dri.rs`, Linux `xe` uAPI); for now right
//!   [`Rights::RAW_DEVICE`], and only present once the GT driver published its device record.
//!
//! * `/dev/accel/accel0` – the NPU for programs (`accel.rs`, Linux `ivpu` uAPI); right
//!   [`Rights::RAW_DEVICE`] or `COMPUTE`, present once the NPU driver bound a device.
//!
//! * `/dev/ultar/pci` – the device handle (`pci.rs`): one PCI device the kernel leaves to user mode,
//!   driven by a driver process; right [`Rights::DEVICE_HANDLE`] plus the device in the caller's
//!   device window.
//!
//! * `/dev/net/tun` – a tunnel interface whose packets a program carries (`tun.rs`, Linux layout) for
//!   the VPN; right [`Rights::NET_ADMIN`].
//!
//! The gate of these nodes is their right alone (default deny): `RAW_DEVICE`, `FILE_ADMIN`, the
//! node's owner and mode open nothing here. The nodes report root-owned `0600`.

use ultar_ringe::richtung::Dirs;
use crate::isolation::rights::Rights;
use alloc::string::String;
use alloc::vec::Vec;

pub mod accel;
mod accel_proc;
pub mod dri;
pub mod hci;
pub mod kamera;
pub mod pci;
pub mod pcm;
pub mod tonliste;
pub mod tun;
pub mod uinput;

/// Names below `/dev/` of the controller nodes (index = node number).
const HCI_NODES: [&str; crate::drivers::gen_xhci::bt::MAX_CONTROLLERS] = ["ultar/hci0", "ultar/hci1", "ultar/hci2", "ultar/hci3"];
/// Name below `/dev/` of the virtual input node.
pub const UINPUT_NODE: &str = "ultar/uinput";
/// Names below `/dev/` of the USB sound cards' nodes (index = card number).
const USB_PCM_NODES: [&str; crate::drivers::gen_xhci::uac::MAX_CARDS] = ["ultar/pcm-usb0", "ultar/pcm-usb1", "ultar/pcm-usb2", "ultar/pcm-usb3"];
/// The same for cards that only record (a camera's microphone): no output to choose.
const USB_MIC_NODES: [&str; crate::drivers::gen_xhci::uac::MAX_CARDS] = ["ultar/mic-usb0", "ultar/mic-usb1", "ultar/mic-usb2", "ultar/mic-usb3"];

/// The node `d` (path below `/dev/`) if it is one of these and exists now.
pub fn node(d: &str) -> Option<&'static str> {
    if d == UINPUT_NODE {
        return Some(UINPUT_NODE);
    }
    if d == tun::NODE {
        return Some(tun::NODE);
    }
    if d == pci::NODE {
        return Some(pci::NODE);
    }
    if d == pcm::NODE {
        return pcm::present().then_some(pcm::NODE);
    }
    if d == pcm::MONO_NODE {
        return pcm::present().then_some(pcm::MONO_NODE);
    }
    if d == pcm::ENDS_NODE {
        return pcm::present().then_some(pcm::ENDS_NODE);
    }
    if d == pcm::DISPLAY_NODE {
        return crate::drivers::gen_hda::bild::present().then_some(pcm::DISPLAY_NODE);
    }
    if kamera::index(d).is_some() {
        return kamera::node(d);
    }
    if d == dri::NODE {
        return dri::present().then_some(dri::NODE);
    }
    if d == accel::NODE {
        return accel::present().then_some(accel::NODE);
    }
    if let Some(i) = usb_pcm_index(d) {
        let plays = USB_PCM_NODES[i] == d;
        let bridged = pcm::usb_bridged(i) && pci::ton::usb_plays(i) == Some(plays);
        let there = bridged || crate::drivers::gen_xhci::uac::nodes().contains(&(i, plays));
        return there.then_some(if plays { USB_PCM_NODES[i] } else { USB_MIC_NODES[i] });
    }
    let i = HCI_NODES.iter().position(|n| *n == d)?;
    hci_nodes().contains(&(i as u8)).then_some(HCI_NODES[i])
}

/// The names in `/dev/ultar` that belong to this module.
pub fn names() -> Vec<String> {
    let mut v: Vec<String> = hci_nodes().into_iter().map(|i| alloc::format!("hci{i}")).collect();
    v.push(String::from("uinput"));
    v.push(String::from("pci"));
    if pcm::present() {
        v.push(String::from("pcm"));
        v.push(String::from("pcm-mono"));
        v.push(String::from("pcm-weg"));
    }
    if crate::drivers::gen_hda::bild::present() {
        v.push(String::from("pcm-bild"));
    }
    let mut usb = crate::drivers::gen_xhci::uac::nodes();
    for i in (0..pci::ton::MAX_USB).filter(|&i| pcm::usb_bridged(i)) {
        usb.push((i, pci::ton::usb_plays(i).unwrap_or(true)));
    }
    v.extend(usb.into_iter().map(|(i, plays)| alloc::format!("{}-usb{i}", if plays { "pcm" } else { "mic" })));
    v.extend(kamera::names().filter_map(|n| n.strip_prefix("ultar/")).map(String::from));
    v
}

/// The right that opens the node at host path `path`, if it is one of these.
pub fn right_for(path: &str) -> Option<Rights> {
    let d = path.strip_prefix("/dev/")?;
    if d == UINPUT_NODE {
        Some(Rights::INPUT_INJECT)
    } else if d == tun::NODE {
        Some(Rights::NET_ADMIN)
    } else if [pcm::NODE, pcm::MONO_NODE, pcm::ENDS_NODE, pcm::DISPLAY_NODE].contains(&d) || usb_pcm_index(d).is_some() {
        Some(Rights::SOUND)
    } else if kamera::index(d).is_some() {
        Some(Rights::CAMERA)
    } else if d == pci::NODE {
        Some(pci::RIGHT)
    } else if d == dri::NODE {
        Some(dri::RIGHT)
    } else if d == accel::NODE {
        Some(accel::RIGHT)
    } else if HCI_NODES.contains(&d) {
        Some(Rights::BLUETOOTH)
    } else {
        None
    }
}

/// Number of USB sound card node `d` (`ultar/pcm-usbN`, `ultar/mic-usbN`).
fn usb_pcm_index(d: &str) -> Option<usize> {
    USB_PCM_NODES.iter().position(|n| *n == d).or_else(|| USB_MIC_NODES.iter().position(|n| *n == d))
}

/// Whether `rights` open the service node at host path `path` (`None`: it is not one). Each node opens
/// with its own right; the GPU's and the NPU's node also for a program that may only compute on
/// them (`COMPUTE`).
pub fn opens(path: &str, rights: Rights) -> Option<bool> {
    let need = right_for(path)?;
    let compute = matches!(path.strip_prefix("/dev/"), Some(dri::NODE | accel::NODE)) && rights.has(Rights::COMPUTE);
    Some(rights.has(need) || compute)
}

/// Bluetooth controller nodes that exist: the kernel driver's and the one behind a driver process.
fn hci_nodes() -> Vec<u8> {
    let mut v = crate::drivers::gen_xhci::bt::nodes();
    v.extend(pci::hci::index());
    v.sort_unstable();
    v
}

/// Number of controller node `d` (`ultar/hciN`).
fn hci_index(d: &str) -> Option<u8> {
    HCI_NODES.iter().position(|n| *n == d).map(|i| i as u8)
}

/// Open node `d` (a name from [`node`]) for a caller holding `rights`; `flags`: those of the call (its access mode
/// names the directions of a sound card).
pub fn open(d: &str, rights: Rights, flags: u64) -> Result<crate::proc::FdKind, i64> {
    if !opens(&alloc::format!("/dev/{d}"), rights).ok_or(-ENOENT)? {
        return Err(-EACCES);
    }
    if d == tun::NODE {
        return Ok(tun::open());
    }
    if d == pci::NODE {
        return pci::open();
    }
    if d == dri::NODE {
        return dri::open();
    }
    if d == accel::NODE {
        return accel::open();
    }
    if d == pcm::NODE {
        return pcm::open(Dirs::of_open(flags));
    }
    if d == pcm::MONO_NODE {
        return pcm::open_mono();
    }
    if d == pcm::ENDS_NODE {
        return pcm::open_ends();
    }
    if d == pcm::DISPLAY_NODE {
        return pcm::open_display(Dirs::of_open(flags));
    }
    if let Some(i) = usb_pcm_index(d) {
        return pcm::open_usb(i, Dirs::of_open(flags));
    }
    if let Some((which, full)) = kamera::index(d) {
        return kamera::open(which, full);
    }
    match hci_index(d) {
        Some(i) => hci::open(i),
        None => Ok(uinput::open()),
    }
}

/// `st_rdev` of a node: character major 10 (misc) like Linux, minor 223 for `uinput` and
/// 240 + N for `hciN`.
pub fn rdev(d: &str) -> Option<u64> {
    if d == UINPUT_NODE {
        return Some(10 << 8 | 223);
    }
    if d == tun::NODE {
        // as on Linux
        return Some(10 << 8 | 200);
    }
    if d == pci::NODE {
        // misc major, a minor of its own
        return Some(10 << 8 | 239);
    }
    if d == dri::NODE {
        // DRM major 226, render nodes start at minor 128
        return Some(226 << 8 | 128);
    }
    if d == accel::NODE {
        // compute accelerators: major 261
        return Some(261 << 8);
    }
    if d == pcm::NODE {
        // sound major 116 like Linux ALSA
        return Some(116 << 8 | 16);
    }
    if d == pcm::MONO_NODE {
        // a control node of the same card
        return Some(116 << 8);
    }
    if d == pcm::ENDS_NODE {
        // another one
        return Some(116 << 8 | 1);
    }
    if let Some(i) = usb_pcm_index(d) {
        // further cards of the sound major
        return Some(116 << 8 | (32 + i as u64));
    }
    if let Some((which, full)) = kamera::index(d) {
        // video4linux major 81
        return Some(81 << 8 | (2 * which as u64 + u64::from(full)));
    }
    hci_index(d).map(|i| 10 << 8 | (240 + i as u64))
}

pub(crate) const ENOENT: i64 = 2;
pub(crate) const ENOTTY: i64 = 25;
pub(crate) const EIO: i64 = 5;
pub(crate) const EBADF: i64 = 9;
pub(crate) const EAGAIN: i64 = 11;
pub(crate) const EBUSY: i64 = 16;
pub(crate) const ENODEV: i64 = 19;
pub(crate) const EINVAL: i64 = 22;
pub(crate) const ENOSPC: i64 = 28;
pub(crate) const EACCES: i64 = 13;
pub(crate) const EFAULT: i64 = 14;
pub(crate) const ENOMEM: i64 = 12;
