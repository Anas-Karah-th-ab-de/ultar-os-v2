//! Block acknowledgement (IEEE 802.11-2020 10.25) on the receiving side: the access point asks
//! with an ADDBA request to send aggregated frames (A-MPDU) for one traffic identifier, the
//! station answers, the firmware acknowledges in blocks (BAID, [`crate::cmd::baid_add`]) and
//! the driver puts the frames back in order before they go up - the firmware hands every frame
//! over at once with its sequence number and the next one it expects (`NSSN`,
//! [`crate::rx::Reorder`]). Sending aggregated is the firmware's own business (Linux sets
//! `TX_AMPDU_SETUP_IN_HW` for this firmware); its block acknowledgements are
//! [`crate::rx::ba_notif`].
//!
//! The reordering follows `iwl_mld_reorder` of the Linux driver (described there; own code).

use crate::frame::{mgmt_header, FC_ACTION, FC_PROTECTED};
use crate::Mac;
use alloc::vec::Vec;

/// Action category "Block Ack".
const CATEGORY: u8 = 3;
/// Largest window this driver takes: 802.11n/ac allow 64 frames.
pub const MAX_WINDOW: u16 = 64;
/// Status "request declined" (37).
pub const DECLINED: u16 = 37;
/// Status "success".
pub const SUCCESS: u16 = 0;

/// An ADDBA request of the access point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AddbaRequest {
    /// Dialog token (the answer repeats it).
    pub token: u8,
    /// The originator would put A-MSDUs into the A-MPDUs.
    pub amsdu: bool,
    /// Immediate block acknowledgement (delayed is not supported).
    pub immediate: bool,
    /// Traffic identifier (0-15; only 0-7 carry data).
    pub tid: u8,
    /// Window the originator asks for (0: it leaves the choice to us).
    pub window: u16,
    /// Inactivity timeout in time units (0: none).
    pub timeout: u16,
    /// Starting sequence number.
    pub ssn: u16,
}

/// Parses the body of an action frame as an ADDBA request.
pub fn addba_request(body: &[u8]) -> Option<AddbaRequest> {
    match body {
        [CATEGORY, 0, token, p0, p1, t0, t1, s0, s1, ..] => {
            let params = u16::from_le_bytes([*p0, *p1]);
            Some(AddbaRequest {
                token: *token,
                amsdu: params & 1 != 0,
                immediate: params & 2 != 0,
                tid: ((params >> 2) & 0xf) as u8,
                window: params >> 6,
                timeout: u16::from_le_bytes([*t0, *t1]),
                ssn: u16::from_le_bytes([*s0, *s1]) >> 4,
            })
        }
        _ => None,
    }
}

impl AddbaRequest {
    /// The window this driver answers with: what was asked, at most [`MAX_WINDOW`].
    pub fn our_window(&self) -> u16 {
        if self.window == 0 {
            MAX_WINDOW
        } else {
            self.window.min(MAX_WINDOW)
        }
    }

    /// Whether this driver can take the session at all: immediate block acknowledgement for a
    /// data traffic identifier.
    pub fn acceptable(&self) -> bool {
        self.immediate && self.tid < 8
    }
}

/// The ADDBA response to `req` with `status` ([`SUCCESS`] or [`DECLINED`]). Accepted: immediate
/// block acknowledgement, the window [`AddbaRequest::our_window`], no A-MSDU inside the A-MPDU
/// (the hardware splits A-MSDUs, but the reordering is checked without them), the timeout the
/// access point asked for. `protected`: the connection protects management frames (Block Ack is
/// a robust action category).
pub fn addba_response(
    bssid: Mac,
    sa: Mac,
    seq: u16,
    protected: bool,
    req: &AddbaRequest,
    status: u16,
) -> Vec<u8> {
    let fc = FC_ACTION | if protected { FC_PROTECTED } else { 0 };
    let mut f = mgmt_header(fc, bssid, sa, bssid, seq);
    let params: u16 = if status == SUCCESS {
        2 | (req.tid as u16) << 2 | req.our_window() << 6
    } else {
        (req.immediate as u16) << 1 | (req.tid as u16) << 2 | req.window << 6
    };
    f.extend_from_slice(&[CATEGORY, 1, req.token]);
    f.extend_from_slice(&status.to_le_bytes());
    f.extend_from_slice(&params.to_le_bytes());
    f.extend_from_slice(&req.timeout.to_le_bytes());
    f
}

/// A DELBA of the access point: the traffic identifier and whether the originator (the access
/// point's sending side) ends it.
pub fn delba(body: &[u8]) -> Option<(u8, bool)> {
    match body {
        [CATEGORY, 2, p0, p1, ..] => {
            let params = u16::from_le_bytes([*p0, *p1]);
            Some(((params >> 12) as u8, params & 0x0800 != 0))
        }
        _ => None,
    }
}

/// `a` comes before `b` in the 12-bit sequence number space.
pub fn sn_less(a: u16, b: u16) -> bool {
    a.wrapping_sub(b) & 0xfff > 0x800
}

/// `a + n` in the 12-bit sequence number space.
pub fn sn_add(a: u16, n: u16) -> u16 {
    a.wrapping_add(n) & 0xfff
}

/// What the firmware says about one received frame of a session (from its descriptor).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mark {
    /// Sequence number of the frame.
    pub sn: u16,
    /// Next sequence number the firmware expects.
    pub nssn: u16,
    /// Older than the window.
    pub old_sn: bool,
    /// A duplicate.
    pub duplicate: bool,
    /// A subframe of an A-MSDU the hardware split up.
    pub amsdu: bool,
    /// The last such subframe.
    pub last_subframe: bool,
}

/// What happens to a received frame of a session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Up at once.
    Pass,
    /// Kept in the buffer (what may go up now is in the list given to [`Reorder::admit`]).
    Held,
    /// A duplicate, behind the window, or one too many.
    Drop,
}

/// Frames a reorder buffer dropped, by reason. `repeated` and `late` are the normal cost of
/// block acknowledgement on air (the sender repeats a frame whose acknowledgement it missed;
/// Linux drops both alike), `full` is a sender that overran the buffer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Drops {
    /// The firmware marked the frame as a repetition of one already received.
    pub repeated: u32,
    /// The frame's number lies behind the window (it was released or given up already).
    pub late: u32,
    /// The buffer held two frames per window place already.
    pub full: u32,
}

impl Drops {
    /// All dropped frames.
    pub fn total(&self) -> u32 {
        self.repeated.saturating_add(self.late).saturating_add(self.full)
    }
}

/// The reorder buffer of one receive session: frames wait at `sn % window` until every one
/// before them came or the firmware lets them go (NSSN, frame release, block ack request).
#[derive(Debug)]
pub struct Reorder<T> {
    head: u16,
    window: u16,
    slots: Vec<Vec<T>>,
    stored: usize,
    valid: bool,
    /// Frames dropped, by reason.
    pub dropped: Drops,
    /// Frames that came out of order and waited.
    pub held: u32,
}

impl<T> Reorder<T> {
    /// A buffer for a session starting at `ssn` with `window` frames (1-[`MAX_WINDOW`]).
    pub fn new(ssn: u16, window: u16) -> Reorder<T> {
        let window = window.clamp(1, MAX_WINDOW);
        Reorder {
            head: ssn & 0xfff,
            window,
            slots: (0..window).map(|_| Vec::new()).collect(),
            stored: 0,
            valid: false,
            dropped: Drops::default(),
            held: 0,
        }
    }

    /// Frames waiting.
    pub fn stored(&self) -> usize {
        self.stored
    }

    /// Takes a frame with the firmware's `mark`. [`Verdict::Pass`]: the frame goes up now (nothing
    /// waits before it). [`Verdict::Held`]: it was kept (`keep` makes the copy that waits) and
    /// whatever may go up now - possibly the frame itself - is appended to `out` in order.
    pub fn admit(&mut self, mark: Mark, keep: impl FnOnce() -> T, out: &mut Vec<T>) -> Verdict {
        let completes = !mark.amsdu || mark.last_subframe;
        if !self.valid && mark.old_sn {
            return Verdict::Pass;
        }
        self.valid = true;
        if mark.duplicate || mark.old_sn {
            let n = if mark.duplicate { &mut self.dropped.repeated } else { &mut self.dropped.late };
            *n = n.saturating_add(1);
            return Verdict::Drop;
        }
        // nothing waits and the firmware already lets this one go: straight up
        if self.stored == 0 && sn_less(mark.sn, mark.nssn) {
            if completes {
                self.head = mark.nssn;
            }
            return Verdict::Pass;
        }
        // nothing waits and this is the head (the NSSN can lag behind after a frame release)
        if self.stored == 0 && mark.sn == self.head {
            if completes {
                self.head = sn_add(self.head, 1);
            }
            return Verdict::Pass;
        }
        // a misbehaving sender must not fill memory: at most two frames per window place
        if self.stored >= 2 * self.window as usize {
            self.dropped.full = self.dropped.full.saturating_add(1);
            return Verdict::Drop;
        }
        if let Some(slot) = self.slots.get_mut((mark.sn % self.window) as usize) {
            slot.push(keep());
            self.stored += 1;
            self.held = self.held.saturating_add(1);
        }
        // the NSSN of a subframe that is not the last cannot be trusted (it moves on the first)
        if completes {
            self.release(mark.nssn, out);
        } else if self.stored == 1 {
            self.head = mark.nssn;
        }
        Verdict::Held
    }

    /// Lets every frame before `nssn` go up, in order, and moves the window there.
    pub fn release(&mut self, nssn: u16, out: &mut Vec<T>) {
        let nssn = nssn & 0xfff;
        let mut sn = self.head;
        // one window at most: by then every place was emptied once (a far NSSN loops no further)
        for _ in 0..self.window {
            if !sn_less(sn, nssn) {
                break;
            }
            if let Some(slot) = self.slots.get_mut((sn % self.window) as usize) {
                self.stored = self.stored.saturating_sub(slot.len());
                out.append(slot);
            }
            sn = sn_add(sn, 1);
        }
        self.head = nssn;
    }

    /// Everything that waits goes up (the session ends).
    pub fn flush(&mut self, out: &mut Vec<T>) {
        let end = sn_add(self.head, self.window);
        self.release(end, out);
    }
}

/// How many transmit slots the firmware gave back when it reports a queue done up to `index`
/// (not inclusive, a TFD index as `TX_RSP` and `BA_NOTIF` carry it): `read` is the driver's read
/// pointer, `inflight` the slots in use after it, `slots` the ring size (a power of two that
/// divides 65536). `None`: the index lies outside the slots in use - the report is ignored, as
/// Linux does (`iwl_pcie_reclaim`).
pub fn reclaimed(read: usize, inflight: usize, index: u16, slots: usize) -> Option<usize> {
    if slots == 0 {
        return None;
    }
    let n = (index as usize % slots + slots - read % slots) % slots;
    (n <= inflight).then_some(n)
}
