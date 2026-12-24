//! USB Video Class 1.1/1.5 with MJPEG pictures, as far as a camera for calls and photos needs it:
//! the descriptors of the video interfaces, the choice of picture size and alternate setting, the
//! probe/commit structure and putting pictures together from the payloads of the isochronous or the
//! bulk endpoint (UVC 1.1 §2.4.3). The same rules as the kernel's driver (`drivers/gen_xhci/uvc.rs`);
//! everything here is the word of a foreign device and bounded.

/// Largest picture accepted (bytes); a larger one is a broken or hostile device.
pub const MAX_FRAME: usize = 1 << 20;
/// Width and height asked for (video calls: small pictures at little bandwidth).
pub const WANT: (u16, u16) = (320, 240);
/// Width and height of the full picture (photos, scans).
pub const WANT_FULL: (u16, u16) = (1280, 720);
/// 15 pictures a second, in 100-ns units.
const INTERVAL_15FPS: u32 = 666_666;
/// Most frame sizes and alternate settings taken from one configuration.
const FRAMES_MAX: usize = 32;
const ALTS_MAX: usize = 16;

/// Class requests and the controls of the streaming interface.
pub const SET_CUR: u8 = 0x01;
pub const GET_CUR: u8 = 0x81;
pub const VS_PROBE: u16 = 1;
pub const VS_COMMIT: u16 = 2;

/// An alternate setting of the streaming interface with its isochronous IN endpoint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Alt {
    pub alt: u8,
    /// Endpoint address.
    pub ep: u8,
    /// `wMaxPacketSize` as in the descriptor (with the high-bandwidth bits).
    pub mps: u16,
    pub interval: u8,
    /// A bulk endpoint, not an isochronous one.
    pub bulk: bool,
}

impl Alt {
    /// Bytes per service interval (packet size × transactions).
    pub fn payload(&self) -> usize {
        (self.mps & 0x7ff) as usize * (((self.mps >> 11) & 3) as usize + 1)
    }
}

/// What the descriptors say about a camera.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    /// Video control and video streaming interface.
    pub vc: u8,
    pub vs: u8,
    /// `bcdUVC` of the class header.
    pub uvc: u16,
    /// MJPEG `bFormatIndex`.
    pub format: u8,
    /// The frame of a call (`bFrameIndex`, width, height) and that of the full picture.
    pub frame: (u8, u16, u16),
    pub full: (u8, u16, u16),
    /// Alternate settings with an isochronous IN endpoint, smallest payload first; without one
    /// those with a bulk IN endpoint.
    pub alts: Vec<Alt>,
}

/// Reads the camera layout from a configuration descriptor (`None`: no MJPEG camera there).
pub fn layout(cd: &[u8]) -> Option<Layout> {
    let mut l = Layout {
        vc: 0xff,
        vs: 0xff,
        uvc: 0x0100,
        format: 0,
        frame: (0, 0, 0),
        full: (0, 0, 0),
        alts: Vec::new(),
    };
    let mut frames: Vec<(u8, u16, u16)> = Vec::new();
    // (interface, alternate setting, class, subclass) of the descriptors being read
    let mut cur = (0u8, 0u8, 0u8, 0u8);
    let mut mjpeg = false;
    let mut o = 0usize;
    while o + 2 <= cd.len() {
        let n = cd[o] as usize;
        if n < 2 || o + n > cd.len() {
            break;
        }
        let d = &cd[o..o + n];
        match d[1] {
            4 if n >= 9 => {
                cur = (d[2], d[3], d[5], d[6]);
                if (cur.2, cur.3) == (0x0E, 1) && l.vc == 0xff {
                    l.vc = cur.0;
                }
                if (cur.2, cur.3) == (0x0E, 2) && l.vs == 0xff {
                    l.vs = cur.0;
                }
            }
            0x24 if cur.2 == 0x0E => class_desc(&mut l, &mut frames, &mut mjpeg, cur, d),
            5 if n >= 7 && (cur.2, cur.3) == (0x0E, 2) && cur.0 == l.vs => {
                let (input, bulk) = (d[2] & 0x80 != 0, d[3] & 3 == 2);
                let iso = d[3] & 3 == 1 && cur.1 != 0;
                if input && (iso || bulk) && l.alts.len() < ALTS_MAX {
                    let mps = u16::from_le_bytes([d[4], d[5]]);
                    let alt = cur.1;
                    l.alts.push(Alt {
                        alt,
                        ep: d[2],
                        mps,
                        interval: d[6],
                        bulk,
                    });
                }
            }
            _ => {}
        }
        o += n;
    }
    if l.alts.iter().any(|a| !a.bulk) {
        l.alts.retain(|a| !a.bulk);
    }
    if l.vc == 0xff || l.vs == 0xff || l.format == 0 || l.alts.is_empty() {
        return None;
    }
    l.frame = choose(&frames)?;
    l.full = choose_full(&frames)?;
    l.alts.sort_by_key(|a| a.payload());
    Some(l)
}

/// A class-specific interface descriptor (`d`) of interface `cur`.
fn class_desc(
    l: &mut Layout,
    frames: &mut Vec<(u8, u16, u16)>,
    mjpeg: &mut bool,
    cur: (u8, u8, u8, u8),
    d: &[u8],
) {
    match (cur.3, d.get(2).copied()) {
        // VC_HEADER: bcdUVC
        (1, Some(1)) if d.len() >= 5 => l.uvc = u16::from_le_bytes([d[3], d[4]]),
        // VS_FORMAT_MJPEG: the first one is used; other formats end its frames
        (2, Some(6)) if d.len() >= 4 => {
            *mjpeg = l.format == 0;
            if *mjpeg {
                l.format = d[3];
            }
        }
        (2, Some(0x04 | 0x10 | 0x0C)) => *mjpeg = false,
        // VS_FRAME_MJPEG
        (2, Some(7)) if *mjpeg && d.len() >= 9 && frames.len() < FRAMES_MAX => {
            let w = u16::from_le_bytes([d[5], d[6]]);
            let h = u16::from_le_bytes([d[7], d[8]]);
            frames.push((d[3], w, h));
        }
        _ => {}
    }
}

fn area(f: &(u8, u16, u16)) -> u32 {
    u32::from(f.1) * u32::from(f.2)
}

/// The frame of a call: exactly [`WANT`], else the smallest at least as large, else the largest.
pub fn choose(frames: &[(u8, u16, u16)]) -> Option<(u8, u16, u16)> {
    if let Some(f) = frames.iter().find(|f| (f.1, f.2) == WANT) {
        return Some(*f);
    }
    let big = frames.iter().filter(|f| f.1 >= WANT.0 && f.2 >= WANT.1);
    big.min_by_key(|f| area(f))
        .or_else(|| frames.iter().max_by_key(|f| area(f)))
        .copied()
}

/// The frame of the full picture: exactly [`WANT_FULL`], else the largest that is not larger,
/// else the smallest there is.
pub fn choose_full(frames: &[(u8, u16, u16)]) -> Option<(u8, u16, u16)> {
    if let Some(f) = frames.iter().find(|f| (f.1, f.2) == WANT_FULL) {
        return Some(*f);
    }
    let fits = frames
        .iter()
        .filter(|f| f.1 <= WANT_FULL.0 && f.2 <= WANT_FULL.1);
    fits.max_by_key(|f| area(f))
        .or_else(|| frames.iter().min_by_key(|f| area(f)))
        .copied()
}

/// Length of the probe/commit structure for a class version.
pub fn probe_len(uvc: u16) -> usize {
    match uvc {
        0..=0x010f => 26,
        0x0110..=0x014f => 34,
        _ => 48,
    }
}

/// The probe structure asking for `format`/`frame` at 15 pictures a second.
pub fn probe(len: usize, format: u8, frame: u8) -> Vec<u8> {
    let mut p = vec![0u8; len.max(26)];
    p[0] = 1; // bmHint: keep the frame interval
    p[2] = format;
    p[3] = frame;
    p[4..8].copy_from_slice(&INTERVAL_15FPS.to_le_bytes());
    p
}

/// `dwMaxPayloadTransferSize` of a probe answer.
pub fn max_payload(p: &[u8]) -> usize {
    p.get(22..26)
        .map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
}

/// The alternate settings to try for a payload, best first: those that carry it from the
/// largest down (a large payload per interval finishes a picture in few intervals), else the
/// largest there is.
pub fn alt_order(alts: &[Alt], payload: usize) -> Vec<Alt> {
    let mut v: Vec<Alt> = alts
        .iter()
        .filter(|a| a.payload() >= payload)
        .rev()
        .copied()
        .collect();
    if v.is_empty() {
        v.extend(alts.last().copied());
    }
    v
}

/// Puts pictures together from payloads.
#[derive(Default)]
pub struct Frames {
    asm: Vec<u8>,
    fid: Option<bool>,
    bad: bool,
    /// The newest finished picture not handed on yet.
    pub ready: Option<Vec<u8>>,
    /// Payload bytes, ends of frames and dropped frames seen.
    pub counts: [u64; 3],
}

impl Frames {
    /// One payload (`ok`: the transfer completed without error).
    pub fn put(&mut self, payload: &[u8], ok: bool) {
        if !ok {
            self.bad = true;
            return;
        }
        let Some(&hlen) = payload.first() else {
            return;
        };
        self.counts[0] += payload.len() as u64;
        let hlen = hlen as usize;
        if hlen < 2 || hlen > payload.len() {
            return;
        }
        let info = payload[1];
        let fid = info & 1 != 0;
        if self.fid.is_some_and(|f| f != fid) && !self.asm.is_empty() {
            self.finish();
        }
        self.fid = Some(fid);
        if info & 0x40 != 0 {
            self.bad = true;
        }
        let data = &payload[hlen..];
        if self.asm.len() + data.len() > MAX_FRAME {
            self.bad = true;
        } else {
            self.asm.extend_from_slice(data);
        }
        if info & 2 != 0 {
            self.finish();
        }
    }

    /// End of a picture: keep it when whole and a JPEG.
    fn finish(&mut self) {
        let pic = std::mem::take(&mut self.asm);
        let whole = !self.bad && pic.len() > 4 && pic[..2] == [0xFF, 0xD8];
        self.counts[1] += 1;
        self.counts[2] += u64::from(!whole);
        self.bad = false;
        if whole {
            self.ready = Some(pic);
        }
    }

    /// Start over (stream stopped or restarted; the counts stay).
    pub fn reset(&mut self) {
        self.asm = Vec::new();
        self.fid = None;
        self.bad = false;
        self.ready = None;
    }
}

/// A payload of a bulk endpoint (UVC 1.1 §2.4.3.2.2): longer than one transfer; it ends with a
/// short transfer, or when it is as long as the camera said at the probe.
#[derive(Default)]
pub struct Payload {
    buf: Vec<u8>,
    /// Octets of it so far, also of one that is given up.
    seen: usize,
    /// It ends after so many octets at the latest.
    max: usize,
    lost: bool,
}

impl Payload {
    /// Payloads of a camera that asked for `max` octets each (0: it said nothing).
    pub fn new(max: usize) -> Payload {
        let most = MAX_FRAME + 256;
        Payload {
            max: if max == 0 { most } else { max.min(most) },
            ..Payload::default()
        }
    }

    /// One transfer (`short`: it brought less than asked for); a whole payload goes to `frames`.
    pub fn add(&mut self, data: &[u8], short: bool, ok: bool, frames: &mut Frames) {
        self.seen += data.len();
        if !ok || self.seen > self.max {
            self.lost = true;
        } else {
            self.buf.extend_from_slice(data);
        }
        if short || self.seen >= self.max {
            frames.put(&self.buf, !self.lost);
            (self.seen, self.lost) = (0, false);
            self.buf.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn iface(n: u8, alt: u8, sub: u8) -> Vec<u8> {
        vec![9, 4, n, alt, 1, 0x0E, sub, 0, 0]
    }
    fn frame(i: u8, w: u16, h: u16) -> Vec<u8> {
        let (w, h) = (w.to_le_bytes(), h.to_le_bytes());
        vec![
            30, 0x24, 7, i, 0, w[0], w[1], h[0], h[1], 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0,
        ]
    }
    fn endpoint(alt_mps: u16) -> Vec<u8> {
        let m = alt_mps.to_le_bytes();
        vec![7, 5, 0x81, 5, m[0], m[1], 1]
    }

    /// A camera as a C920 describes itself, cut down: control interface, MJPEG with three
    /// sizes, an uncompressed format after it, three alternate settings.
    fn camera() -> Vec<u8> {
        let mut cd = vec![9, 2, 0, 0, 2, 1, 0, 0x80, 250];
        cd.extend(iface(0, 0, 1));
        cd.extend([13, 0x24, 1, 0x10, 0x01, 0, 0, 0, 0, 0, 0, 1, 1]);
        cd.extend(iface(1, 0, 2));
        cd.extend([11, 0x24, 6, 2, 3, 0, 1, 0, 0, 0, 0]);
        cd.extend(frame(1, 640, 480));
        cd.extend(frame(2, 320, 240));
        cd.extend(frame(3, 1280, 720));
        // uncompressed: its frames are not MJPEG frames
        cd.extend([27, 0x24, 4, 1, 1]);
        cd.extend([0u8; 22]);
        cd.extend(frame(1, 160, 120));
        for (alt, mps) in [(1u8, 0x00c0u16), (3, 0x1400), (2, 0x0400)] {
            cd.extend(iface(1, alt, 2));
            cd.extend(endpoint(mps));
        }
        cd
    }

    #[test]
    fn layout_of_a_camera() {
        let l = layout(&camera()).expect("camera");
        assert_eq!((l.vc, l.vs, l.uvc, l.format), (0, 1, 0x0110, 2));
        assert_eq!(l.frame, (2, 320, 240));
        assert_eq!(l.full, (3, 1280, 720));
        let alts: Vec<(u8, usize)> = l.alts.iter().map(|a| (a.alt, a.payload())).collect();
        assert_eq!(alts, [(1, 192), (2, 1024), (3, 3072)]);
        assert_eq!(probe_len(l.uvc), 34);
        // a cut descriptor ends the reading without a panic
        let cd = camera();
        for cut in 0..cd.len() {
            let _ = layout(&cd[..cut]);
        }
        // no MJPEG format: not a camera of this driver
        let mut plain = camera();
        let at = plain
            .windows(3)
            .position(|w| w == [11, 0x24, 6])
            .expect("format");
        plain[at + 2] = 5;
        assert!(layout(&plain).is_none());
    }

    /// A camera whose only video endpoint is a bulk one in setting 0 (OFFEN-PLAN 4.19); beside an
    /// isochronous one the bulk endpoint is not used.
    #[test]
    fn a_camera_with_a_bulk_endpoint_is_one_too() {
        let mut cd = camera();
        let first = cd
            .windows(4)
            .position(|w| w == [9, 4, 1, 1])
            .expect("setting 1");
        let settings = cd.split_off(first);
        cd.extend([7, 5, 0x82, 2, 0x00, 0x02, 0]);
        let l = layout(&cd).expect("bulk camera");
        let alt = l.alts[0];
        assert_eq!(
            (l.alts.len(), alt.alt, alt.ep, alt.bulk),
            (1, 0, 0x82, true)
        );
        assert_eq!(l.frame, (2, 320, 240));
        assert_eq!(alt_order(&l.alts, 16_384), [alt]);
        cd.extend(settings);
        let both = layout(&cd).expect("both").alts;
        assert!(both.len() == 3 && both.iter().all(|a| !a.bulk));
    }

    #[test]
    fn bulk_payloads_are_put_together_from_transfers() {
        let (mut f, mut p) = (Frames::default(), Payload::new(12));
        // ends at the length the camera said (three transfers of 4), the next one short
        p.add(&[2, 0x00, 0xFF, 0xD8], false, true, &mut f);
        p.add(&[1, 2, 3, 4], false, true, &mut f);
        assert_eq!(f.counts[0], 0, "not whole yet");
        p.add(&[5, 6, 7, 8], false, true, &mut f);
        assert_eq!(f.counts[0], 12);
        p.add(&[2, 0x02, 9], true, true, &mut f);
        let whole = vec![0xFF, 0xD8, 1, 2, 3, 4, 5, 6, 7, 8, 9];
        assert_eq!(f.ready.take(), Some(whole.clone()));
        // an error in the middle: this picture is dropped, the payload's rest is no header
        p.add(&[2, 0x01, 0xFF, 0xD8], false, true, &mut f);
        p.add(&[], false, false, &mut f);
        p.add(&[2, 0x03, 7], true, true, &mut f);
        assert_eq!(f.ready.take(), None);
        p.add(&[2, 0x03], true, true, &mut f);
        // longer than announced: given up, and the one after it is whole again
        let mut p = Payload::new(8);
        p.add(&[2, 0x00, 0xFF, 0xD8, 1, 1], false, true, &mut f);
        p.add(&[1, 1, 1, 1], false, true, &mut f);
        p.add(&[2, 0x02], true, true, &mut f);
        assert_eq!(f.ready.take(), None);
        p.add(&[2, 0x01, 0xFF, 0xD8, 3, 3], true, true, &mut f);
        p.add(&[2, 0x03, 3], true, true, &mut f);
        assert_eq!(f.ready.take(), Some(vec![0xFF, 0xD8, 3, 3, 3]));
        // a camera that says nothing: only the short transfer ends a payload
        assert_eq!(Payload::new(0).max, MAX_FRAME + 256);
    }

    #[test]
    fn sizes_and_settings() {
        assert_eq!(choose(&[(1, 640, 480), (2, 800, 600)]), Some((1, 640, 480)));
        assert_eq!(choose(&[(1, 160, 120), (2, 176, 144)]), Some((2, 176, 144)));
        assert_eq!(
            choose_full(&[(1, 640, 480), (2, 1920, 1080)]),
            Some((1, 640, 480))
        );
        assert_eq!(
            choose_full(&[(1, 1920, 1080), (2, 2560, 1440)]),
            Some((1, 1920, 1080))
        );
        assert_eq!(choose(&[]), None);
        let p = probe(26, 2, 3);
        assert_eq!((p[0], p[2], p[3], p.len()), (1, 2, 3, 26));
        assert_eq!(u32::from_le_bytes([p[4], p[5], p[6], p[7]]), 666_666);
        let mut answer = vec![0u8; 34];
        answer[22..26].copy_from_slice(&900u32.to_le_bytes());
        assert_eq!((max_payload(&answer), max_payload(&answer[..20])), (900, 0));
        let alts = layout(&camera()).expect("camera").alts;
        let order: Vec<u8> = alt_order(&alts, 900).iter().map(|a| a.alt).collect();
        assert_eq!(order, [3, 2]);
        let order: Vec<u8> = alt_order(&alts, 5000).iter().map(|a| a.alt).collect();
        assert_eq!(order, [3]);
    }

    #[test]
    fn pictures_from_payloads() {
        let mut f = Frames::default();
        // two pieces, the second ends the frame
        f.put(&[2, 0x00, 0xFF, 0xD8, 1, 2], true);
        f.put(&[2, 0x02, 3, 4, 0xFF, 0xD9], true);
        assert_eq!(
            f.ready.take(),
            Some(vec![0xFF, 0xD8, 1, 2, 3, 4, 0xFF, 0xD9])
        );
        // the frame id changes without an end bit: the earlier picture ends there
        f.put(&[2, 0x01, 0xFF, 0xD8, 9, 9, 9], true);
        f.put(&[2, 0x00, 0xFF, 0xD8, 7, 7], true);
        assert_eq!(f.ready.take(), Some(vec![0xFF, 0xD8, 9, 9, 9]));
        // a lost piece or the error bit drops the picture
        f.put(&[], false);
        f.put(&[2, 0x02, 8, 8], true);
        assert_eq!(f.ready.take(), None);
        f.put(&[2, 0x41, 0xFF, 0xD8, 1, 1], true);
        f.put(&[2, 0x03], true);
        assert_eq!(f.ready.take(), None);
        // not a JPEG, a header longer than the payload, an empty payload
        f.put(&[2, 0x02, 1, 2, 3, 4, 5], true);
        f.put(&[9, 0x02, 1], true);
        f.put(&[], true);
        assert_eq!(f.ready.take(), None);
        assert_eq!(f.counts[2], 3);
        // too large: dropped, the next one is whole again
        let big = vec![0u8; 4096];
        let mut piece = vec![2, 0x00, 0xFF, 0xD8];
        piece.extend(&big);
        for _ in 0..(MAX_FRAME / 4096 + 2) {
            f.put(&piece, true);
        }
        f.put(&[2, 0x02], true);
        assert_eq!(f.ready.take(), None);
        f.put(&[2, 0x03, 0xFF, 0xD8, 5, 5, 5], true);
        assert_eq!(f.ready.take(), Some(vec![0xFF, 0xD8, 5, 5, 5]));
    }
}
