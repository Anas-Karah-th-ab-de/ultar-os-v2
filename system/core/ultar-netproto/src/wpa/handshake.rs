//! The supplicant's side of the 4-way handshake (12.7.6) and the group-key
//! handshake (12.7.7) for WPA2-Personal with CCMP. In a WPA/WPA2 mixed
//! network the group key is a TKIP key (the pairwise one stays CCMP).
//!
//! Protections: the replay counter must grow on every MIC-checked frame;
//! message 3 must carry the ANonce of message 1 and the network's own RSN
//! element (downgrade); a key already installed is never installed again
//! (key reinstallation, "KRACK"): a repeated message 3 or group message is
//! answered, its keys are not handed out a second time.
//!
//! An access point may renew the pairwise key inside a connection (12.7.6.1): its message 1 comes
//! after the handshake and starts another one beside the keys in use ([`Supplicant::receive_linked`]).
//! That message carries no proof, so nothing changes before a message 3 proves the new key; the own
//! nonce is a fresh one each time, so a repeated message 1 never leads back to a key in use.

use super::eapol::{info, received_mic_ok, KeyFrame};
use super::keys::{Pmk, Ptk};
use super::rsn::{Cipher, RsnInfo};
use super::{KeyMgmt, WpaError};
use crate::ie;
use crate::Mac;
use aes_kw::{KeyInit, KwAes128};
use zeroize::{Zeroize, Zeroizing};

/// Length of the CCMP group key.
pub const GTK_LEN: usize = 16;
/// Length of the TKIP group key of a WPA/WPA2 mixed network.
pub const TKIP_GTK_LEN: usize = 32;

/// A group key to install.
#[derive(Clone, PartialEq, Eq)]
pub struct GroupKey {
    /// Key index (1–3).
    pub index: u8,
    /// The key: 16 bytes (CCMP, BIP), or the 32 bytes of a TKIP group key as the standard
    /// orders them (12.7.1.3: temporal key 16, Michael key of what the access point sends 8,
    /// Michael key of what a station would send 8).
    pub key: Zeroizing<Vec<u8>>,
    /// Receive sequence counter to start from.
    pub rsc: [u8; 8],
}

impl std::fmt::Debug for GroupKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "GroupKey {{ index: {}, .. }}", self.index)
    }
}

/// What the caller does with a frame's outcome.
#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    /// Send this frame to the authenticator.
    Send(Vec<u8>),
    /// Send message 4, then install the pairwise key and the group key and
    /// open the port.
    Complete {
        /// Message 4.
        reply: Vec<u8>,
        /// Temporal key (CCMP) for the pairwise key.
        tk: Zeroizing<Vec<u8>>,
        /// The group key.
        group: GroupKey,
        /// The integrity group key for protected management frames (index 4 or 5), if the
        /// network gave one.
        igtk: Option<GroupKey>,
    },
    /// The pairwise key was renewed: send message 4 (still under the old key), then install.
    Renewed {
        /// Message 4.
        reply: Vec<u8>,
        /// The new temporal key.
        tk: Zeroizing<Vec<u8>>,
        /// The group key, when it is not the one in use.
        group: Option<GroupKey>,
        /// A new integrity group key, if the message carried one.
        igtk: Option<GroupKey>,
    },
    /// Send the group message 2, then install the new group key.
    Rekey {
        /// Group message 2.
        reply: Vec<u8>,
        /// The new group key.
        group: GroupKey,
        /// A new integrity group key, if the message carried one.
        igtk: Option<GroupKey>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    WaitMsg1,
    WaitMsg3,
    Done,
}

/// A renewal of the pairwise key that waits for its message 3.
struct Renewal {
    anonce: [u8; 32],
    snonce: Zeroizing<[u8; 32]>,
    ptk: Ptk,
}

/// One handshake with one access point.
pub struct Supplicant {
    pmk: Pmk,
    aa: Mac,
    spa: Mac,
    ap_rsn: Vec<u8>,
    own_rsn: Vec<u8>,
    snonce: [u8; 32],
    anonce: Option<[u8; 32]>,
    ptk: Option<Ptk>,
    replay: Option<u64>,
    gtk: Zeroizing<Vec<u8>>,
    igtk: Zeroizing<Vec<u8>>,
    /// Length of the group key of the group cipher asked for in `own_rsn`.
    gtk_len: usize,
    mgmt: KeyMgmt,
    phase: Phase,
    renewal: Option<Renewal>,
}

impl Drop for Supplicant {
    fn drop(&mut self) {
        self.snonce.zeroize();
    }
}

impl std::fmt::Debug for Supplicant {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Supplicant {{ phase: {:?}, .. }}", self.phase)
    }
}

impl Supplicant {
    /// A handshake of `spa` (own address) with `aa`, whose RSN element (from
    /// its beacon or probe response) is `ap_rsn`; `own_rsn` is the element
    /// sent in the association request (its group cipher decides the length
    /// of the group key taken), `snonce` 32 fresh random bytes.
    pub fn new(
        pmk: Pmk,
        aa: Mac,
        spa: Mac,
        ap_rsn: Vec<u8>,
        own_rsn: Vec<u8>,
        snonce: [u8; 32],
    ) -> Self {
        let gtk_len = match RsnInfo::parse(&own_rsn).map(|r| r.group) {
            Ok(Cipher::Tkip) => TKIP_GTK_LEN,
            _ => GTK_LEN,
        };
        Supplicant {
            pmk,
            aa,
            spa,
            ap_rsn,
            own_rsn,
            snonce,
            anonce: None,
            ptk: None,
            replay: None,
            gtk: Zeroizing::new(Vec::new()),
            igtk: Zeroizing::new(Vec::new()),
            gtk_len,
            mgmt: KeyMgmt::Psk,
            phase: Phase::WaitMsg1,
            renewal: None,
        }
    }
    /// The same handshake with the key management `mgmt` (SAE: the PMK of the SAE exchange,
    /// SHA-256 key derivation, AES-CMAC MIC).
    pub fn with_key_mgmt(mut self, mgmt: KeyMgmt) -> Self {
        self.mgmt = mgmt;
        self
    }
    /// A new sign-in gave another key: the next handshake is made with it.
    pub fn renew_pmk(&mut self, pmk: Pmk) {
        self.pmk = pmk;
    }
    /// Key descriptor version of the frames of this key management.
    fn version(&self) -> u16 {
        match self.mgmt {
            KeyMgmt::Psk | KeyMgmt::Eap => info::VERSION_2,
            KeyMgmt::EapSha256 => info::VERSION_3,
            KeyMgmt::Sae => info::VERSION_AKM,
        }
    }
    /// A new integrity group key of decrypted key data (`None`: none, or the one already known).
    fn new_igtk(&mut self, plain: &[u8]) -> Option<GroupKey> {
        let k = igtk_kde(plain).filter(|k| k.key != self.igtk)?;
        self.igtk = k.key.clone();
        Some(k)
    }

    /// The 4-way handshake finished.
    pub fn complete(&self) -> bool {
        self.phase == Phase::Done
    }

    /// Handles one EAPOL frame from the authenticator. An error means: drop
    /// the frame (a wrong MIC on message 3 hints at a wrong passphrase).
    pub fn receive(&mut self, bytes: &[u8]) -> Result<Step, WpaError> {
        let frame = KeyFrame::parse(bytes)?;
        if frame.info & info::VERSION != self.version() || !frame.has(info::ACK) {
            return Err(WpaError::Unexpected);
        }
        let pairwise = frame.has(info::PAIRWISE);
        match (pairwise, frame.has(info::MIC)) {
            (true, false) if self.phase != Phase::Done => self.message_1(&frame),
            (true, true) if self.phase != Phase::WaitMsg1 => self.message_3(&frame, bytes),
            (false, true) if self.phase == Phase::Done => self.group_1(&frame, bytes),
            _ => Err(WpaError::Unexpected),
        }
    }

    /// Handles one EAPOL frame on a link whose handshake is done: like [`Self::receive`], and a
    /// message 1 begins a renewal of the pairwise key with `snonce`, 32 fresh random bytes (a new
    /// value for every frame; it is used only then).
    pub fn receive_linked(&mut self, bytes: &[u8], snonce: [u8; 32]) -> Result<Step, WpaError> {
        let f = KeyFrame::parse(bytes)?;
        let first = f.has(info::ACK | info::PAIRWISE) && !f.has(info::MIC);
        let fits = f.info & info::VERSION == self.version();
        if self.phase == Phase::Done && first && fits {
            return self.renew(&f, snonce);
        }
        let ours = self
            .renewal
            .as_ref()
            .is_some_and(|r| r.anonce == f.nonce && Some(f.nonce) != self.anonce);
        if fits && ours && f.has(info::ACK | info::PAIRWISE | info::MIC) {
            return self.renewed(&f, bytes);
        }
        self.receive(bytes)
    }

    /// Message 1 of a renewal: message 2 under the key to come; the keys in use stay.
    fn renew(&mut self, f: &KeyFrame, snonce: [u8; 32]) -> Result<Step, WpaError> {
        if f.has(info::INSTALL) || f.has(info::ENCRYPTED) {
            return Err(WpaError::Unexpected);
        }
        if self.replay.is_some_and(|r| f.replay <= r) {
            return Err(WpaError::Replay);
        }
        // message 1 again, because message 2 was lost or late: the same answer, so that either copy
        // fits the message 3 that follows
        let begun = self.renewal.as_ref().filter(|r| r.anonce == f.nonce);
        let snonce = begun.map_or(snonce, |r| *r.snonce);
        let ptk = Ptk::derive_for(self.mgmt, &self.pmk, &self.aa, &self.spa, &f.nonce, &snonce);
        let reply = KeyFrame {
            version: f.version,
            info: info::MIC | info::PAIRWISE | (f.info & info::SECURE) | self.version(),
            key_len: 0,
            replay: f.replay,
            nonce: snonce,
            rsc: [0; 8],
            mic: [0; 16],
            data: self.own_rsn.clone(),
        };
        let reply = reply.sign_for(self.mgmt, ptk.kck());
        self.renewal = Some(Renewal {
            anonce: f.nonce,
            snonce: Zeroizing::new(snonce),
            ptk,
        });
        Ok(Step::Send(reply))
    }

    /// Message 3 of a renewal: it proves the new key, which takes the place of the old one.
    fn renewed(&mut self, f: &KeyFrame, bytes: &[u8]) -> Result<Step, WpaError> {
        if !f.has(info::INSTALL | info::ENCRYPTED | info::SECURE) {
            return Err(WpaError::Unexpected);
        }
        let new = self.renewal.as_ref().ok_or(WpaError::Unexpected)?;
        self.check_with(&new.ptk, f, bytes)?;
        let plain = unwrap(new.ptk.kek(), &f.data)?;
        let ap_rsn = ie::find_raw(&plain, ie::RSN).ok_or(WpaError::RsnMismatch)?;
        if ap_rsn != self.ap_rsn {
            return Err(WpaError::RsnMismatch);
        }
        let (index, key) = gtk_kde(&plain, self.gtk_len)?;
        let new = self.renewal.take().ok_or(WpaError::Unexpected)?;
        let tk = Zeroizing::new(new.ptk.tk().to_vec());
        self.ptk = Some(new.ptk);
        self.anonce = Some(new.anonce);
        self.replay = Some(f.replay);
        let reply = self.sign(KeyFrame {
            version: f.version,
            info: info::MIC | info::SECURE | info::PAIRWISE | self.version(),
            key_len: 0,
            replay: f.replay,
            nonce: [0; 32],
            rsc: [0; 8],
            mic: [0; 16],
            data: Vec::new(),
        })?;
        let group = (key != self.gtk).then(|| GroupKey {
            index,
            key: key.clone(),
            rsc: f.rsc,
        });
        self.gtk = key;
        let igtk = self.new_igtk(&plain);
        Ok(Step::Renewed {
            reply,
            tk,
            group,
            igtk,
        })
    }

    fn message_1(&mut self, f: &KeyFrame) -> Result<Step, WpaError> {
        if f.has(info::INSTALL) || f.has(info::ENCRYPTED) {
            return Err(WpaError::Unexpected);
        }
        self.ptk = Some(Ptk::derive_for(
            self.mgmt,
            &self.pmk,
            &self.aa,
            &self.spa,
            &f.nonce,
            &self.snonce,
        ));
        self.anonce = Some(f.nonce);
        self.phase = Phase::WaitMsg3;
        let reply = KeyFrame {
            version: f.version,
            info: info::MIC | info::PAIRWISE | self.version(),
            key_len: 0,
            replay: f.replay,
            nonce: self.snonce,
            rsc: [0; 8],
            mic: [0; 16],
            data: self.own_rsn.clone(),
        };
        Ok(Step::Send(self.sign(reply)?))
    }

    fn sign(&self, frame: KeyFrame) -> Result<Vec<u8>, WpaError> {
        let ptk = self.ptk.as_ref().ok_or(WpaError::Unexpected)?;
        Ok(frame.sign_for(self.mgmt, ptk.kck()))
    }

    /// MIC and replay counter of a frame that carries a MIC. The MIC is checked over `bytes`,
    /// the frame as it was received: it covers fields `f` does not keep (the EAPOL-Key IV,
    /// which access points fill in message 3).
    fn check(&self, f: &KeyFrame, bytes: &[u8]) -> Result<&Ptk, WpaError> {
        let ptk = self.ptk.as_ref().ok_or(WpaError::Unexpected)?;
        self.check_with(ptk, f, bytes)?;
        Ok(ptk)
    }

    /// The same with the key `ptk`.
    fn check_with(&self, ptk: &Ptk, f: &KeyFrame, bytes: &[u8]) -> Result<(), WpaError> {
        if self.replay.is_some_and(|r| f.replay <= r) {
            return Err(WpaError::Replay);
        }
        if !received_mic_ok(self.mgmt, ptk.kck(), bytes) {
            return Err(WpaError::BadMic);
        }
        Ok(())
    }

    fn message_3(&mut self, f: &KeyFrame, bytes: &[u8]) -> Result<Step, WpaError> {
        let wanted = info::INSTALL | info::ENCRYPTED | info::SECURE;
        if !f.has(wanted) {
            return Err(WpaError::Unexpected);
        }
        if Some(f.nonce) != self.anonce {
            return Err(WpaError::NonceMismatch);
        }
        let ptk = self.check(f, bytes)?;
        let plain = unwrap(ptk.kek(), &f.data)?;
        let ap_rsn = ie::find_raw(&plain, ie::RSN).ok_or(WpaError::RsnMismatch)?;
        if ap_rsn != self.ap_rsn {
            return Err(WpaError::RsnMismatch);
        }
        let (index, key) = gtk_kde(&plain, self.gtk_len)?;
        let tk = Zeroizing::new(ptk.tk().to_vec());
        let reply = KeyFrame {
            version: f.version,
            info: info::MIC | info::SECURE | info::PAIRWISE | self.version(),
            key_len: 0,
            replay: f.replay,
            nonce: [0; 32],
            rsc: [0; 8],
            mic: [0; 16],
            data: Vec::new(),
        };
        let reply = self.sign(reply)?;
        self.replay = Some(f.replay);
        if self.phase == Phase::Done {
            // Message 4 was lost: answer again, never install again.
            return Ok(Step::Send(reply));
        }
        self.phase = Phase::Done;
        self.gtk = key.clone();
        let igtk = self.new_igtk(&plain);
        Ok(Step::Complete {
            reply,
            tk,
            group: GroupKey {
                index,
                key,
                rsc: f.rsc,
            },
            igtk,
        })
    }

    fn group_1(&mut self, f: &KeyFrame, bytes: &[u8]) -> Result<Step, WpaError> {
        if !f.has(info::ENCRYPTED | info::SECURE) || f.has(info::INSTALL) {
            return Err(WpaError::Unexpected);
        }
        let ptk = self.check(f, bytes)?;
        let plain = unwrap(ptk.kek(), &f.data)?;
        let (index, key) = gtk_kde(&plain, self.gtk_len)?;
        let reply = KeyFrame {
            version: f.version,
            info: info::MIC | info::SECURE | self.version(),
            key_len: 0,
            replay: f.replay,
            nonce: [0; 32],
            rsc: [0; 8],
            mic: [0; 16],
            data: Vec::new(),
        };
        let reply = self.sign(reply)?;
        self.replay = Some(f.replay);
        if key == self.gtk {
            return Ok(Step::Send(reply));
        }
        self.gtk = key.clone();
        let igtk = self.new_igtk(&plain);
        Ok(Step::Rekey {
            reply,
            group: GroupKey {
                index,
                key,
                rsc: f.rsc,
            },
            igtk,
        })
    }
}

/// AES key unwrap (RFC 3394) of the key data.
fn unwrap(kek: &[u8], data: &[u8]) -> Result<Zeroizing<Vec<u8>>, WpaError> {
    if data.len() < 24 || !data.len().is_multiple_of(8) {
        return Err(WpaError::BadKeyData);
    }
    let kek: [u8; 16] = kek.try_into().map_err(|_| WpaError::BadKeyData)?;
    // aes-kw 0.3 wants room for the whole input; the plain text is 8 bytes shorter
    let mut out = Zeroizing::new(vec![0u8; data.len()]);
    let len = KwAes128::new(&kek.into())
        .unwrap_key(data, &mut out)
        .map_err(|_| WpaError::BadKeyData)?
        .len();
    out.truncate(len);
    Ok(out)
}

/// The GTK KDE (00-0F-AC:1) of decrypted key data; the key must be `len` bytes long (the
/// group cipher negotiated: a key of another length is never taken).
fn gtk_kde(plain: &[u8], len: usize) -> Result<(u8, Zeroizing<Vec<u8>>), WpaError> {
    let body = ie::elements(plain)
        .find(|(id, body)| {
            *id == ie::VENDOR && body.len() >= 4 && body[..4] == [0x00, 0x0f, 0xac, 0x01]
        })
        .map(|(_, body)| &body[4..])
        .ok_or(WpaError::BadKeyData)?;
    if body.len() != 2 + len {
        return Err(WpaError::BadKeyData);
    }
    let index = body[0] & 0x03;
    if index == 0 {
        return Err(WpaError::BadKeyData);
    }
    Ok((index, Zeroizing::new(body[2..].to_vec())))
}

/// The IGTK KDE (00-0F-AC:9) of decrypted key data: key id 4 or 5, packet number, 16-byte key
/// (BIP-CMAC-128).
fn igtk_kde(plain: &[u8]) -> Option<GroupKey> {
    let body = ie::elements(plain)
        .find(|(id, body)| {
            *id == ie::VENDOR && body.len() >= 4 && body[..4] == [0x00, 0x0f, 0xac, 0x09]
        })
        .map(|(_, body)| &body[4..])?;
    if body.len() != 8 + GTK_LEN || !matches!(body[0], 4 | 5) || body[1] != 0 {
        return None;
    }
    let mut rsc = [0u8; 8];
    rsc[..6].copy_from_slice(&body[2..8]);
    Some(GroupKey {
        index: body[0],
        key: Zeroizing::new(body[8..].to_vec()),
        rsc,
    })
}
#[cfg(test)]
#[path = "handshake_tests.rs"]
mod tests;
