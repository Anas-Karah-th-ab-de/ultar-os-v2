//! Replay and repetition checks for received data. The firmware decrypts CCMP and checks the
//! MIC, but it does not check the packet number (PN) of data frames, and it marks repetitions
//! only inside a block acknowledgement session; the Linux driver and mac80211 do both in
//! software, and so does this module:
//!
//! * [`Repeats`] drops an individually addressed frame the sender transmitted again (retry bit,
//!   same sequence control, no later A-MSDU subframe) - `iwl_mld_is_dup`, before reordering;
//! * [`PnTrack`] takes a CCMP-protected frame only when its packet number is above the last one
//!   taken for the same key and TID (equal only for the later subframes of one A-MSDU, which
//!   share it) - `iwl_mld_check_pn` and mac80211, after reordering.

/// Places for a counter: the eight TIDs of QoS data, and one for data without QoS.
pub const PLACES: usize = 9;

/// The counter place of a data frame with the 802.11 `header`: its TID (QoS data) or 8. `None`
/// for TID 8-15 (traffic streams, never set up: such frames are dropped, as in Linux).
pub fn place(header: &[u8]) -> Option<usize> {
    let fc = u16::from_le_bytes([*header.first()?, *header.get(1)?]);
    if fc & 0x0080 == 0 {
        return Some(PLACES - 1);
    }
    let tid = (*header.get(24)? & 0x0f) as usize;
    (tid < PLACES - 1).then_some(tid)
}

/// The key index and packet number of a CCMP header (the 8 bytes after the 802.11 header:
/// PN0, PN1, reserved, key id with the extended-IV bit, PN2-PN5). `None` without extended IV.
pub fn ccmp_header(h: &[u8]) -> Option<(u8, u64)> {
    let h: &[u8; 8] = h.get(..8)?.try_into().ok()?;
    if h[3] & 0x20 == 0 {
        return None;
    }
    Some((h[3] >> 6, u64::from_le_bytes([h[0], h[1], h[4], h[5], h[6], h[7], 0, 0])))
}

/// The sequence control and A-MSDU subframe index seen last per place, for the individually
/// addressed data of one access point.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Repeats {
    last: [Option<(u16, u8)>; PLACES],
    /// Frames dropped as repetitions (or with a TID that is never used).
    pub dropped: u32,
}

impl Repeats {
    /// A frame with `header` arrives (before reordering); `subframe`: its index in a split
    /// A-MSDU (0 otherwise). `None`: the sender repeated it - drop it. `Some(same_pn)`: `true`
    /// for a later subframe of the A-MSDU seen last on its place, which carries that one's
    /// packet number.
    pub fn arrive(&mut self, header: &[u8], subframe: u8) -> Option<bool> {
        let (Some(p), Some(fc), Some(seq)) = (place(header), header.get(0..2), header.get(22..24)) else {
            self.dropped = self.dropped.saturating_add(1);
            return None;
        };
        let retry = fc[1] & 0x08 != 0;
        let seq = u16::from_le_bytes([seq[0], seq[1]]);
        let last = self.last[p];
        if retry && last.is_some_and(|(s, sub)| s == seq && sub >= subframe) {
            self.dropped = self.dropped.saturating_add(1);
            return None;
        }
        let same = last.is_some_and(|(s, sub)| s == seq && subframe > sub);
        self.last[p] = Some((seq, subframe));
        Some(same)
    }
}

/// The packet numbers of one receive key, per place.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PnTrack {
    last: [u64; PLACES],
}

impl PnTrack {
    /// Starts after `last` on every place: 0 for a new pairwise key, the counter the handshake
    /// named for a group key.
    pub fn after(last: u64) -> PnTrack {
        PnTrack { last: [last & 0xffff_ffff_ffff; PLACES] }
    }

    /// The packet number taken last on `place` (for telling a repeated number from an older one).
    pub fn last(&self, place: usize) -> Option<u64> {
        self.last.get(place).copied()
    }

    /// Whether the frame with packet number `pn` on `place` is new (`same_ok`: a later subframe
    /// of one A-MSDU may repeat the number); it then is the last one taken there.
    pub fn admit(&mut self, place: usize, pn: u64, same_ok: bool) -> bool {
        let Some(last) = self.last.get_mut(place) else { return false };
        if pn < *last || (pn == *last && !same_ok) {
            return false;
        }
        *last = pn;
        true
    }
}
