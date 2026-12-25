//! Pictures put together from payloads (UVC 1.1 §2.4.3): each one is a header – frame id, end of frame, error – and a piece
//! of the picture. A picture with a lost piece or an error is dropped, only the newest whole one is kept: a slow reader
//! skips pictures, it never sees old ones.

use crate::layout::Kind;
use crate::raw;
use alloc::vec::Vec;

/// Largest JPEG accepted; a larger one is a broken or hostile device.
pub const JPEG_MAX: usize = 1 << 20;

/// The pictures of one stream.
#[derive(Default)]
pub struct Frames {
    kind: Kind,
    /// Of an uncompressed picture: its size.
    size: (u16, u16),
    asm: Vec<u8>,
    fid: Option<bool>,
    bad: bool,
    /// The newest finished picture nobody took yet: a JPEG, or an uncompressed one with its head ([`raw::HEAD`]).
    pub ready: Option<Vec<u8>>,
    /// Payload bytes, ends of frames and dropped frames seen.
    pub counts: [u64; 3],
}

impl Frames {
    /// Pictures of this kind and size from now on; the counts stay.
    pub fn begin(&mut self, kind: Kind, size: (u16, u16)) {
        *self = Frames {
            kind,
            size,
            counts: self.counts,
            ..Frames::default()
        };
    }

    /// The stream stopped: nothing of it is kept.
    pub fn reset(&mut self) {
        self.begin(self.kind, self.size);
    }

    /// Octets a picture may have.
    fn most(&self) -> usize {
        self.kind
            .octets(self.size.0, self.size.1)
            .unwrap_or(JPEG_MAX)
    }

    /// One payload (`ok`: the transfer completed without error).
    pub fn put(&mut self, payload: &[u8], ok: bool) {
        if !ok {
            self.bad = true;
            return;
        }
        let Some(&hlen) = payload.first() else { return };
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
        self.add(&payload[hlen..]);
        if info & 2 != 0 {
            self.finish();
        }
    }

    fn add(&mut self, data: &[u8]) {
        let head = if self.kind == Kind::Mjpeg {
            0
        } else {
            raw::HEAD
        };
        if self.asm.is_empty() && head > 0 && !data.is_empty() {
            // (the whole size at once: it is known)
            if self.asm.try_reserve(head + self.most()).is_err() {
                self.bad = true;
                return;
            }
            self.asm
                .extend_from_slice(&raw::head(self.kind, self.size.0, self.size.1));
        }
        if self.asm.len() + data.len() > head + self.most()
            || self.asm.try_reserve(data.len()).is_err()
        {
            self.bad = true;
        } else {
            self.asm.extend_from_slice(data);
        }
    }

    /// End of a picture: keep it when it is whole.
    fn finish(&mut self) {
        let pic = core::mem::take(&mut self.asm);
        let whole = !self.bad && crate::usable(&pic);
        self.counts[1] += 1;
        self.counts[2] += u64::from(!whole);
        self.bad = false;
        if whole {
            self.ready = Some(pic);
        }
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
        let most = crate::PICTURE_MAX + 256;
        Payload {
            max: if max == 0 { most } else { max.min(most) },
            ..Payload::default()
        }
    }

    /// One transfer (`short`: it brought less than asked for); a whole payload goes to `frames`.
    pub fn add(&mut self, data: &[u8], short: bool, ok: bool, frames: &mut Frames) {
        self.seen += data.len();
        if !ok || self.seen > self.max || self.buf.try_reserve(data.len()).is_err() {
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
