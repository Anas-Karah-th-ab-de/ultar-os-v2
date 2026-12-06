//! # ultar-zufall - the kernel's random service as pure logic
//!
//! **Area:** system core, used by the kernel (`kernel/ultar-kern/src/zufall.rs`). The kernel's
//! random service is split in two:
//!
//! * this crate: everything that needs no hardware and can be tested on the host - SHA-256 for
//!   the entropy pool ([`sha256`]), the ChaCha20 block function ([`chacha`]), the generator with
//!   its credit, reseed counter and fast key erasure ([`drbg`]), the health tests of NIST
//!   SP 800-90B §4.4 for the timing-jitter source ([`gesundheit`]) and the check of the values
//!   the processor's RDRAND/RDSEED give ([`cpu`]);
//! * the kernel module: the lock, the processor instructions (CPUID, RDSEED, RDRAND, RDTSC) and
//!   the interface for the kernel and the system calls.
//!
//! Everything is `no_std`, without allocation and without `unsafe`.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#![deny(missing_docs)]

pub mod chacha;
pub mod cpu;
pub mod drbg;
pub mod gesundheit;
pub mod sha256;

pub use drbg::{Drbg, NichtGesaet, RESEED_BYTES, SEED_BITS};
pub use gesundheit::{jitter_sammeln, Ausfall, Gesundheit};
pub use sha256::sha256;
