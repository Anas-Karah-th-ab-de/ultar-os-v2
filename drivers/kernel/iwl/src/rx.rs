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
/// `IWL_RX_MPDU_STATUS_MIC_OK`.
const STATUS_MIC_OK: u32 = 1 << 6;
/// `IWL_RX_MPDU_STATUS_SEC_MASK`.
const STATUS_SEC_MASK: u32 = 0x7 << 8;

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
    /// The hardware checked it (CRC, and the MIC of an encrypted frame).
    pub ok: bool,
    /// Encrypted on the air and decrypted by the hardware.
    pub decrypted: bool,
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
    let pad = if flags2 & 0x20 != 0 { 2 } else { 0 };
    let mic_crc = (((flags1 & 0xf0) >> 4) as usize) << 1;
    if len > mic_crc + hl + pad {
        len -= mic_crc;
    }
    let decrypted = fc & 0x4000 != 0 && status & STATUS_DECRYPTED != 0;
    let crypt = if decrypted && status & STATUS_SEC_MASK == 0x200 { 8 } else { 0 };
    let start = (hl + pad + crypt).min(len);
    let ok = status & STATUS_OK == STATUS_OK && (!decrypted || status & STATUS_MIC_OK != 0);
    // energy of both chains as positive dB below 0 dBm; 0 and 255 mean "no reading": take the stronger
    let energy = [p[40], p[41]].into_iter().filter(|e| (1..=127).contains(e)).min().unwrap_or(127);
    let signal_dbm = -(energy as i16) as i8;
    Some(Mpdu { header: &raw[..hl], body: &raw[start..len], signal_dbm, channel: p[42], ok, decrypted })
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
    Some(TxResult { status: p[40], frame_ctrl: get16(p, 34), queue: get16(p, 36) })
}
