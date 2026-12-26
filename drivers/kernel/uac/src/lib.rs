//! # ultar-uac - USB sound cards as pure logic
//!
//! **Area:** drivers, kernel part. The Ultar kernel's driver for USB sound cards (headsets,
//! microphones, the microphone of a camera, USB speakers) is split in two:
//!
//! * this crate: what needs no hardware - reading the audio streaming interfaces out of a
//!   configuration descriptor and choosing a format and alternate setting ([`desc`]), how many
//!   frames each isochronous packet carries ([`pace`]), which are on their way ([`slots`]), and the conversion between the card's
//!   format and what the system's sound nodes speak: 48 kHz, 16 bit, stereo ([`conv`]);
//! * and who the card says it is ([`who`]);
//! * the kernel module (`kernel/ultar-kern/src/drivers/gen_xhci/uac.rs`): endpoints, transfers
//!   and the node `/dev/ultar/pcm-usb<N>`.
//!
//! Norm: "Universal Serial Bus Device Class Definition for Audio Devices" 1.0 and "... for
//! Audio Data Formats" 1.0 (USB-IF, public). Only PCM (format type I, 16 bit, one or two
//! channels) is taken. Audio Class 2.0 (protocol 0x20) is read by [`v2`]: the clock entities and
//! the class requests for their rates (RANGE, CUR); [`desc::layout_with`] chooses over both.
//! Mute and volume of the card itself, which may stand shut when it is plugged in: [`units`].
//!
//! Everything is `no_std` with `alloc`, without `unsafe`.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![deny(missing_docs)]

extern crate alloc;

pub mod conv;
pub mod desc;
pub mod pace;
pub mod slots;
pub mod units;
pub mod v2;
pub mod who;

/// The sample rate of the system's sound nodes.
pub const SYSTEM_RATE: u32 = 48_000;
/// Bytes of one frame of the system's sound nodes (16 bit, stereo).
pub const SYSTEM_FRAME: usize = 4;
