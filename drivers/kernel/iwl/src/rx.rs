//! What the firmware writes into the receive buffers: one packet per buffer with a 4-byte length
//! word, the command header (id, group, sequence) and the payload - answers to commands,
//! notifications, received frames (`REPLY_RX_MPDU_CMD` with `RX_MPDU_RES_START` v3) and transmit
//! results (`TX_RSP` v6).

use crate::{get16, get32};

/// One packet of a receive buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Packet<'a> {
    /// Command or notification id.
    pub cmd: u8,
    /// Group.
    pub group: u8,
    /// Sequence (queue in bits 8-12, index below; bit 15: not an answer).
    pub seq: u16,
    /// The payload after the header.
    pub payload: &'a [u8],
}

impl Packet<'_> {
    /// Whether this is the answer to a command sent with `seq` on the command queue.
    pub fn answers(&self, seq: u16) -> bool {
        self.seq & 0x80ff == seq & 0xff
    }

    /// Whether this is `(group, id)`; group 0 and 1 are the same for the legacy ids.
    pub fn is(&self, (group, cmd): crate::cmd::Id) -> bool {
        self.cmd == cmd && (self.group == group || (group <= 1 && self.group <= 1))
    }
}

/// Splits a receive buffer (`buf`, at most one page) into its packet.
pub fn packet(buf: &[u8]) -> Option<Packet<'_>> {
    let len = (get32(buf, 0) & 0x3fff) as usize;
    if len < 4 || buf.len() < 8 {
        return None;
    }
    let end = (4 + len).min(buf.len());
    Some(Packet { cmd: buf[4], group: buf[5], seq: get16(buf, 6), payload: buf.get(8..end)? })
}

/// Size of the receive descriptor in front of the frame.
pub const MPDU_DESC_LEN: usize = 64;

/// `IWL_RX_MPDU_STATUS_CRC_OK | OVERRUN_OK`.
const STATUS_OK: u32 = 0x3;
/// `IWL_RX_MPDU_STATUS_DECRYPTED`.
const STATUS_DECRYPTED: u32 = 1 << 11;
/// `IWL_RX_MPDU_STATUS_ICV_OK` (TKIP: the frame decrypted to a valid checksum).
const STATUS_ICV_OK: u32 = 1 << 5;
/// `IWL_RX_MPDU_STATUS_MIC_OK` (CCMP: the MIC; TKIP: the Michael MIC).
const STATUS_MIC_OK: u32 = 1 << 6;
/// `IWL_RX_MPDU_STATUS_SEC_MASK`.
const STATUS_SEC_MASK: u32 = 0x7 << 8;
/// `IWL_RX_MPDU_STATUS_SEC_CCM`.
const STATUS_SEC_CCM: u32 = 0x2 << 8;
/// `IWL_RX_MPDU_STATUS_SEC_TKIP`.
const STATUS_SEC_TKIP: u32 = 0x3 << 8;

/// What the TKIP header of a frame the firmware decrypted with a TKIP key says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tkip {
    /// Key id (0-3).
    pub key_id: u8,
    /// The 48-bit sequence counter (TSC) of the frame.
    pub tsc: u64,
    /// The firmware found the Michael MIC right.
    pub mic_ok: bool,
}

/// Key id and sequence counter of the 8-byte TKIP header `iv` (IEEE 802.11-2016 12.5.2.2: TSC1,
/// WEP seed, TSC0, key id with the extended-IV bit, TSC2 to TSC5); `None` without that bit.
pub fn tkip_header(iv: &[u8]) -> Option<(u8, u64)> {
    let iv: &[u8; 8] = iv.get(..8)?.try_into().ok()?;
    if iv[3] & 0x20 == 0 {
        return None;
    }
    let tsc = u64::from_le_bytes([iv[2], iv[0], iv[4], iv[5], iv[6], iv[7], 0, 0]);
    Some((iv[3] >> 6, tsc))
}

/// Replay protection of one receive key: a frame counts only when its sequence counter is above
/// every one taken before (and above the counter the handshake named for the key).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Replay(u64);

impl Replay {
    /// Starts after `last`, the counter of the last frame sent with the key so far.
    pub fn after(last: u64) -> Replay {
        Replay(last & 0xffff_ffff_ffff)
    }

    /// Whether a frame with `counter` would be new (nothing is noted: a frame whose integrity
    /// check fails must not move the counter).
    pub fn fresh(&self, counter: u64) -> bool {
        counter > self.0
    }

    /// Whether the frame with `counter` is new; it then is the last one taken.
    pub fn admit(&mut self, counter: u64) -> bool {
        let new = self.fresh(counter);
        if new {
            self.0 = counter;
        }
        new
    }
}

/// A received frame, split into its 802.11 header and its body (padding, security header, MIC and
/// FCS removed).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mpdu<'a> {
    /// The 802.11 header (24 bytes, 26 for QoS data).
    pub header: &'a [u8],
    /// The body after the header (and after the CCMP header of a decrypted frame).
    pub body: &'a [u8],
    /// Signal in dBm.
    pub signal_dbm: i8,
    /// Channel number.
    pub channel: u8,
    /// The hardware checked it (CRC, and the MIC of an encrypted frame; with TKIP the checksum
    /// and the Michael MIC).
    pub ok: bool,
    /// Encrypted on the air and decrypted by the hardware.
    pub decrypted: bool,
    /// Decrypted with a TKIP key: its header (the caller checks the sequence counter).
    pub tkip: Option<Tkip>,
    /// What the firmware says about block acknowledgement (`reorder_data`): see [`Reorder`].
    pub reorder: Reorder,
    /// The firmware saw this frame before (`IWL_RX_MPDU_STATUS_DUPLICATE`).
    pub duplicate: bool,
    /// One subframe of an A-MSDU the hardware split up (`IWL_RX_MPDU_MFLG2_AMSDU`): the 802.11
    /// header is the A-MSDU's, the body one subframe's (LLC/SNAP and payload).
    pub amsdu: bool,
    /// The last subframe of such an A-MSDU (`IWL_RX_MPDU_AMSDU_LAST_SUBFRAME`).
    pub last_subframe: bool,
    /// The index of the subframe in that A-MSDU (0 otherwise).
    pub subframe: u8,
    /// Decrypted with CCMP: key index and packet number from its header (the caller checks the
    /// number against replays, [`crate::guard`]).
    pub ccmp: Option<(u8, u64)>,
}

/// `IWL_RX_MPDU_STATUS_DUPLICATE`.
const STATUS_DUPLICATE: u32 = 1 << 22;
/// `IWL_RX_MPDU_MFLG2_AMSDU`.
const MFLG2_AMSDU: u8 = 0x40;
/// `IWL_RX_MPDU_AMSDU_LAST_SUBFRAME`.
const AMSDU_LAST: u8 = 0x80;
/// `IWL_RX_REORDER_DATA_INVALID_BAID`: the frame belongs to no block acknowledgement session.
pub const NO_BAID: u8 = 0x7f;

/// The `reorder_data` word of a received frame: the session it belongs to (`baid`, [`NO_BAID`]
/// for none), its sequence number, the next sequence number the firmware expects in that session
/// (`nssn`, everything below may go up) and whether the frame lies behind the window (`old_sn`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reorder {
    /// Block acknowledgement session (BAID) in the firmware.
    pub baid: u8,
    /// Sequence number of the frame.
    pub sn: u16,
    /// Next expected sequence number of the session.
    pub nssn: u16,
    /// The frame is older than the window (`IWL_RX_MPDU_REORDER_BA_OLD_SN`).
    pub old_sn: bool,
}

impl Reorder {
    /// Splits the word (`IWL_RX_MPDU_REORDER_*` masks).
    pub fn from_word(w: u32) -> Reorder {
        Reorder { baid: ((w >> 24) & 0x7f) as u8, sn: ((w >> 12) & 0xfff) as u16, nssn: (w & 0xfff) as u16, old_sn: w & 0x8000_0000 != 0 }
    }
}

impl Mpdu<'_> {
    /// Frame control.
    pub fn frame_control(&self) -> u16 {
        get16(self.header, 0)
    }

    /// Header and body as one frame (for management frames, which carry no padding).
    pub fn to_vec(&self) -> alloc::vec::Vec<u8> {
        let mut v = alloc::vec::Vec::with_capacity(self.header.len() + self.body.len());
        v.extend_from_slice(self.header);
        v.extend_from_slice(self.body);
        v
    }
}

/// The frame of a `REPLY_RX_MPDU_CMD` payload.
pub fn mpdu(p: &[u8]) -> Option<Mpdu<'_>> {
    if p.len() < MPDU_DESC_LEN + 24 {
        return None;
    }
    let mut len = get16(p, 0) as usize;
    let (flags1, flags2) = (p[2], p[3]);
    let status = get32(p, 12);
    let raw = &p[MPDU_DESC_LEN..];
    if len > raw.len() || len < 24 {
        return None;
    }
    let fc = get16(raw, 0);
    let hl = if fc & 0x000c == 0x0008 { crate::frame::data_header_len(fc) } else { 24 };
    // (anybody in range can send a frame that names a longer header than it has)
    if len < hl {
        return None;
    }
    let pad = if flags2 & 0x20 != 0 { 2 } else { 0 };
    let mic_crc = (((flags1 & 0xf0) >> 4) as usize) << 1;
    if len > mic_crc + hl + pad {
        len -= mic_crc;
    }
    let sec = status & STATUS_SEC_MASK;
    // TKIP as the Linux driver reads it: a valid checksum says the firmware decrypted the frame;
    // the 8-byte TKIP header stays right behind the 802.11 header (the padding follows it)
    let tkip = (fc & 0x4000 != 0 && sec == STATUS_SEC_TKIP && status & STATUS_ICV_OK != 0)
        .then(|| raw.get(hl..hl + 8).and_then(tkip_header))
        .flatten()
        .map(|(key_id, tsc)| Tkip { key_id, tsc, mic_ok: status & STATUS_MIC_OK != 0 });
    let decrypted = fc & 0x4000 != 0 && (tkip.is_some() || (sec != STATUS_SEC_TKIP && status & STATUS_DECRYPTED != 0));
    let crypt = if decrypted && (sec == STATUS_SEC_CCM || tkip.is_some()) { 8 } else { 0 };
    let start = (hl + pad + crypt).min(len);
    let ok = status & STATUS_OK == STATUS_OK && (!decrypted || status & STATUS_MIC_OK != 0);
    // energy of both chains as positive dB below 0 dBm; 0 and 255 mean "no reading": take the stronger
    let energy = [p[40], p[41]].into_iter().filter(|e| (1..=127).contains(e)).min().unwrap_or(127);
    let signal_dbm = -(energy as i16) as i8;
    let reorder = Reorder::from_word(get32(p, 16));
    let (duplicate, amsdu, last_subframe) = (status & STATUS_DUPLICATE != 0, flags2 & MFLG2_AMSDU != 0, p[4] & AMSDU_LAST != 0);
    // like the TKIP header, the CCMP header stays right behind the 802.11 header
    let ccmp = (decrypted && sec == STATUS_SEC_CCM).then(|| raw.get(hl..hl + 8).and_then(crate::guard::ccmp_header)).flatten();
    let (header, body, subframe) = (&raw[..hl], &raw[start..len], p[4] & !AMSDU_LAST);
    Some(Mpdu { header, body, signal_dbm, channel: p[42], ok, decrypted, tkip, reorder, duplicate, amsdu, last_subframe, subframe, ccmp })
}

/// Result of one transmitted frame (`TX_RSP`): the status byte (1: acknowledged) and the TFD
/// index the firmware has finished up to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TxResult {
    /// Status (`TX_STATUS_SUCCESS` = 1, `DIRECT_DONE` = 2; 0x80 and up: failures).
    pub status: u8,
    /// Frame control of the sent frame.
    pub frame_ctrl: u16,
    /// Firmware queue.
    pub queue: u16,
    /// The queue's TFD index the firmware is done up to, not inclusive (the word behind the
    /// status, `iwl_mld_handle_tx_resp_notif`): every slot before it may be used again. `None`
    /// when the answer is too short to carry it or reports more than one frame.
    pub ssn: Option<u16>,
}

impl TxResult {
    /// The frame got through.
    pub fn delivered(&self) -> bool {
        matches!(self.status, 1 | 2)
    }
}

/// Parses a `TX_RSP` payload (single frame).
pub fn tx_result(p: &[u8]) -> Option<TxResult> {
    if p.len() < 44 {
        return None;
    }
    let ssn = (p.len() >= 48 && p[0] == 1).then(|| get16(p, 44));
    Some(TxResult { status: p[40], frame_ctrl: get16(p, 34), queue: get16(p, 36), ssn })
}

/// One queue a block acknowledgement covers: the firmware is done with its TFDs up to `index`,
/// not inclusive (`iwl_compressed_ba_tfd`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BaTfd {
    /// Firmware queue.
    pub queue: u16,
    /// TFD index done up to (not inclusive).
    pub index: u16,
    /// Traffic identifier.
    pub tid: u8,
}

/// `BA_NOTIF` (compressed block acknowledgement, v4-v7): the firmware aggregates on its own
/// (`TX_AMPDU_SETUP_IN_HW` in Linux), and frames sent in an A-MPDU are reported here, never by
/// `TX_RSP`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BaNotif {
    /// Firmware station.
    pub sta_id: u8,
    /// Frames sent.
    pub txed: u16,
    /// Frames acknowledged.
    pub done: u16,
    /// The queues and how far they are done.
    pub tfds: alloc::vec::Vec<BaTfd>,
}

/// Parses a `BA_NOTIF` payload; `None` when it is shorter than its TFD list says.
pub fn ba_notif(p: &[u8]) -> Option<BaNotif> {
    if p.len() < 32 {
        return None;
    }
    let n = get16(p, 28) as usize;
    let list = p.get(32..32 + n * 8)?;
    let tfds = list.chunks_exact(8).map(|t| BaTfd { queue: get16(t, 0), index: get16(t, 2), tid: t[5] }).collect();
    Some(BaNotif { sta_id: p[4], txed: get16(p, 14), done: get16(p, 16), tfds })
}

/// `FRAME_RELEASE`: the firmware's reorder timer ran out - everything of session `baid` before
/// `nssn` may go up (`iwl_frame_release`).
pub fn frame_release(p: &[u8]) -> Option<(u8, u16)> {
    (p.len() >= 4).then(|| (p[0], get16(p, 2) & 0xfff))
}

/// `BAR_FRAME_RELEASE`: the access point moved the window with a block acknowledgement request:
/// session, next sequence number, station and traffic identifier (`iwl_bar_frame_release`).
pub fn bar_frame_release(p: &[u8]) -> Option<(u8, u16, u8, u8)> {
    if p.len() < 8 {
        return None;
    }
    let (sta_tid, info) = (get32(p, 0), get32(p, 4));
    Some((((info >> 24) & 0x3f) as u8, (info & 0xfff) as u16, ((sta_tid >> 4) & 0x1f) as u8, (sta_tid & 0xf) as u8))
}
