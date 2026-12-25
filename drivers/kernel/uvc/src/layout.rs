//! The descriptors of the video interfaces, and what is chosen of them: format, picture size, alternate setting; the
//! probe/commit structure (UVC 1.1 §3.9, §4.3).

use alloc::vec::Vec;

/// Width and height asked for (video calls: small pictures at little bandwidth).
pub const WANT: (u16, u16) = (320, 240);
/// Width and height of the full picture (photos, scans).
pub const WANT_FULL: (u16, u16) = (1280, 720);
/// 15 pictures a second, in 100-ns units.
const INTERVAL_15FPS: u32 = 666_666;
/// Most frame sizes and alternate settings taken from one configuration.
const FRAMES_MAX: usize = 96;
const ALTS_MAX: usize = 16;

/// Class request: set the current value.
pub const SET_CUR: u8 = 0x01;
/// Class request: read the current value.
pub const GET_CUR: u8 = 0x81;
/// Control of the streaming interface: what a stream would be like.
pub const VS_PROBE: u16 = 1;
/// Control of the streaming interface: that is how it shall be.
pub const VS_COMMIT: u16 = 2;

/// How a camera gives its pictures, the preferred kind first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// One JPEG each.
    #[default]
    Mjpeg,
    /// Uncompressed, 4:2:2.
    Yuy2,
    /// Uncompressed, 4:2:0.
    Nv12,
}

impl Kind {
    /// For the log.
    pub fn name(self) -> &'static str {
        match self {
            Kind::Mjpeg => "mjpeg",
            Kind::Yuy2 => "yuy2",
            Kind::Nv12 => "nv12",
        }
    }

    /// From `guidFormat` of an uncompressed format: four letters and the tail all of them have (UVC, uncompressed payload
    /// §2.9).
    fn of(guid: &[u8]) -> Option<Kind> {
        const TAIL: [u8; 12] = [
            0x00, 0x00, 0x10, 0x00, 0x80, 0x00, 0x00, 0xAA, 0x00, 0x38, 0x9B, 0x71,
        ];
        match (guid.get(..4)?, guid.get(4..16)? == TAIL) {
            (b"YUY2", true) => Some(Kind::Yuy2),
            (b"NV12", true) => Some(Kind::Nv12),
            _ => None,
        }
    }
}

/// An alternate setting of the streaming interface with its endpoint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Alt {
    /// `bAlternateSetting`.
    pub alt: u8,
    /// Endpoint address.
    pub ep: u8,
    /// `wMaxPacketSize` as in the descriptor (with the high-bandwidth bits).
    pub mps: u16,
    /// `bInterval`.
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
    /// Video control interface (`bInterfaceNumber`).
    pub vc: u8,
    /// Video streaming interface.
    pub vs: u8,
    /// `bcdUVC` of the class header.
    pub uvc: u16,
    /// The kind of picture used and its `bFormatIndex`.
    pub kind: Kind,
    /// See [`Layout::kind`].
    pub format: u8,
    /// The frame of a call ([`WANT`]): `bFrameIndex`, width, height.
    pub frame: (u8, u16, u16),
    /// The frame of the full picture ([`WANT_FULL`]).
    pub full: (u8, u16, u16),
    /// Alternate settings with an isochronous IN endpoint, smallest payload first; without one those with a bulk IN
    /// endpoint.
    pub alts: Vec<Alt>,
}

/// A format while the descriptors are read.
struct Format {
    kind: Kind,
    index: u8,
    frames: Vec<(u8, u16, u16)>,
}

/// The alternate setting `alt` by its endpoint descriptor `d` (`None`: no pictures come over it).
fn pictures_over(d: &[u8], alt: u8) -> Option<Alt> {
    let bulk = d[3] & 3 == 2;
    (bulk || d[3] & 3 == 1 && alt != 0).then(|| Alt {
        alt,
        ep: d[2],
        mps: u16::from_le_bytes([d[4], d[5]]),
        interval: d[6],
        bulk,
    })
}

/// Reads the camera layout from a configuration descriptor (`None`: no camera there whose pictures can be used).
pub fn layout(cd: &[u8]) -> Option<Layout> {
    let (mut vc, mut vs, mut uvc) = (None, None, 0x0100);
    let (mut formats, mut alts): (Vec<Format>, Vec<Alt>) = (Vec::new(), Vec::new());
    // frames of a format that is not used are passed over
    let mut known = false;
    // (interface, alternate setting, class, subclass) of the descriptors being read
    let mut cur = (0u8, 0u8, 0u8, 0u8);
    let mut rest = cd;
    while let [n, kind, ..] = *rest {
        let Some(d) = rest.get(..n as usize).filter(|d| d.len() >= 2) else {
            break;
        };
        match (kind, cur.2, cur.3) {
            (4, ..) if d.len() >= 9 => {
                cur = (d[2], d[3], d[5], d[6]);
                match (cur.2, cur.3) {
                    (0x0E, 1) => _ = vc.get_or_insert(cur.0),
                    (0x0E, 2) => _ = vs.get_or_insert(cur.0),
                    _ => {}
                }
            }
            // VC_HEADER: bcdUVC
            (0x24, 0x0E, 1) if d.len() >= 5 && d[2] == 1 => uvc = u16::from_le_bytes([d[3], d[4]]),
            (0x24, 0x0E, 2) if vs == Some(cur.0) => streaming(&mut formats, &mut known, d),
            (5, 0x0E, 2)
                if d.len() >= 7
                    && vs == Some(cur.0)
                    && d[2] & 0x80 != 0
                    && alts.len() < ALTS_MAX =>
            {
                alts.extend(pictures_over(d, cur.1));
            }
            _ => {}
        }
        rest = &rest[n as usize..];
    }
    if alts.iter().any(|a| !a.bulk) {
        alts.retain(|a| !a.bulk);
    }
    alts.sort_by_key(|a| a.payload());
    let f = formats
        .into_iter()
        .filter(|f| !f.frames.is_empty())
        .min_by_key(|f| f.kind)?;
    let (frame, full) = (choose(&f.frames)?, choose_full(&f.frames)?);
    (!alts.is_empty()).then_some(Layout {
        vc: vc?,
        vs: vs?,
        uvc,
        kind: f.kind,
        format: f.index,
        frame,
        full,
        alts,
    })
}

/// A class-specific descriptor `d` of the streaming interface: a format or one of its frames.
fn streaming(formats: &mut Vec<Format>, known: &mut bool, d: &[u8]) {
    let kind = match d.get(2) {
        // VS_FORMAT_MJPEG, VS_FORMAT_UNCOMPRESSED
        Some(6) if d.len() >= 4 => Some(Kind::Mjpeg),
        Some(4) if d.len() >= 21 => Kind::of(&d[5..21]),
        // VS_FORMAT_FRAME_BASED, …_H264, …_STREAM_BASED and the like: their frames are not these
        Some(0x04 | 0x0A | 0x0C | 0x10 | 0x12..=0x16) => None,
        // VS_FRAME_UNCOMPRESSED, VS_FRAME_MJPEG
        Some(5 | 7) if *known && d.len() >= 9 => {
            if let Some(f) = formats.last_mut().filter(|f| f.frames.len() < FRAMES_MAX) {
                let (w, h) = (
                    u16::from_le_bytes([d[5], d[6]]),
                    u16::from_le_bytes([d[7], d[8]]),
                );
                if f.kind == Kind::Mjpeg || f.kind.octets(w, h).is_some() {
                    f.frames.push((d[3], w, h));
                }
            }
            return;
        }
        _ => return,
    };
    // the first one of its kind is used
    *known = kind.is_some_and(|k| !formats.iter().any(|f| f.kind == k));
    if let Some(kind) = kind.filter(|_| *known) {
        formats.push(Format {
            kind,
            index: d[3],
            frames: Vec::new(),
        });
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
    let big = frames
        .iter()
        .filter(|f| f.1 >= WANT.0 && f.2 >= WANT.1)
        .min_by_key(|f| area(f));
    big.or_else(|| frames.iter().max_by_key(|f| area(f)))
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
        .filter(|f| f.1 <= WANT_FULL.0 && f.2 <= WANT_FULL.1)
        .max_by_key(|f| area(f));
    fits.or_else(|| frames.iter().min_by_key(|f| area(f)))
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
    let mut p = alloc::vec![0u8; len.max(26)];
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
/// largest down (a large payload per interval finishes a picture in few intervals, so a missed
/// interval costs few pictures), else the largest there is.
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
