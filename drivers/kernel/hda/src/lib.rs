//! # ultar-hda – the codecs behind an HDA controller, as pure logic
//!
//! **Area:** drivers (area 2, plan §3.0), kernel part. The built-in codec has loudspeakers, a microphone and their
//! sockets behind its pins. A controller next to a graphics chip has a second codec whose pins are the HDMI and
//! DisplayPort outputs. Here is everything about both that needs no hardware:
//!
//! * [`ways`]: the ways through the built-in codec, and which of them is used: headphones silence the loudspeakers;
//! * [`eld`]: what a monitor plays – read from its EDID, written and read as the "EDID-like data" (ELD) both sides
//!   of an HDA codec speak;
//! * [`digital`]: the codec's side – which pin, which converter, what they are told so that a stream reaches the
//!   monitor, and how it is let go of. Generic over [`digital::Codec`] (one verb, one answer): the kernel driver
//!   `gen-hda` asks a real codec, the tests one made of memory that also answers wrongly;
//! * [`pins`]: what the built-in codec has behind a pin (speakers, a socket), for the name a person reads. The sound
//!   driver process (`ultar-tontreiber`) reads it with the same code.
//!
//! Sources: Intel's High Definition Audio Specification 1.0a with its HDMI and DisplayPort additions (open), CTA-861
//! (audio blocks of an EDID). No GPL code was read for it.
//!
//! `no_std` with `alloc`, no `unsafe`, tested on the host.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]
#![deny(missing_docs)]

extern crate alloc;

pub mod digital;
pub mod eld;
pub mod pins;
pub mod ways;
