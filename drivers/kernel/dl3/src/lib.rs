// SPDX-License-Identifier: GPL-2.0-only
//! DisplayLink DL3 dock protocol as pure logic (test branch, not part of a release).
//!
//! The protocol is the vendor's and undocumented; what is here follows the Vino driver by Mike
//! Lothian (GPL-2.0), which is why this crate carries that licence.
//!
//! * [`wire`] – the framing of every message and the messages of the key exchange.
//! * [`hash`] – SHA-256 and HMAC-SHA-256.
//! * [`block`] – AES-128: one block, CMAC, counter mode.
//! * [`rsa`] – RSA-OAEP encryption under a 1024-bit public key.
//! * [`hdcp`] – the key derivations and verifiers of HDCP 2.2.
#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod block;
pub mod ella;
pub mod hash;
pub mod hdcp;
pub mod rsa;
pub mod seal;
pub mod vino;
pub mod wire;
