//! Target `usb`: what a USB device hands the system (OFFEN-PLAN 7.30 (b)). Every byte comes from
//! the device, which may be built to attack (a "BadUSB" stick, a modified mouse, a cable with a
//! chip): descriptors are read before any driver is chosen. Code under test:
//!
//! * the USB driver process `ultar-usbtreiber` (the system's xHCI driver in user mode): interfaces
//!   of a configuration, boot devices, storage, Bluetooth, hubs, CDC-ECM/RNDIS, video (UVC), the
//!   HID pointer reader and its reports, the streams it puts together (H4, UVC frames, RNDIS);
//! * `ultar-uac` (USB sound: streaming interfaces, formats, rates, the 2.0 clocks and feedback),
//!   used by kernel and process;
//! * `ultar-usbnetz` (USB networking: CDC-NCM blocks NTB16/NTB32 and the gathering of sent
//!   frames, AX88179 and RTL8153 receive transfers, the vendor interface of a configuration);
//! * the kernel's HID report reader `gen_xhci/hid.rs` (via `ultar-fuzz-kern`, unchanged).
//!
//! The flags (first byte, low two bits) choose:
//!
//! * 0: a configuration descriptor, read by every function finder;
//! * 1: a HID report descriptor (first piece), then input reports (further pieces) – both readers;
//! * 2: transfers: each piece goes through the stream assemblers and the small readers
//!   (hub descriptor, BOT status, capacity, sense, ECM notice and MAC string, RNDIS, boot reports);
//! * 3: a device descriptor (first piece) and the strings of a sound card, answer by answer.
//!
//! A sequence is `[control u8][length u16 LE][bytes]…`, as in `netproto`.
//!
//! Besides "no panic, no overflow" a few properties are checked: the interface reader keeps its
//! limits; a field the kernel's HID reader reports is 1 to 32 bits wide (it reads it bit by bit);
//! a sound format offers the rate it calls its best; what a card says of itself adds no line to
//! the kernel's report about it.

use ultar_fuzz_kern::hid as kern_hid;
use ultar_uac::{desc as uac, who};
use ultar_usbtreiber::{bot, ecm, hci, hid, hub, input, interfaces, rndis, uvc, MAX_INTERFACES};

/// The pieces of a sequence: (control, bytes).
fn pieces(mut data: &[u8]) -> Vec<(u8, &[u8])> {
    let mut out = Vec::new();
    while data.len() >= 3 && out.len() < 32 {
        let len = usize::from(u16::from_le_bytes([data[1], data[2]])).min(data.len() - 3);
        out.push((data[0], &data[3..3 + len]));
        data = &data[3 + len..];
    }
    out
}

fn sequence(items: &[(u8, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    for (control, bytes) in items {
        out.push(*control);
        out.extend_from_slice(&(bytes.len() as u16).to_le_bytes());
        out.extend_from_slice(bytes);
    }
    out
}

/// Every reader of a configuration descriptor.
fn configuration(cd: &[u8]) {
    let ifs = interfaces(cd);
    assert!(ifs.len() <= MAX_INTERFACES, "{} interfaces", ifs.len());
    for i in &ifs {
        assert!(i.eps.len() <= 8, "{} endpoints", i.eps.len());
        let _ = ultar_usbtreiber::boot_device(i);
    }
    let _ = (bot::function(&ifs), hci::layout(&ifs), hub::interface(&ifs));
    let _ = (ecm::find(cd), ecm::find_rndis(cd), ecm::function(cd, true));
    let _ = ecm::choose(
        &[
            cd.to_vec(),
            cd.get(cd.len() / 2..).unwrap_or_default().to_vec(),
        ],
        false,
    );
    if let Some(video) = uvc::layout(cd) {
        let _ = uvc::alt_order(&video.alts, uvc::max_payload(cd));
    }
    for alt in uac::alts(cd) {
        let _ = (alt.records(), alt.frame());
        if let Some(rate) = alt.best_rate() {
            assert!(alt.offers(rate), "best rate {rate} not offered by {alt:?}");
        }
    }
    let _ = uac::layout(cd);
    for s in ultar_uac::v2::streams(cd) {
        assert!(matches!(s.subslot, 2..=4), "subslot {}", s.subslot);
    }
    let _ = uac::layout_with(cd, |_| Some(cd.get(..cd.len().min(64)).unwrap_or_default().to_vec()));
    let _ = ultar_usbnetz::hersteller::schnittstelle(cd);
    let _ = ultar_usbnetz::buendler::ausgabe(cd);
}

/// One transfer through the network chips' and NCM's readers; every frame lies inside it.
fn net_transfer(b: &[u8]) {
    let inside = |f: &[(usize, usize)]| f.iter().all(|&(at, len)| at + len <= b.len());
    if let Ok(f) = ultar_usbnetz::ntb32::rahmen_alle(b) {
        assert!(inside(&f), "NCM frame outside its block");
    }
    assert!(inside(&ultar_usbnetz::ax88179::empfang(b)), "AX88179 frame outside");
    assert!(inside(&ultar_usbnetz::rtl8153::empfang(b)), "RTL8153 frame outside");
    let _ = ultar_uac::pace::feedback_rate(b, b.len().is_multiple_of(2));
}

/// A HID report descriptor and reports, through the process's and the kernel's reader.
fn reports(items: &[(u8, &[u8])]) {
    let Some((_, desc)) = items.first() else {
        return;
    };
    let pointer = hid::pointer(desc);
    if let Some(p) = &pointer {
        let _ = p.area();
    }
    let layout = kern_hid::parse(desc);
    let _ = kern_hid::keyboard(desc);
    if let Some(l) = &layout {
        let fields = [Some(&l.x), Some(&l.y), l.wheel.as_ref()];
        for f in fields.into_iter().flatten().chain(l.buttons.iter()) {
            assert!(
                (1..=32).contains(&f.size),
                "kernel HID field of {} bits",
                f.size
            );
        }
    }
    let mut held = 0u8;
    for (_, report) in &items[1..] {
        if let Some(p) = &pointer {
            if let Some((_, now)) = hid::events(p, held, report) {
                held = now;
            }
        }
        if let Some(l) = &layout {
            let data = report.get(1..).unwrap_or_default();
            let fields = [Some(&l.x), Some(&l.y), l.wheel.as_ref()];
            for f in fields.into_iter().flatten().chain(l.buttons.iter()) {
                let _ = f.read(data);
            }
        }
    }
}

/// Transfers through the assemblers and the small readers.
fn transfers(items: &[(u8, &[u8])]) {
    let (mut events, mut acl) = (hci::Stream::default(), hci::Stream::default());
    let mut frames = uvc::Frames::default();
    let mut last_keys = [0u8; 8];
    let mut last_buttons = 0u8;
    for &(control, b) in items {
        let stream = if control & 1 != 0 {
            &mut acl
        } else {
            &mut events
        };
        for record in stream.put(control & 1 != 0, b) {
            let _ = hci::out(&record);
        }
        if control & 0x40 != 0 {
            events.reset();
        }
        if control & 0x20 != 0 {
            // another picture format is chosen in the middle of a stream
            let kinds = [uvc::Kind::Mjpeg, uvc::Kind::Yuy2, uvc::Kind::Nv12];
            let kind = kinds[usize::from(control >> 6) % 3];
            frames.begin(kind, (u16::from(control & 0x1f) * 2, 16));
        }
        frames.put(b, control & 2 == 0);
        if let Some(picture) = frames.ready.take() {
            assert!(uvc::usable(&picture), "a picture of {} octets nobody can use", picture.len());
        }
        if let Some(p) = uvc::raw::read(b) {
            let colours = p.ycbcr();
            assert_eq!(colours.len(), usize::from(p.width) * usize::from(p.height) * 3);
        }
        let _ = (hci::out(b), hub::descriptor(b, control & 4 != 0));
        let _ = (bot::csw(b, 7, 512), bot::capacity(b), bot::sense_key(b));
        let _ = (ecm::mac(b), ecm::notice(control >> 4, b));
        let _ = (rndis::completed(b, 0x8000_0002, 1), rndis::address(b, 1));
        let mut rest = b;
        while let Some((packet, used)) = rndis::frame(rest) {
            assert!(
                used > 0 && used <= rest.len(),
                "RNDIS frame used {used} of {}",
                rest.len()
            );
            let _ = packet;
            rest = &rest[used..];
        }
        let _ = uvc::max_payload(b);
        let _ = input::keyboard(&last_keys, b);
        if let Some(now) = b.get(..8) {
            last_keys.copy_from_slice(now);
        }
        let _ = input::mouse(last_buttons, b);
        last_buttons = b.first().copied().unwrap_or(0);
        net_transfer(b);
    }
}

/// What a sound card says of itself: the report has its own lines, each once, and no other.
fn who(items: &[(u8, &[u8])]) {
    let Some((_, device)) = items.first() else {
        return;
    };
    let mut said = items[1..].iter();
    let strings = who::strings(device, |_| said.next().map(|(_, b)| b.to_vec()));
    let report = who::report(device, "1", &strings);
    let mut known = ["kennung", "ort", "hersteller", "name", "serie"].iter();
    for line in report.lines() {
        let key = line.split('=').next();
        assert!(known.any(|k| key == Some(*k)), "{line:?} in {report:?}");
    }
    let taken = who::checked(&report, "0");
    assert_eq!(taken, report.replacen("\nort=1", "\nort=0-1", 1));
}

/// Start inputs: a boot keyboard's configuration, a tablet's report descriptor with reports, and
/// transfers (an H4 event, a hub descriptor, a BOT status), a headset with a name.
pub fn seeds() -> Vec<Vec<u8>> {
    let mut config = vec![0];
    config.extend_from_slice(&KEYBOARD_CONFIG);
    let mut mouse = vec![1];
    mouse.extend(sequence(&[
        (0, &TABLET_REPORT),
        (0, &[1, 0x00, 0x40, 0x00, 0x40, 0xff]),
        (0, &[0, 0, 0, 0, 0, 0]),
    ]));
    let mut xfer = vec![2];
    xfer.extend(sequence(&[
        (0, &[0x04, 0x0e, 0x04, 0x01, 0x03, 0x0c, 0x00]),
        (4, &[0x09, 0x29, 0x04, 0x00, 0x00, 0x32, 0x64, 0x00, 0xff]),
        (0, &[0x55, 0x53, 0x42, 0x53, 7, 0, 0, 0, 0, 0, 0, 0, 0]),
    ]));
    let mut headset = vec![3];
    headset.extend(sequence(&[
        (0, &[18, 1, 0, 2, 0, 0, 0, 64, 0x6d, 4, 0x8f, 0x0a, 0, 1, 1, 2, 0, 1]),
        (0, &[4, 3, 9, 4]),
        (0, &[8, 3, b'L', 0, b'o', 0, b'g', 0]),
        (0, &[8, 3, b'H', 0, b'\n', 0, b'4', 0]),
    ]));
    vec![config, mouse, xfer, headset]
}

/// A boot keyboard: configuration, interface 03/01/01, HID descriptor, interrupt-IN endpoint.
const KEYBOARD_CONFIG: [u8; 34] = [
    0x09, 0x02, 0x22, 0x00, 0x01, 0x01, 0x00, 0xa0, 0x32, // configuration
    0x09, 0x04, 0x00, 0x00, 0x01, 0x03, 0x01, 0x01, 0x00, // interface
    0x09, 0x21, 0x11, 0x01, 0x00, 0x01, 0x22, 0x3f, 0x00, // HID
    0x07, 0x05, 0x81, 0x03, 0x08, 0x00, 0x0a, // endpoint 1 IN, interrupt
];

/// The report descriptor of QEMU's `usb-tablet`: three buttons, absolute X and Y, a wheel.
const TABLET_REPORT: [u8; 74] = [
    0x05, 0x01, 0x09, 0x02, 0xa1, 0x01, 0x09, 0x01, 0xa1, 0x00, 0x05, 0x09, 0x19, 0x01, 0x29, 0x03,
    0x15, 0x00, 0x25, 0x01, 0x95, 0x03, 0x75, 0x01, 0x81, 0x02, 0x95, 0x01, 0x75, 0x05, 0x81, 0x01,
    0x05, 0x01, 0x09, 0x30, 0x09, 0x31, 0x15, 0x00, 0x26, 0xff, 0x7f, 0x35, 0x00, 0x46, 0xff, 0x7f,
    0x75, 0x10, 0x95, 0x02, 0x81, 0x02, 0x05, 0x01, 0x09, 0x38, 0x15, 0x81, 0x25, 0x7f, 0x35, 0x00,
    0x45, 0x00, 0x75, 0x08, 0x95, 0x01, 0x81, 0x06, 0xc0, 0xc0,
];

/// See the module documentation.
pub fn run(data: &[u8]) {
    let flags = data.first().copied().unwrap_or(0);
    let rest = data.get(1..).unwrap_or_default();
    match flags & 3 {
        0 => configuration(rest),
        1 => reports(&pieces(rest)),
        3 => who(&pieces(rest)),
        _ => transfers(&pieces(rest)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_seeds_reach_the_drivers() {
        let ifs = interfaces(&KEYBOARD_CONFIG);
        assert_eq!(ifs.len(), 1);
        assert!(ultar_usbtreiber::boot_device(&ifs[0]).is_some());
        assert!(hid::pointer(&TABLET_REPORT).is_some(), "process reader");
        let pointer = hid::pointer(&TABLET_REPORT).unwrap();
        assert!(
            hid::events(&pointer, 0, &[1, 0, 0x40, 0, 0x40, 0]).is_some(),
            "report read"
        );
        assert!(kern_hid::parse(&TABLET_REPORT).is_some(), "kernel reader");
        assert!(hub::descriptor(&[0x09, 0x29, 0x04, 0, 0, 0x32, 0x64], false).is_some());
        for seed in seeds() {
            run(&seed);
        }
    }

    /// Findings of 20.12.2026 in the kernel's reader (`gen_xhci/hid.rs`): a Report Size of 0 was
    /// taken as a field (its reader computes `size - 1`), and a Report Count of 2^32-1 kept the
    /// kernel in its loop for every Input item while the bit position wrapped.
    #[test]
    fn the_kernel_reader_bounds_what_the_device_counts() {
        let mut zero = TABLET_REPORT;
        zero[23] = 0; // Report Size 1 of the buttons -> 0
        let l = kern_hid::parse(&zero).expect("X and Y are still there");
        assert!(l.buttons.is_empty(), "{:?}", l.buttons);
        // Report Count 0xffffffff, Report Size 1, Input (variable) ahead of the tablet's items
        let mut huge = vec![
            0x05, 0x09, 0x09, 0x01, 0x75, 0x01, 0x97, 0xff, 0xff, 0xff, 0xff, 0x81, 0x02,
        ];
        huge.extend_from_slice(&TABLET_REPORT);
        let started = std::time::Instant::now();
        assert!(
            kern_hid::parse(&huge).is_none(),
            "a report larger than 512 bits is not read"
        );
        assert!(started.elapsed().as_secs() < 1, "{:?}", started.elapsed());
    }
}
