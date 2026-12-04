//! Control packets: what the connection manager and the routers exchange over hop 0.
//!
//! Every packet is a sequence of big-endian dwords followed by its CRC32C ([`crate::crc`]). The
//! first two dwords are the route ([`Route`]); in packets a router sends, bit 31 of the first
//! dword is set. The packet type (PDF) travels in the host interface descriptor, not in the bytes.
//!
//! Read and write requests carry an address dword: offset in dwords (12:0), length in dwords
//! (18:13), adapter number (24:19), configuration space (26:25) and a 2-bit sequence number
//! (28:27) that the answer repeats.

use crate::crc::crc32c;
use crate::error::{Error, Result};
use crate::route::Route;
use alloc::vec::Vec;

/// Most dwords one read or write may carry.
pub const MAX_DWORDS: usize = 60;

/// Bit 31 of the first dword: set in packets that come from a router.
pub(crate) const FROM_ROUTER_BIT: u32 = 1 << 31;

/// Packet types (PDF values in the host interface descriptor).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Pdf {
    /// Read request / read response.
    Read = 1,
    /// Write request / write response.
    Write = 2,
    /// Error or notification packet, and the hot plug acknowledgement.
    Error = 3,
    /// Notification acknowledgement.
    NotifyAck = 4,
    /// Hot plug event.
    Event = 5,
    /// Inter-domain request (host to host, not used).
    XdomainReq = 6,
    /// Inter-domain response (not used).
    XdomainResp = 7,
}

impl Pdf {
    /// The type from a descriptor's PDF field.
    pub fn from_bits(v: u8) -> Option<Pdf> {
        Some(match v {
            1 => Pdf::Read,
            2 => Pdf::Write,
            3 => Pdf::Error,
            4 => Pdf::NotifyAck,
            5 => Pdf::Event,
            6 => Pdf::XdomainReq,
            7 => Pdf::XdomainResp,
            _ => return None,
        })
    }
}

/// Configuration spaces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Space {
    /// Path configuration space of an adapter (two dwords per hop id).
    Path = 0,
    /// Adapter configuration space.
    Adapter = 1,
    /// Router configuration space.
    Router = 2,
    /// Counters of an adapter.
    Counters = 3,
}

impl Space {
    fn from_bits(v: u32) -> Space {
        match v & 3 {
            0 => Space::Path,
            1 => Space::Adapter,
            2 => Space::Router,
            _ => Space::Counters,
        }
    }
}

/// Error and notification codes in an [`Pdf::Error`] packet.
pub struct ErrorCode;

impl ErrorCode {
    /// The adapter has no link partner.
    pub const NOT_CONNECTED: u8 = 0x00;
    /// Link error on the way.
    pub const LINK: u8 = 0x01;
    /// The address is outside the configuration space.
    pub const ADDRESS: u8 = 0x02;
    /// No such adapter.
    pub const NO_ADAPTER: u8 = 0x04;
    /// Hot plug acknowledgement (sent by the connection manager).
    pub const PLUG_ACK: u8 = 0x07;
    /// Loop in the route.
    pub const LOOP: u8 = 0x08;
    /// Header error.
    pub const HEC: u8 = 0x0c;
    /// The adapter is locked.
    pub const LOCK: u8 = 0x0f;

    /// Short name for reports.
    pub fn name(c: u8) -> &'static str {
        match c {
            Self::NOT_CONNECTED => "not connected",
            Self::LINK => "link error",
            Self::ADDRESS => "bad address",
            Self::NO_ADAPTER => "no such adapter",
            Self::PLUG_ACK => "plug ack",
            Self::LOOP => "loop",
            Self::HEC => "header error",
            Self::LOCK => "adapter locked",
            _ => "other",
        }
    }
}

/// The address dword of a read or write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Addr {
    /// Offset in dwords.
    pub offset: u16,
    /// Number of dwords (1..=60).
    pub len: u8,
    /// Adapter number (0 for the router space).
    pub port: u8,
    /// Configuration space.
    pub space: Space,
    /// Sequence number (0..=3).
    pub seq: u8,
}

impl Addr {
    /// Encoded dword.
    pub fn encode(self) -> u32 {
        (self.offset as u32 & 0x1fff)
            | (self.len as u32 & 0x3f) << 13
            | (self.port as u32 & 0x3f) << 19
            | (self.space as u32) << 25
            | (self.seq as u32 & 3) << 27
    }

    /// Decoded dword.
    pub fn decode(v: u32) -> Addr {
        Addr {
            offset: (v & 0x1fff) as u16,
            len: ((v >> 13) & 0x3f) as u8,
            port: ((v >> 19) & 0x3f) as u8,
            space: Space::from_bits(v >> 25),
            seq: ((v >> 27) & 3) as u8,
        }
    }
}

/// A packet as the host interface carries it: type plus bytes (with CRC).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    /// Packet type.
    pub pdf: Pdf,
    /// Big-endian dwords and the CRC.
    pub bytes: Vec<u8>,
}

impl Frame {
    /// A frame from dwords: big-endian, CRC appended.
    pub fn from_dwords(pdf: Pdf, dw: &[u32]) -> Frame {
        let mut bytes = Vec::with_capacity(dw.len() * 4 + 4);
        for d in dw {
            bytes.extend_from_slice(&d.to_be_bytes());
        }
        let c = crc32c(&bytes);
        bytes.extend_from_slice(&c.to_be_bytes());
        Frame { pdf, bytes }
    }

    /// The dwords without the CRC, after checking it.
    pub fn dwords(&self) -> Result<Vec<u32>> {
        let b = &self.bytes;
        if b.len() < 12 || !b.len().is_multiple_of(4) {
            return Err(Error::BadFrame);
        }
        let (body, crc) = b.split_at(b.len() - 4);
        if crc32c(body).to_be_bytes() != crc {
            return Err(Error::BadFrame);
        }
        Ok(body
            .chunks_exact(4)
            .map(|c| u32::from_be_bytes([c[0], c[1], c[2], c[3]]))
            .collect())
    }
}

/// A packet, decoded. Fields: `route` of the router, `addr` of a read or write, `data` dwords,
/// error `code` with adapter `port` and plug/unplug bits `pg`, hot plug `port` and `unplug`.
#[allow(missing_docs)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Packet {
    /// Read request (to a router).
    ReadReq { route: Route, addr: Addr },
    /// Read response with the data.
    ReadResp {
        route: Route,
        addr: Addr,
        data: Vec<u32>,
    },
    /// Write request with the data.
    WriteReq {
        route: Route,
        addr: Addr,
        data: Vec<u32>,
    },
    /// Write response.
    WriteResp { route: Route, addr: Addr },
    /// Error or notification from a router, or the plug acknowledgement from the manager.
    Error {
        route: Route,
        code: u8,
        port: u8,
        pg: u8,
    },
    /// Hot plug event: something was plugged into (`unplug` false) or pulled from an adapter.
    Event {
        route: Route,
        port: u8,
        unplug: bool,
    },
    /// Notification acknowledgement.
    NotifyAck { route: Route },
}
