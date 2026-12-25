//! 32 bytes that only this machine's TPM holds, for the installation secret of `ultar-ident`
//! (OFFEN-PLAN 7.17, `docs/archiv/DEVICE-IDENTITY.md` §12 "At rest"): the file in `/data` is encrypted
//! under them, so a copied disk does not carry the identity along.
//!
//! The kernel asks for them once per start, while the firmware still runs (`efi/idkey.rs` there),
//! with the commands here: NV index [`INDEX`] in the owner hierarchy (owner authorization empty, as
//! for the floor's anchor). At the first start it is defined, filled from the TPM's own random
//! generator and locked against writing for good; at every start it is read. A cut between two of
//! these steps is made good at the next start. No PCR is part of it on purpose: a new firmware or
//! another boot program must not end the identity. What that leaves open (another system started on
//! this very machine can read the index too) is the task of the sealed data key ([`crate::seal`]).
//!
//! Pure: the TPM is a [`Tpm`] (`SubmitCommand` in the kernel, swtpm in the tests).

use crate::seal::{rc, refusal, send, Cmd, Refusal, Tpm, BUF};

/// The NV index (owner range; next to the floor's two indices and the sealed data key).
pub const INDEX: u32 = 0x0180_554F;
/// Bytes it holds.
pub const LEN: usize = 32;

const ST_NO_SESSIONS: u16 = 0x8001;
const ST_SESSIONS: u16 = 0x8002;
const RH_OWNER: u32 = 0x4000_0001;
const RS_PW: u32 = 0x4000_0009;
const ALG_SHA256: u16 = 0x000B;
const CC_NV_DEFINE_SPACE: u32 = 0x12A;
const CC_NV_WRITE: u32 = 0x137;
const CC_NV_WRITE_LOCK: u32 = 0x138;
const CC_NV_READ: u32 = 0x14E;
const CC_NV_READ_PUBLIC: u32 = 0x169;
const CC_GET_RANDOM: u32 = 0x17B;

const WRITELOCKED: u32 = 1 << 11;
const WRITTEN: u32 = 1 << 29;
/// `AUTHWRITE | WRITEDEFINE | AUTHREAD | NO_DA`: written once, then locked until it is undefined;
/// read under the empty password; a failed try never counts for the TPM's lockout.
pub const ATTRS: u32 = (1 << 2) | (1 << 13) | (1 << 18) | (1 << 25);

/// Why there are no bytes at this start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fail {
    /// The index holds something that is not ours: left alone.
    Foreign,
    /// The TPM refused with this code (0: no usable answer).
    Rc(u32),
}

/// `TPM2_GetRandom(32)`.
fn random() -> Cmd {
    let mut c = Cmd::new(ST_NO_SESSIONS, CC_GET_RANDOM);
    c.u16(LEN as u16);
    c.done()
}

fn read_public() -> Cmd {
    let mut c = Cmd::new(ST_NO_SESSIONS, CC_NV_READ_PUBLIC);
    c.u32(INDEX);
    c.done()
}

/// `TPM2_NV_DefineSpace(owner, empty password, INDEX)`.
fn define() -> Cmd {
    let mut c = Cmd::new(ST_SESSIONS, CC_NV_DEFINE_SPACE);
    c.u32(RH_OWNER).auth(RS_PW, &[]).b2(&[]);
    // TPM2B_NV_PUBLIC: nvIndex, nameAlg, attributes, authPolicy (empty), dataSize
    c.u16(4 + 2 + 4 + 2 + 2)
        .u32(INDEX)
        .u16(ALG_SHA256)
        .u32(ATTRS)
        .b2(&[])
        .u16(LEN as u16);
    c.done()
}

/// A command that names the index twice (authorization and object), up to its parameters.
fn on_index(code: u32) -> Cmd {
    let mut c = Cmd::new(ST_SESSIONS, code);
    c.u32(INDEX).u32(INDEX).auth(RS_PW, &[]);
    c
}

/// The attributes of the index; `None`: not defined.
fn attributes(tpm: &mut dyn Tpm) -> Result<Option<u32>, Fail> {
    let mut out = [0u8; BUF];
    let n = match send(tpm, read_public(), &mut out) {
        Ok(n) => n,
        Err(code) if refusal(code) == Refusal::Missing => return Ok(None),
        Err(code) => return Err(Fail::Rc(code)),
    };
    let word = |at: usize| {
        out[..n]
            .get(at..at + 4)
            .and_then(|b| b.try_into().ok())
            .map(u32::from_be_bytes)
    };
    // TPM2B_NV_PUBLIC @10: size, nvIndex, nameAlg, attributes, authPolicy (empty) @22, dataSize
    let (Some(index), Some(attrs), Some(rest)) = (word(12), word(18), word(22)) else {
        return Err(Fail::Rc(0));
    };
    if index != INDEX || attrs & !(WRITTEN | WRITELOCKED) != ATTRS || rest != LEN as u32 {
        return Err(Fail::Foreign);
    }
    Ok(Some(attrs))
}

/// The 32 bytes of the TPM2B at `at` of an answer.
fn bytes(answer: &[u8], at: usize) -> Result<[u8; LEN], Fail> {
    let len = (LEN as u16).to_be_bytes();
    if rc(answer) != Some(0) || answer.get(at..at + 2) != Some(&len[..]) {
        return Err(Fail::Rc(0));
    }
    answer
        .get(at + 2..at + 2 + LEN)
        .and_then(|b| b.try_into().ok())
        .ok_or(Fail::Rc(0))
}

fn run(tpm: &mut dyn Tpm, cmd: Cmd, out: &mut [u8; BUF]) -> Result<usize, Fail> {
    send(tpm, cmd, out).map_err(Fail::Rc)
}

/// The bytes of this machine: made at the first start, the same at every later one until somebody
/// clears the TPM.
pub fn obtain(tpm: &mut dyn Tpm) -> Result<[u8; LEN], Fail> {
    let mut out = [0u8; BUF];
    let attrs = match attributes(tpm)? {
        Some(attrs) => attrs,
        None => {
            run(tpm, define(), &mut out)?;
            ATTRS
        }
    };
    if attrs & WRITTEN == 0 {
        let n = run(tpm, random(), &mut out)?;
        let fresh = bytes(&out[..n], 10)?;
        let mut write = on_index(CC_NV_WRITE);
        write.b2(&fresh).u16(0);
        run(tpm, write.done(), &mut out)?;
    }
    // before its first use: what could still be replaced must not encrypt anything
    if attrs & WRITELOCKED == 0 {
        run(tpm, on_index(CC_NV_WRITE_LOCK).done(), &mut out)?;
    }
    let mut read = on_index(CC_NV_READ);
    read.u16(LEN as u16).u16(0);
    let n = run(tpm, read.done(), &mut out)?;
    let key = bytes(&out[..n], 14);
    out.fill(0);
    key
}

#[cfg(test)]
#[path = "idkey_tests.rs"]
mod tests;
