//! The TPM 2.0 commands of the floor anchor ([`crate::anchor`], `docs/archiv/integration/boot-ab.md`), marshalled
//! by hand into fixed buffers (the loader has no heap) and parsed from the TPM's answers. Pure: the
//! loader hands the bytes to `EFI_TCG2_PROTOCOL.SubmitCommand` (`main.rs`, `nvfloor.rs`); the host tests
//! feed answers built after TPM 2.0 Library Part 3 (commands) and Part 2 (structures).
//!
//! Two NV indices in the owner hierarchy (owner authorization empty, as a TPM leaves the factory):
//! [`COUNTER`] (`TPM_NT_COUNTER`: can only grow, written by `TPM2_NV_Increment`) and [`BASE`] (8 bytes,
//! `TPMA_NV_WRITEDEFINE`: written once, then locked by `TPM2_NV_WriteLock` until it is undefined). The
//! TPM's floor is `counter − base` (wrapping). Every number on the wire is big endian.

/// NV index of the counter (owner range 0x01800000–0x01BFFFFF).
pub const COUNTER: u32 = 0x0180_554C;
/// NV index of the base.
pub const BASE: u32 = 0x0180_554D;
/// `TPM_RH_OWNER`.
pub const RH_OWNER: u32 = 0x4000_0001;
/// `TPM_RS_PW`: the password session (here with an empty password).
const RS_PW: u32 = 0x4000_0009;
const ST_NO_SESSIONS: u16 = 0x8001;
const ST_SESSIONS: u16 = 0x8002;
/// `TPM_ALG_SHA256`, the name algorithm of both indices.
const ALG_SHA256: u16 = 0x000B;

const CC_NV_UNDEFINE_SPACE: u32 = 0x122;
const CC_NV_DEFINE_SPACE: u32 = 0x12A;
const CC_NV_INCREMENT: u32 = 0x134;
const CC_NV_WRITE: u32 = 0x137;
const CC_NV_WRITE_LOCK: u32 = 0x138;
const CC_NV_READ: u32 = 0x14E;
const CC_NV_READ_PUBLIC: u32 = 0x169;

/// `TPMA_NV_AUTHWRITE`.
pub const AUTHWRITE: u32 = 1 << 2;
/// `TPM_NT_COUNTER` in the type field (bits 4–7).
pub const NT_COUNTER: u32 = 1 << 4;
/// `TPMA_NV_WRITELOCKED`.
pub const WRITELOCKED: u32 = 1 << 11;
/// `TPMA_NV_WRITEDEFINE`.
pub const WRITEDEFINE: u32 = 1 << 13;
/// `TPMA_NV_OWNERREAD`.
pub const OWNERREAD: u32 = 1 << 17;
/// `TPMA_NV_AUTHREAD`.
pub const AUTHREAD: u32 = 1 << 18;
/// `TPMA_NV_NO_DA`: failed authorizations never lock the index out (dictionary attack protection).
pub const NO_DA: u32 = 1 << 25;
/// `TPMA_NV_WRITTEN`.
pub const WRITTEN: u32 = 1 << 29;
/// Attributes of [`COUNTER`]: anyone may read and increment it (empty password), nobody lower it.
pub const COUNTER_ATTRS: u32 = NT_COUNTER | AUTHWRITE | OWNERREAD | AUTHREAD | NO_DA;
/// Attributes of [`BASE`]: written once by the loader, then locked until undefined.
pub const BASE_ATTRS: u32 = AUTHWRITE | WRITEDEFINE | OWNERREAD | AUTHREAD | NO_DA;
/// Data size of both indices.
pub const DATA_SIZE: u16 = 8;

/// Room for the longest command.
pub const MAX_COMMAND: usize = 64;

/// A marshalled command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Command {
    buf: [u8; MAX_COMMAND],
    len: usize,
}

impl Command {
    /// The bytes for `SubmitCommand`.
    pub fn bytes(&self) -> &[u8] {
        &self.buf[..self.len]
    }

    fn new(tag: u16, code: u32) -> Self {
        let mut c = Self {
            buf: [0; MAX_COMMAND],
            len: 0,
        };
        c.u16(tag).u32(0).u32(code);
        c
    }

    fn put(&mut self, bytes: &[u8]) -> &mut Self {
        // every command below is shorter than MAX_COMMAND (tested)
        if let Some(dst) = self.buf.get_mut(self.len..self.len + bytes.len()) {
            dst.copy_from_slice(bytes);
            self.len += bytes.len();
        }
        self
    }
    fn u16(&mut self, v: u16) -> &mut Self {
        self.put(&v.to_be_bytes())
    }
    fn u32(&mut self, v: u32) -> &mut Self {
        self.put(&v.to_be_bytes())
    }

    /// The password session with an empty password (authorizationSize + TPMS_AUTH_COMMAND).
    fn empty_auth(&mut self) -> &mut Self {
        // sessionHandle, nonceCaller (empty), sessionAttributes (none), hmac = password (empty)
        self.u32(9).u32(RS_PW).u16(0).put(&[0]).u16(0)
    }

    fn done(mut self) -> Self {
        let len = (self.len as u32).to_be_bytes();
        self.buf[2..6].copy_from_slice(&len);
        self
    }
}

/// `TPM2_NV_ReadPublic(index)`.
pub fn read_public(index: u32) -> Command {
    let mut c = Command::new(ST_NO_SESSIONS, CC_NV_READ_PUBLIC);
    c.u32(index);
    c.done()
}

/// `TPM2_NV_DefineSpace(owner, empty auth, index with attrs, 8 bytes)`.
pub fn define(index: u32, attrs: u32) -> Command {
    let mut c = Command::new(ST_SESSIONS, CC_NV_DEFINE_SPACE);
    c.u32(RH_OWNER).empty_auth();
    // auth (TPM2B_AUTH, empty), publicInfo (TPM2B_NV_PUBLIC: 14 bytes of TPMS_NV_PUBLIC)
    c.u16(0).u16(14).u32(index).u16(ALG_SHA256).u32(attrs);
    c.u16(0).u16(DATA_SIZE);
    c.done()
}

/// `TPM2_NV_UndefineSpace(owner, index)`.
pub fn undefine(index: u32) -> Command {
    let mut c = Command::new(ST_SESSIONS, CC_NV_UNDEFINE_SPACE);
    c.u32(RH_OWNER).u32(index).empty_auth();
    c.done()
}

/// `TPM2_NV_Increment(index, index)`.
pub fn increment(index: u32) -> Command {
    index_command(CC_NV_INCREMENT, index)
}

/// `TPM2_NV_WriteLock(index, index)`.
pub fn write_lock(index: u32) -> Command {
    index_command(CC_NV_WRITE_LOCK, index)
}

/// `TPM2_NV_Read(index, index, 8 bytes at offset 0)`.
pub fn read(index: u32) -> Command {
    let mut c = Command::new(ST_SESSIONS, CC_NV_READ);
    c.u32(index).u32(index).empty_auth();
    c.u16(DATA_SIZE).u16(0);
    c.done()
}

/// `TPM2_NV_Write(index, index, value as 8 bytes at offset 0)`.
pub fn write(index: u32, value: u64) -> Command {
    let mut c = Command::new(ST_SESSIONS, CC_NV_WRITE);
    c.u32(index).u32(index).empty_auth();
    c.u16(DATA_SIZE).put(&value.to_be_bytes()).u16(0);
    c.done()
}

fn index_command(code: u32, index: u32) -> Command {
    let mut c = Command::new(ST_SESSIONS, code);
    c.u32(index).u32(index).empty_auth();
    c.done()
}

/// Why a TPM answer is not what the loader asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fail {
    /// No answer, or too short / inconsistent to be one.
    Malformed,
    /// The TPM refused with this response code.
    Rc(u32),
}

fn be16(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(b.get(at..at + 2)?.try_into().ok()?))
}
fn be32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// The response code of an answer (its header checked: size field = length of the answer).
pub fn response_code(resp: &[u8]) -> Result<u32, Fail> {
    let size = be32(resp, 2).ok_or(Fail::Malformed)?;
    if resp.len() < 10 || size as usize != resp.len() {
        return Err(Fail::Malformed);
    }
    be32(resp, 6).ok_or(Fail::Malformed)
}

/// The answer reports success.
pub fn ok(resp: &[u8]) -> Result<(), Fail> {
    match response_code(resp)? {
        0 => Ok(()),
        rc => Err(Fail::Rc(rc)),
    }
}

/// `TPM_RC_HANDLE` for a handle (format 1, no parameter bit): the index is not defined.
pub fn is_missing(rc: u32) -> bool {
    rc & 0x80 != 0 && rc & 0x40 == 0 && rc & 0x3F == 0x0B
}

/// What `TPM2_NV_ReadPublic` said about an index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Public {
    /// Not defined.
    Missing,
    /// Defined with these attributes and this data size.
    Defined {
        /// `TPMA_NV`.
        attrs: u32,
        /// Bytes of data.
        size: u16,
    },
}

/// Parses the answer of [`read_public`] for `index`.
pub fn parse_read_public(resp: &[u8], index: u32) -> Result<Public, Fail> {
    match response_code(resp)? {
        0 => {}
        rc if is_missing(rc) => return Ok(Public::Missing),
        rc => return Err(Fail::Rc(rc)),
    }
    // TPM2B_NV_PUBLIC: size, nvIndex, nameAlg, attributes, authPolicy (TPM2B), dataSize
    let total = be16(resp, 10).ok_or(Fail::Malformed)? as usize;
    let policy = be16(resp, 22).ok_or(Fail::Malformed)? as usize;
    let size = be16(resp, 24 + policy).ok_or(Fail::Malformed)?;
    if total != 14 + policy || be32(resp, 12) != Some(index) {
        return Err(Fail::Malformed);
    }
    let attrs = be32(resp, 18).ok_or(Fail::Malformed)?;
    Ok(Public::Defined { attrs, size })
}

/// Parses the answer of [`read`]: the 8 bytes as a number.
pub fn parse_read(resp: &[u8]) -> Result<u64, Fail> {
    ok(resp)?;
    // parameterSize, TPM2B_MAX_NV_BUFFER
    if be16(resp, 14) != Some(DATA_SIZE) {
        return Err(Fail::Malformed);
    }
    let bytes = resp.get(16..24).ok_or(Fail::Malformed)?;
    Ok(u64::from_be_bytes(
        bytes.try_into().map_err(|_| Fail::Malformed)?,
    ))
}

/// The two indices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// [`COUNTER`].
    Counter,
    /// [`BASE`].
    Base,
}

/// What the public area says about an index of `kind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seen {
    /// Its state is known without reading it.
    State(crate::anchor::Index),
    /// It is ours and holds a value: read it.
    ReadValue,
}

/// Classifies an index from its public area: exactly our attributes and 8 bytes, or foreign.
pub fn classify(kind: Kind, public: Public) -> Seen {
    use crate::anchor::Index;
    let (attrs, size) = match public {
        Public::Missing => return Seen::State(Index::Missing),
        Public::Defined { attrs, size } => (attrs, size),
    };
    let (want, state_bits) = match kind {
        Kind::Counter => (COUNTER_ATTRS, WRITTEN),
        Kind::Base => (BASE_ATTRS, WRITTEN | WRITELOCKED),
    };
    if attrs & !state_bits != want || size != DATA_SIZE {
        return Seen::State(Index::Foreign);
    }
    let (written, locked) = (attrs & WRITTEN != 0, attrs & WRITELOCKED != 0);
    match (kind, written, locked) {
        (Kind::Counter, false, _) => Seen::State(Index::Unwritten),
        (Kind::Counter, true, _) | (Kind::Base, true, true) => Seen::ReadValue,
        // locked before anything was written: it can never hold a base
        (Kind::Base, false, true) => Seen::State(Index::Foreign),
        (Kind::Base, _, false) => Seen::State(Index::Open),
    }
}

#[cfg(test)]
#[path = "tpm_tests.rs"]
mod tests;
