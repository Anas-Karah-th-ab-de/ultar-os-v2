//! Errors of the USB4 logic.

use core::fmt;

/// Why an operation failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// No answer from the router before the deadline.
    Timeout,
    /// The router answered with an error packet (code from [`crate::ctl::ErrorCode`]).
    Router(u8),
    /// A frame that does not decode (length, CRC, type).
    BadFrame,
    /// The answer belongs to another request (route, address or length differ).
    Mismatch,
    /// The host interface could not take the frame (ring full) or is not running.
    Busy,
    /// A register or field holds a value this driver does not handle.
    Unsupported,
    /// No free hop id left on an adapter.
    NoHopId,
    /// The adapter or router needed for a tunnel does not exist.
    NoAdapter,
    /// The router did not report ready or configured in time.
    NotReady,
    /// A router operation was refused (not supported or a status other than 0).
    Operation(u8),
    /// The host interface itself answers no more (pulled, or without power).
    Gone,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Timeout => write!(f, "no answer (timeout)"),
            Error::Router(c) => write!(f, "router error {}", crate::ctl::ErrorCode::name(*c)),
            Error::BadFrame => write!(f, "broken frame"),
            Error::Mismatch => write!(f, "answer does not match the request"),
            Error::Busy => write!(f, "host interface busy or stopped"),
            Error::Unsupported => write!(f, "unsupported value"),
            Error::NoHopId => write!(f, "no free hop id"),
            Error::NoAdapter => write!(f, "adapter missing"),
            Error::NotReady => write!(f, "router not ready"),
            Error::Operation(s) => write!(f, "router operation failed (status {s:#x})"),
            Error::Gone => write!(f, "host interface gone"),
        }
    }
}

/// Result of the USB4 logic.
pub type Result<T> = core::result::Result<T, Error>;
