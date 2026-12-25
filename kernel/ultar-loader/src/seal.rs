//! The data key sealed in the TPM (VS-1, `ultar_slots::seal`): the loader's side.
//!
//! At every start, before any other program is loaded (so PCR 4 holds only the firmware's own
//! programs and this loader), the loader
//! 1. seals a waiting enrolment record from `ULTAR-BOOTCTL` (installer, or the unlock screen after the
//!    recovery key): NV index [`NV_INDEX`] is defined anew with the policy
//!    `PolicyPCR(0,2,4,7 = now) ∧ PolicyAuthValue(PIN)`, written under that policy, and the record is
//!    overwritten with zeros right after, whether sealing worked or not (fail-closed: a key that was
//!    not sealed is never kept in plain text);
//! 2. otherwise, when the index exists, compares its policy with the one the current PCRs give – a
//!    different start (another program before the loader, changed firmware, Secure Boot keys)
//!    is reported as [`State::Changed`] without asking for the PIN (no lockout strike);
//! 3. asks for the PIN ([`MAX_TRIES`] per start) and reads the key under the policy session. A wrong PIN
//!    counts in the TPM's dictionary-attack lockout (the index is not `NO_DA`);
//! 4. read-locks the index until the next TPM reset (`TPMA_NV_READ_STCLEAR` + `TPM2_NV_ReadLock`), so
//!    nothing started later in this boot can read it again, even with the PIN.
//!
//! Everything here is pure: the TPM is a [`Tpm`] (UEFI `SubmitCommand` in `main.rs`, swtpm in the
//! tests), the PIN comes from a closure. Commands after TPM 2.0 Library Part 3; numbers big endian.
//! The policy session is unsalted and unbound, the PIN travels as the policy password: someone who taps
//! the TPM bus sees PIN and key (as with every TPM without parameter encryption) – noted as a limit
//! in `docs/archiv/integration/installer-boot.md`.

use sha2::{Digest, Sha256};
pub use ultar_slots::seal::{
    Enrol, State, LAB_PIN, LAB_PIN_FILE, NV_INDEX, PAYLOAD_LEN, PCRS, PIN_MAX,
};

/// PIN attempts per start before the loader gives up (the TPM's lockout counts on top).
pub const MAX_TRIES: usize = 3;
/// Room for the longest command and answer.
pub const BUF: usize = 512;

const ST_NO_SESSIONS: u16 = 0x8001;
const ST_SESSIONS: u16 = 0x8002;
const RH_OWNER: u32 = 0x4000_0001;
const RH_NULL: u32 = 0x4000_0007;
const RS_PW: u32 = 0x4000_0009;
const ALG_SHA256: u16 = 0x000B;
const ALG_NULL: u16 = 0x0010;
const SE_POLICY: u8 = 0x01;

const CC_NV_UNDEFINE_SPACE: u32 = 0x122;
const CC_NV_DEFINE_SPACE: u32 = 0x12A;
const CC_NV_WRITE: u32 = 0x137;
const CC_NV_READ: u32 = 0x14E;
const CC_NV_READ_LOCK: u32 = 0x14F;
const CC_FLUSH_CONTEXT: u32 = 0x165;
const CC_NV_READ_PUBLIC: u32 = 0x169;
const CC_POLICY_AUTH_VALUE: u32 = 0x16B;
const CC_START_AUTH_SESSION: u32 = 0x176;
const CC_PCR_READ: u32 = 0x17E;
const CC_POLICY_PCR: u32 = 0x17F;
const CC_POLICY_PASSWORD: u32 = 0x18C;

/// `TPMA_NV`: written and read only under the policy, written whole, read-lockable until the next
/// TPM reset; dictionary-attack protection on (no `NO_DA`).
pub const NV_ATTRS: u32 = (1 << 3) | (1 << 12) | (1 << 19) | (1 << 31);
const NV_WRITTEN: u32 = 1 << 29;
const NV_READLOCKED: u32 = 1 << 28;

/// Index of the PCR selection bitmap: PCR 0, 2, 4, 7.
const PCR_SELECT: [u8; 3] = [0b1001_0101, 0, 0];

/// A marshalled command.
pub struct Cmd {
    buf: [u8; BUF],
    len: usize,
}

impl Cmd {
    pub(crate) fn new(tag: u16, code: u32) -> Self {
        let mut c = Cmd {
            buf: [0; BUF],
            len: 0,
        };
        c.u16(tag).u32(0).u32(code);
        c
    }
    fn put(&mut self, b: &[u8]) -> &mut Self {
        // every command below fits BUF (tested)
        if let Some(dst) = self.buf.get_mut(self.len..self.len + b.len()) {
            dst.copy_from_slice(b);
            self.len += b.len();
        }
        self
    }
    fn u8(&mut self, v: u8) -> &mut Self {
        self.put(&[v])
    }
    pub(crate) fn u16(&mut self, v: u16) -> &mut Self {
        self.put(&v.to_be_bytes())
    }
    pub(crate) fn u32(&mut self, v: u32) -> &mut Self {
        self.put(&v.to_be_bytes())
    }
    pub(crate) fn b2(&mut self, b: &[u8]) -> &mut Self {
        self.u16(b.len() as u16).put(b)
    }
    fn selection(&mut self) -> &mut Self {
        self.u32(1).u16(ALG_SHA256).u8(3).put(&PCR_SELECT)
    }
    /// Authorization area with one session: `handle`, empty nonce, no attributes, `secret` as the
    /// password (password session, or a policy session after PolicyPassword).
    pub(crate) fn auth(&mut self, handle: u32, secret: &[u8]) -> &mut Self {
        self.u32((4 + 2 + 1 + 2 + secret.len()) as u32)
            .u32(handle)
            .u16(0)
            .u8(0)
            .b2(secret)
    }
    pub(crate) fn done(mut self) -> Self {
        let len = (self.len as u32).to_be_bytes();
        self.buf[2..6].copy_from_slice(&len);
        self
    }
    /// The bytes for `SubmitCommand`.
    pub fn bytes(&self) -> &[u8] {
        &self.buf[..self.len]
    }
}

impl Drop for Cmd {
    fn drop(&mut self) {
        // commands carry the PIN and the key
        self.buf.fill(0);
    }
}

/// `TPM2_PCR_Read` of [`PCRS`].
pub fn pcr_read() -> Cmd {
    let mut c = Cmd::new(ST_NO_SESSIONS, CC_PCR_READ);
    c.selection();
    c.done()
}

/// `TPM2_NV_ReadPublic(NV_INDEX)`.
pub fn read_public() -> Cmd {
    let mut c = Cmd::new(ST_NO_SESSIONS, CC_NV_READ_PUBLIC);
    c.u32(NV_INDEX);
    c.done()
}

/// `TPM2_NV_UndefineSpace(owner, NV_INDEX)` (owner authorization empty).
pub fn undefine() -> Cmd {
    let mut c = Cmd::new(ST_SESSIONS, CC_NV_UNDEFINE_SPACE);
    c.u32(RH_OWNER).u32(NV_INDEX).auth(RS_PW, &[]);
    c.done()
}

/// `TPM2_NV_DefineSpace(owner)`: [`NV_INDEX`], authValue = `pin`, authPolicy = `policy`.
pub fn define(pin: &[u8], policy: &[u8; 32]) -> Cmd {
    let mut c = Cmd::new(ST_SESSIONS, CC_NV_DEFINE_SPACE);
    c.u32(RH_OWNER).auth(RS_PW, &[]).b2(pin);
    // TPM2B_NV_PUBLIC: nvIndex, nameAlg, attributes, authPolicy, dataSize
    c.u16(4 + 2 + 4 + 2 + 32 + 2)
        .u32(NV_INDEX)
        .u16(ALG_SHA256)
        .u32(NV_ATTRS)
        .b2(policy)
        .u16(PAYLOAD_LEN as u16);
    c.done()
}

/// `TPM2_StartAuthSession`: an unsalted, unbound policy session (SHA-256).
pub fn start_policy_session(nonce: &[u8; 16]) -> Cmd {
    let mut c = Cmd::new(ST_NO_SESSIONS, CC_START_AUTH_SESSION);
    c.u32(RH_NULL)
        .u32(RH_NULL)
        .b2(nonce)
        .u16(0)
        .u8(SE_POLICY)
        .u16(ALG_NULL)
        .u16(ALG_SHA256);
    c.done()
}

/// `TPM2_PolicyPCR(session, current values of PCRS)`.
pub fn policy_pcr(session: u32) -> Cmd {
    let mut c = Cmd::new(ST_NO_SESSIONS, CC_POLICY_PCR);
    c.u32(session).u16(0).selection();
    c.done()
}

/// `TPM2_PolicyPassword(session)`.
pub fn policy_password(session: u32) -> Cmd {
    let mut c = Cmd::new(ST_NO_SESSIONS, CC_POLICY_PASSWORD);
    c.u32(session);
    c.done()
}

/// `TPM2_FlushContext(handle)`.
pub fn flush(handle: u32) -> Cmd {
    let mut c = Cmd::new(ST_NO_SESSIONS, CC_FLUSH_CONTEXT);
    c.u32(handle);
    c.done()
}

/// `TPM2_NV_Write(NV_INDEX)` of `data` under the policy `session` with `pin`.
pub fn write(session: u32, pin: &[u8], data: &[u8; PAYLOAD_LEN]) -> Cmd {
    let mut c = Cmd::new(ST_SESSIONS, CC_NV_WRITE);
    c.u32(NV_INDEX)
        .u32(NV_INDEX)
        .auth(session, pin)
        .b2(data)
        .u16(0);
    c.done()
}

/// `TPM2_NV_Read(NV_INDEX)` of the whole payload under the policy `session` with `pin`.
pub fn read(session: u32, pin: &[u8]) -> Cmd {
    let mut c = Cmd::new(ST_SESSIONS, CC_NV_READ);
    c.u32(NV_INDEX)
        .u32(NV_INDEX)
        .auth(session, pin)
        .u16(PAYLOAD_LEN as u16)
        .u16(0);
    c.done()
}

/// `TPM2_NV_ReadLock(NV_INDEX)` under the policy `session` with `pin`.
pub fn read_lock(session: u32, pin: &[u8]) -> Cmd {
    let mut c = Cmd::new(ST_SESSIONS, CC_NV_READ_LOCK);
    c.u32(NV_INDEX).u32(NV_INDEX).auth(session, pin);
    c.done()
}

/// The policy digest for the PCR values `pcrs` (in the order of [`PCRS`]):
/// `H(H(0³² ‖ CC_PolicyPCR ‖ selection ‖ H(pcrs)) ‖ CC_PolicyAuthValue)` (PolicyPassword extends
/// the digest exactly as PolicyAuthValue does).
pub fn policy_digest(pcrs: &[[u8; 32]; 4]) -> [u8; 32] {
    let mut h = Sha256::new();
    for p in pcrs {
        h.update(p);
    }
    let pcr_digest = h.finalize();
    let mut sel = [0u8; 10];
    sel[..4].copy_from_slice(&1u32.to_be_bytes());
    sel[4..6].copy_from_slice(&ALG_SHA256.to_be_bytes());
    sel[6] = 3;
    sel[7..].copy_from_slice(&PCR_SELECT);
    let mut h = Sha256::new();
    h.update([0u8; 32]);
    h.update(CC_POLICY_PCR.to_be_bytes());
    h.update(sel);
    h.update(pcr_digest);
    let first = h.finalize();
    let mut h = Sha256::new();
    h.update(first);
    h.update(CC_POLICY_AUTH_VALUE.to_be_bytes());
    h.finalize().into()
}

fn be16(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(b.get(at..at + 2)?.try_into().ok()?))
}
fn be32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// The response code of an answer (header checked); `None` = malformed.
pub fn rc(resp: &[u8]) -> Option<u32> {
    let size = be32(resp, 2)?;
    if resp.len() < 10 || size as usize != resp.len() {
        return None;
    }
    be32(resp, 6)
}

/// What a refusal means for the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// Wrong PIN (`TPM_RC_AUTH_FAIL`, counted by the lockout).
    WrongPin,
    /// Dictionary-attack lockout (`TPM_RC_LOCKOUT`).
    Locked,
    /// Policy not satisfied (`TPM_RC_POLICY_FAIL`, `TPM_RC_VALUE` of PolicyPCR): another start.
    Policy,
    /// The index is missing (`TPM_RC_HANDLE`).
    Missing,
    /// Anything else.
    Other(u32),
}

/// Classifies a non-zero response code.
pub fn refusal(rc: u32) -> Refusal {
    if rc == 0x921 {
        return Refusal::Locked;
    }
    if rc & 0x80 != 0 {
        // format 1: error number in bits 0–5
        return match rc & 0x3F {
            0x0E => Refusal::WrongPin,
            0x1D => Refusal::Policy,
            0x0B => Refusal::Missing,
            _ => Refusal::Other(rc),
        };
    }
    Refusal::Other(rc)
}

/// Parses the answer of [`pcr_read`]: the four SHA-256 values in the order of [`PCRS`].
pub fn parse_pcrs(resp: &[u8]) -> Option<[[u8; 32]; 4]> {
    if rc(resp)? != 0 {
        return None;
    }
    // pcrUpdateCounter u32 @10, TPML_PCR_SELECTION @14 (count, hash, size, 3 bytes) = 10 bytes,
    // TPML_DIGEST @24: count, then 4 × (size 32, digest)
    if be32(resp, 14)? != 1
        || be16(resp, 18)? != ALG_SHA256
        || resp.get(20..24)? != [3, PCR_SELECT[0], 0, 0]
    {
        return None;
    }
    if be32(resp, 24)? != 4 {
        return None;
    }
    let mut out = [[0u8; 32]; 4];
    for (i, o) in out.iter_mut().enumerate() {
        let at = 28 + i * 34;
        if be16(resp, at)? != 32 {
            return None;
        }
        o.copy_from_slice(resp.get(at + 2..at + 34)?);
    }
    Some(out)
}

/// The public area of [`NV_INDEX`] as far as the loader needs it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NvPublic {
    /// `TPMA_NV`.
    pub attrs: u32,
    /// `authPolicy` (32 bytes for ours).
    pub policy: Option<[u8; 32]>,
    /// Data size.
    pub size: u16,
}

impl NvPublic {
    /// Exactly the index the loader defines (attributes apart from the state bits, policy, size).
    pub fn ours(&self) -> bool {
        self.attrs & !(NV_WRITTEN | NV_READLOCKED) == NV_ATTRS
            && self.policy.is_some()
            && self.size == PAYLOAD_LEN as u16
    }
    /// Written since it was defined.
    pub fn written(&self) -> bool {
        self.attrs & NV_WRITTEN != 0
    }
}

/// Parses the answer of [`read_public`]; `Ok(None)` = not defined.
pub fn parse_public(resp: &[u8]) -> Result<Option<NvPublic>, u32> {
    match rc(resp) {
        None => return Err(0),
        Some(0) => {}
        Some(code) if refusal(code) == Refusal::Missing => return Ok(None),
        Some(code) => return Err(code),
    }
    let attrs = be32(resp, 18).ok_or(0u32)?;
    let plen = be16(resp, 22).ok_or(0u32)? as usize;
    let size = be16(resp, 24 + plen).ok_or(0u32)?;
    if be32(resp, 12) != Some(NV_INDEX) {
        return Err(0);
    }
    let policy = if plen == 32 {
        let mut p = [0u8; 32];
        p.copy_from_slice(resp.get(24..56).ok_or(0u32)?);
        Some(p)
    } else {
        None
    };
    Ok(Some(NvPublic {
        attrs,
        policy,
        size,
    }))
}

/// The session handle of a [`start_policy_session`] answer.
pub fn parse_session(resp: &[u8]) -> Option<u32> {
    if rc(resp)? != 0 {
        return None;
    }
    be32(resp, 10)
}

/// The payload of a [`read`] answer.
pub fn parse_read(resp: &[u8], out: &mut [u8; PAYLOAD_LEN]) -> bool {
    // parameterSize u32 @10, TPM2B_MAX_NV_BUFFER @14
    if rc(resp) != Some(0) || be16(resp, 14) != Some(PAYLOAD_LEN as u16) {
        return false;
    }
    match resp.get(16..16 + PAYLOAD_LEN) {
        Some(b) => {
            out.copy_from_slice(b);
            true
        }
        None => false,
    }
}

/// The TPM as the loader talks to it.
pub trait Tpm {
    /// Sends `cmd`, returns the answer's length in `out` (`None`: the transport failed).
    fn submit(&mut self, cmd: &[u8], out: &mut [u8; BUF]) -> Option<usize>;
}

/// What the PIN prompt answered.
pub enum Pin {
    /// The digits typed (length ≤ [`PIN_MAX`]).
    Typed([u8; PIN_MAX], usize),
    /// The user gave up (Escape): go on to the recovery key.
    Skip,
}

/// A laboratory start that may open by itself (`lab`: a laboratory loader and [`LAB_PIN_FILE`] on the
/// start partition): the first question is answered with [`LAB_PIN`]; every later one – a wrong PIN,
/// so the installation chose its own – goes to the person. `None`: ask the person.
pub fn lab_answer(ask: Ask, lab: bool) -> Option<Pin> {
    if !lab || ask != Ask::First {
        return None;
    }
    let mut digits = [0u8; PIN_MAX];
    digits[..LAB_PIN.len()].copy_from_slice(LAB_PIN);
    Some(Pin::Typed(digits, LAB_PIN.len()))
}

/// What the prompt is told before asking.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    /// First question.
    First,
    /// The last PIN was wrong; `left` tries in this start.
    Again {
        /// Tries left.
        left: usize,
    },
}

/// Sends `cmd`; the response code (`Err(0)`: transport or malformed answer).
pub(crate) fn send(tpm: &mut dyn Tpm, cmd: Cmd, out: &mut [u8; BUF]) -> Result<usize, u32> {
    // TPM_RC_RETRY, TPM_RC_TESTING, TPM_RC_YIELDED: the same command again (a few times)
    for _ in 0..8 {
        let n = tpm.submit(cmd.bytes(), out).ok_or(0u32)?;
        match rc(&out[..n]) {
            Some(0) => return Ok(n),
            Some(0x922 | 0x90A | 0x908) => continue,
            Some(code) => return Err(code),
            None => return Err(0),
        }
    }
    Err(0x922)
}

/// Current PCR values of [`PCRS`].
fn pcrs(tpm: &mut dyn Tpm) -> Result<[[u8; 32]; 4], u32> {
    let mut out = [0u8; BUF];
    let n = send(tpm, pcr_read(), &mut out)?;
    parse_pcrs(&out[..n]).ok_or(0)
}

/// A policy session with PolicyPCR + PolicyPassword done.
fn session(tpm: &mut dyn Tpm, nonce: &[u8; 16]) -> Result<u32, u32> {
    let mut out = [0u8; BUF];
    let n = send(tpm, start_policy_session(nonce), &mut out)?;
    let s = parse_session(&out[..n]).ok_or(0u32)?;
    let r =
        send(tpm, policy_pcr(s), &mut out).and_then(|_| send(tpm, policy_password(s), &mut out));
    if let Err(e) = r {
        let _ = send(tpm, flush(s), &mut out);
        return Err(e);
    }
    Ok(s)
}

/// Runs `cmd(session)` in a fresh policy session; the session ends with the command (no
/// continueSession) or is flushed when the command fails.
fn with_session(
    tpm: &mut dyn Tpm,
    nonce: &[u8; 16],
    out: &mut [u8; BUF],
    cmd: &dyn Fn(u32) -> Cmd,
) -> Result<usize, u32> {
    let s = session(tpm, nonce)?;
    let r = send(tpm, cmd(s), out);
    if r.is_err() {
        let mut scratch = [0u8; BUF];
        let _ = send(tpm, flush(s), &mut scratch);
    }
    r
}

/// Seals `enrol` (step 1 of the module text): the index is defined anew for the current PCRs and the
/// record's PIN, the payload written and read back. `Err`: response code of the failing step.
pub fn enrol(tpm: &mut dyn Tpm, e: &Enrol, nonce: &[u8; 16]) -> Result<(), u32> {
    let mut out = [0u8; BUF];
    let policy = policy_digest(&pcrs(tpm)?);
    match send(tpm, undefine(), &mut out) {
        Ok(_) => {}
        Err(code) if refusal(code) == Refusal::Missing => {}
        Err(code) => return Err(code),
    }
    send(tpm, define(e.pin(), &policy), &mut out)?;
    let payload = e.payload;
    with_session(tpm, nonce, &mut out, &|s| write(s, e.pin(), &payload))?;
    out.fill(0);
    Ok(())
}

/// Step 2–4: reads the sealed key. `ask` is called for each PIN.
pub fn unseal(
    tpm: &mut dyn Tpm,
    nonce: &[u8; 16],
    ask: &mut dyn FnMut(Ask) -> Pin,
    key: &mut [u8; PAYLOAD_LEN],
) -> State {
    let mut out = [0u8; BUF];
    let public = match send(tpm, read_public(), &mut out) {
        Ok(n) => parse_public(&out[..n]),
        Err(code) if refusal(code) == Refusal::Missing => return State::None,
        Err(_) => return State::Failed,
    };
    let public = match public {
        Ok(Some(p)) if p.ours() && p.written() => p,
        Ok(_) => return State::None,
        Err(_) => return State::Failed,
    };
    let now = match pcrs(tpm) {
        Ok(p) => policy_digest(&p),
        Err(_) => return State::Failed,
    };
    if public.policy != Some(now) {
        return State::Changed;
    }
    let mut question = Ask::First;
    for tries in 1..=MAX_TRIES {
        let (mut digits, len) = match ask(question) {
            Pin::Typed(d, n) if n <= PIN_MAX => (d, n),
            _ => return State::WrongPin,
        };
        let pin = &digits[..len];
        let r = with_session(tpm, nonce, &mut out, &|s| read(s, pin));
        let state = match r {
            Ok(n) if parse_read(&out[..n], key) => {
                // nothing later in this start may read it again (needs the PIN once more)
                let mut lock_out = [0u8; BUF];
                let _ = with_session(tpm, nonce, &mut lock_out, &|s| read_lock(s, pin));
                Some(State::Key)
            }
            Ok(_) => Some(State::Failed),
            Err(code) => match refusal(code) {
                Refusal::WrongPin => None,
                Refusal::Locked => Some(State::Locked),
                Refusal::Policy => Some(State::Changed),
                _ => Some(State::Failed),
            },
        };
        digits.fill(0);
        out.fill(0);
        if let Some(s) = state {
            return s;
        }
        question = Ask::Again {
            left: MAX_TRIES - tries,
        };
    }
    State::WrongPin
}

#[cfg(test)]
#[path = "seal_tests.rs"]
pub(crate) mod tests;
