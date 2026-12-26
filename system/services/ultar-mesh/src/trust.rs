//! Which devices this device trusts, and how two devices come to trust each other.
//!
//! Pairing: one device shows six digits, the person types them on the other. Both run a
//! password-authenticated key exchange (SPAKE2) over the digits, bound to the two static
//! keys of the encrypted channel. A listener learns nothing about the digits, a device in
//! the middle gets one guess per attempt, and the device that shows the code allows
//! [`MAX_TRIES`] attempts within [`CODE_SECONDS`].
//!
//! A paired device that proved a device key ([`crate::binding`]) has that key kept beside
//! the paired devices (`<file>.bound`; the file of the paired devices keeps its layout, so
//! an older version still reads it). From then on it is accepted only with that key.
//!
//! Which pairings ended is written down too (`<file>.ended`) until the launcher ended what was
//! shared with those devices ([`crate::parting`]).

use crate::binding::{Binding, DeviceKey};
use hmac::{Hmac, KeyInit, Mac};
use rand::Rng;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use spake2::{Ed25519Group, Identity, Password, Spake2};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use ultar_bus::messages::mesh::{RefusalReason, Right};

/// How long a shown code is valid.
pub const CODE_SECONDS: u32 = 300;
/// Attempts a shown code allows.
pub const MAX_TRIES: u8 = 5;
/// What a freshly paired device may do: offer activities and files (always asked here).
/// Sharing the clipboard, seeing, controlling, sound and computing are granted by hand
/// (Settings > Mesh): the clipboard holds what the person copied, so it is off by default.
pub const DEFAULT_RIGHTS: [Right; 2] = [Right::Handoff, Right::Files];

/// A device this device trusts.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Paired {
    /// Its static public key.
    pub key: Vec<u8>,
    /// Its name when it was last seen (data).
    pub name: String,
    /// Its kind as a word.
    pub kind: String,
    /// What it may do here.
    pub rights: Vec<Right>,
}

/// The paired devices, kept in one file, and the device keys kept for them.
#[derive(Debug, Default)]
pub struct Trust {
    peers: BTreeMap<String, Paired>,
    /// Device key kept per paired device. An entry that is not a device key (the file was
    /// damaged) matches nothing: that device is refused until it is paired anew.
    bound: BTreeMap<String, Vec<u8>>,
    file: Option<PathBuf>,
    /// The binding this device presents.
    pub(crate) own: Option<Binding>,
    /// Paired devices that signed a channel once: from then on each of their channels must be
    /// signed (`<file>.fresh`).
    fresh: BTreeSet<String>,
    /// Devices whose pairing ended, or was made anew, and the launcher has not heard of it yet;
    /// how often that happened.
    ended: BTreeSet<String>,
    partings: u64,
    /// The time as last set (Unix seconds, `Node::set_time`); bindings are checked by it.
    pub(crate) wall: u64,
    /// Why paired devices were refused, with the end their binding named (kept after the
    /// link ended, so the reason stays shown; [`crate::refusal`]). Not on disk.
    pub(crate) refused: BTreeMap<String, (RefusalReason, u64)>,
}

/// What is kept beside the paired devices in a file of its own.
fn beside(file: &Path, what: &str) -> PathBuf {
    let mut name = file.as_os_str().to_owned();
    name.push(what);
    PathBuf::from(name)
}

fn fresh_file(file: &Path) -> PathBuf {
    beside(file, ".fresh")
}

fn bound_file(file: &Path) -> PathBuf {
    beside(file, ".bound")
}

fn ended_file(file: &Path) -> PathBuf {
    beside(file, ".ended")
}

impl Trust {
    /// The devices in `file` (none when it does not exist or cannot be read).
    pub fn open(file: &Path) -> Self {
        use ultar_svckit::store::{load, StoreError};
        let peers: BTreeMap<String, Paired> = load(file).unwrap_or_default();
        let peers_ids: BTreeSet<String> = peers.keys().cloned().collect();
        let bound = match load(&bound_file(file)) {
            Ok(bound) => bound,
            Err(StoreError::Missing) => BTreeMap::new(),
            // Which device keys were kept is not known any more: in doubt none passes.
            Err(_) => peers.keys().map(|id| (id.clone(), Vec::new())).collect(),
        };
        Self {
            peers,
            bound,
            file: Some(file.to_owned()),
            own: None,
            fresh: match load(&fresh_file(file)) {
                Ok(fresh) => fresh,
                Err(StoreError::Missing) => BTreeSet::new(),
                // Which devices sign their channels is not known any more: in doubt all must.
                Err(_) => peers_ids,
            },
            ended: load(&ended_file(file)).unwrap_or_default(),
            partings: 0,
            wall: 0,
            refused: BTreeMap::new(),
        }
    }

    /// Trust that is not kept (tests).
    pub fn in_memory() -> Self {
        Self::default()
    }

    fn save(&self) -> bool {
        match &self.file {
            Some(file) => ultar_svckit::store::save(file, &self.peers).is_ok(),
            None => true,
        }
    }

    fn save_bound(&self) -> bool {
        match &self.file {
            Some(file) => ultar_svckit::store::save(&bound_file(file), &self.bound).is_ok(),
            None => true,
        }
    }

    /// The pairing with `id` is over, or begins anew: nothing shared with it until now counts.
    /// Written down first, so that no end of this service in between loses it.
    pub(crate) fn over(&mut self, id: &str) {
        self.partings += 1;
        if self.ended.insert(id.to_owned()) {
            self.save_ended();
        }
    }

    /// The devices the launcher has to hear of ([`Trust::over`]), and the count of partings that
    /// goes with [`Trust::told`].
    pub(crate) fn ended(&self) -> (&BTreeSet<String>, u64) {
        (&self.ended, self.partings)
    }

    /// The launcher ended what was shared with them. Another pairing ended meanwhile (`partings`
    /// is an older count): it hears the whole list again.
    pub(crate) fn told(&mut self, partings: u64) {
        if partings == self.partings {
            self.ended.clear();
            self.save_ended();
        }
    }

    fn save_ended(&self) {
        if let Some(file) = &self.file {
            // (not written: the launcher still hears it from memory, unless this service ends)
            let _ = ultar_svckit::store::save(&ended_file(file), &self.ended);
        }
    }

    /// `true` when every channel of `id` must be signed by its device key.
    pub fn wants_fresh(&self, id: &str) -> bool {
        self.fresh.contains(id)
    }

    /// From now on every channel of the paired device `id` must be signed (it showed it does).
    pub fn want_fresh(&mut self, id: &str) {
        if self.peers.contains_key(id) && self.fresh.insert(id.to_owned()) {
            if let Some(file) = &self.file {
                if ultar_svckit::store::save(&fresh_file(file), &self.fresh).is_err() {
                    // not kept on disk: not kept at all, so memory and file say the same
                    self.fresh.remove(id);
                }
            }
        }
    }

    /// `true` when a device key is kept for `id`.
    pub fn pinned(&self, id: &str) -> bool {
        self.bound.contains_key(id)
    }

    /// `true` when `id` is paired with `key` and, where a device key is kept for it,
    /// proved exactly that key on this link (`proven`).
    pub fn accepts(&self, id: &str, key: &[u8], proven: Option<&DeviceKey>) -> bool {
        self.knows(id, key)
            && match self.bound.get(id) {
                None => true,
                Some(kept) => proven.is_some_and(|p| kept.as_slice() == p.as_slice()),
            }
    }

    /// Keeps `device` as the device key of the paired device `id`. A key that is kept
    /// already stays; `true` when `device` is the kept key afterwards.
    pub fn pin(&mut self, id: &str, device: &DeviceKey) -> bool {
        if !self.peers.contains_key(id) {
            return false;
        }
        if let Some(kept) = self.bound.get(id) {
            return kept.as_slice() == device.as_slice();
        }
        self.bound.insert(id.to_owned(), device.to_vec());
        if self.save_bound() {
            return true;
        }
        // Not kept on disk: not kept at all, so memory and file say the same.
        self.bound.remove(id);
        false
    }

    /// The paired device `id`.
    pub fn get(&self, id: &str) -> Option<&Paired> {
        self.peers.get(id)
    }

    /// All paired devices by id.
    pub fn all(&self) -> impl Iterator<Item = (&String, &Paired)> {
        self.peers.iter()
    }

    /// `true` when `id` is paired and presents exactly the key it was paired with.
    pub fn knows(&self, id: &str, key: &[u8]) -> bool {
        self.peers.get(id).is_some_and(|p| p.key == key)
    }

    /// `true` when the paired device `id` has `right`.
    pub fn allows(&self, id: &str, right: Right) -> bool {
        self.peers
            .get(id)
            .is_some_and(|p| p.rights.contains(&right))
    }

    /// Pairs `id` with the default rights. A device key kept for an earlier pairing of
    /// `id` is forgotten ([`Trust::pin`] keeps the one of this pairing).
    pub fn add(&mut self, id: &str, key: &[u8], name: &str, kind: &str) -> bool {
        if self.peers.contains_key(id) {
            self.over(id);
        }
        self.refused.remove(id);
        if self.bound.remove(id).is_some() && !self.save_bound() {
            return false;
        }
        self.peers.insert(
            id.to_owned(),
            Paired {
                key: key.to_owned(),
                name: name.to_owned(),
                kind: kind.to_owned(),
                rights: DEFAULT_RIGHTS.to_vec(),
            },
        );
        self.save()
    }

    /// Forgets `id`; `false` when it was not paired.
    pub fn remove(&mut self, id: &str) -> bool {
        if self.peers.contains_key(id) {
            self.over(id);
        }
        self.refused.remove(id);
        let was = self.peers.remove(id).is_some() && self.save();
        if self.bound.remove(id).is_some() {
            let _ = self.save_bound();
        }
        if self.fresh.remove(id) {
            if let Some(file) = &self.file {
                let _ = ultar_svckit::store::save(&fresh_file(file), &self.fresh);
            }
        }
        was
    }

    /// Sets what `id` may do; `false` when it is not paired.
    pub fn set_rights(&mut self, id: &str, rights: &[Right]) -> bool {
        let Some(peer) = self.peers.get_mut(id) else {
            return false;
        };
        let mut rights = rights.to_vec();
        rights.sort_unstable();
        rights.dedup();
        peer.rights = rights;
        self.save()
    }

    /// Remembers the name and kind a paired device presents now.
    pub fn seen(&mut self, id: &str, name: &str, kind: &str) {
        if let Some(peer) = self.peers.get_mut(id) {
            if peer.name != name || peer.kind != kind {
                peer.name = name.to_owned();
                peer.kind = kind.to_owned();
                let _ = self.save();
            }
        }
    }
}

/// A code this device shows.
#[derive(Debug)]
pub struct Shown {
    code: String,
    until: Instant,
    tries: u8,
}

impl Shown {
    /// A fresh six-digit code, valid from `now`.
    pub fn new(now: Instant) -> Self {
        let number: u32 = rand::thread_rng().gen_range(0..1_000_000);
        Self {
            code: format!("{number:06}"),
            until: now + Duration::from_secs(u64::from(CODE_SECONDS)),
            tries: MAX_TRIES,
        }
    }

    /// The digits.
    pub fn code(&self) -> &str {
        &self.code
    }

    /// `true` while the code can still be used.
    pub fn valid(&self, now: Instant) -> bool {
        self.tries > 0 && now < self.until
    }

    /// Uses up one attempt; the digits when the code was still valid.
    pub fn attempt(&mut self, now: Instant) -> Option<&str> {
        if !self.valid(now) {
            return None;
        }
        self.tries -= 1;
        Some(&self.code)
    }
}

fn exchange(
    code: &str,
    joiner_key: &[u8],
    shower_key: &[u8],
    joiner: bool,
) -> (Spake2<Ed25519Group>, Vec<u8>) {
    let password = Password::new(code.as_bytes());
    let (a, b) = (Identity::new(joiner_key), Identity::new(shower_key));
    if joiner {
        Spake2::<Ed25519Group>::start_a(&password, &a, &b)
    } else {
        Spake2::<Ed25519Group>::start_b(&password, &a, &b)
    }
}

fn proof(key: &[u8], side: &[u8]) -> Option<Vec<u8>> {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).ok()?;
    mac.update(b"ultar-mesh-pair-v1");
    mac.update(side);
    Some(mac.finalize().into_bytes().to_vec())
}

fn proven(key: &[u8], side: &[u8], given: &[u8]) -> bool {
    let Ok(mut mac) = Hmac::<Sha256>::new_from_slice(key) else {
        return false;
    };
    mac.update(b"ultar-mesh-pair-v1");
    mac.update(side);
    mac.verify_slice(given).is_ok()
}

/// The device that typed the code, between step 1 and step 2.
pub struct Joiner(Spake2<Ed25519Group>);

impl Joiner {
    /// Step 1: the exchange and its first message.
    pub fn start(code: &str, my_key: &[u8], their_key: &[u8]) -> (Self, Vec<u8>) {
        let (state, msg) = exchange(code, my_key, their_key, true);
        (Self(state), msg)
    }

    /// Step 2 arrived: the proof to send back when the other device knew the code.
    pub fn finish(self, msg: &[u8], their_proof: &[u8]) -> Option<Vec<u8>> {
        let key = self.0.finish(msg).ok()?;
        if !proven(&key, b"shower", their_proof) {
            return None;
        }
        proof(&key, b"joiner")
    }
}

/// The device that shows the code, between step 2 and step 3.
pub struct Shower(Vec<u8>);

impl Shower {
    /// Step 1 arrived: the answer `(message, proof)` and what to expect in step 3.
    pub fn answer(
        code: &str,
        my_key: &[u8],
        their_key: &[u8],
        msg: &[u8],
    ) -> Option<(Self, Vec<u8>, Vec<u8>)> {
        let (state, reply) = exchange(code, their_key, my_key, false);
        let key = state.finish(msg).ok()?;
        let mine = proof(&key, b"shower")?;
        Some((Self(key), reply, mine))
    }

    /// Step 3 arrived: `true` when the other device typed the right code.
    pub fn confirmed(&self, their_proof: &[u8]) -> bool {
        proven(&self.0, b"joiner", their_proof)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair(shown: &str, typed: &str, joiner_sees: &[u8]) -> bool {
        let (jk, sk) = ([1u8; 32], [2u8; 32]);
        let (joiner, m1) = Joiner::start(typed, &jk, joiner_sees);
        let Some((shower, m2, p2)) = Shower::answer(shown, &sk, &jk, &m1) else {
            return false;
        };
        match joiner.finish(&m2, &p2) {
            Some(p3) => shower.confirmed(&p3),
            None => false,
        }
    }

    #[test]
    fn the_right_code_pairs_and_a_wrong_one_does_not() {
        assert!(pair("123456", "123456", &[2u8; 32]));
        assert!(!pair("123456", "123457", &[2u8; 32]));
    }

    #[test]
    fn a_device_in_the_middle_fails_even_with_the_right_code() {
        // The joiner's channel ends at another key than the one that shows the code.
        assert!(!pair("123456", "123456", &[9u8; 32]));
    }

    #[test]
    fn a_code_allows_five_attempts_and_expires() {
        let now = Instant::now();
        let mut shown = Shown::new(now);
        assert_eq!(shown.code().len(), 6);
        for _ in 0..MAX_TRIES {
            assert!(shown.attempt(now).is_some());
        }
        assert!(shown.attempt(now).is_none());
        let mut late = Shown::new(now);
        let after = now + Duration::from_secs(u64::from(CODE_SECONDS) + 1);
        assert!(late.attempt(after).is_none());
    }

    #[test]
    fn trust_is_kept_and_bound_to_the_key() {
        let dir = std::env::temp_dir().join(format!("mesh-trust-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("peers");
        let mut trust = Trust::open(&file);
        assert!(trust.add("abc", &[7; 32], "Phone", "phone"));
        assert!(trust.set_rights("abc", &[Right::View, Right::View, Right::Handoff]));
        let again = Trust::open(&file);
        assert!(again.knows("abc", &[7; 32]));
        assert!(!again.knows("abc", &[8; 32]));
        assert!(again.allows("abc", Right::View) && !again.allows("abc", Right::Control));
        assert_eq!(again.get("abc").unwrap().rights.len(), 2);
        let mut again = again;
        assert!(again.remove("abc") && !again.remove("abc"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn an_ended_pairing_stays_written_down_until_the_launcher_heard_of_it() {
        let dir = std::env::temp_dir().join(format!("mesh-ended-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("peers");
        let mut trust = Trust::open(&file);
        assert!(trust.add("abc", &[7; 32], "Phone", "phone") && !trust.remove("xyz"));
        assert!(trust.ended().0.is_empty(), "a first pairing ends nothing");
        assert!(trust.remove("abc"));
        // the service starts again before the launcher was reached
        let mut again = Trust::open(&file);
        let (ended, heard) = again.ended();
        assert!(ended.contains("abc"));
        // while it hears that, another device is paired anew
        assert!(again.add("def", &[8; 32], "Desk", "desktop"));
        assert!(again.add("def", &[8; 32], "Desk", "desktop"));
        again.told(heard);
        assert!(
            again.ended().0.contains("def"),
            "it did not hear of this one"
        );
        let heard = again.ended().1;
        again.told(heard);
        assert!(again.ended().0.is_empty() && Trust::open(&file).ended().0.is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_kept_device_key_is_required_and_survives_a_restart() {
        let dir = std::env::temp_dir().join(format!("mesh-bound-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("peers");
        let (d1, d2) = ([1u8; 32], [2u8; 32]);
        let mut trust = Trust::open(&file);
        assert!(!trust.pin("abc", &d1), "not paired");
        assert!(trust.add("abc", &[7; 32], "Phone", "phone"));
        assert!(trust.accepts("abc", &[7; 32], None) && !trust.pinned("abc"));
        assert!(trust.pin("abc", &d1) && trust.pin("abc", &d1));
        assert!(!trust.pin("abc", &d2), "a kept key is not replaced");
        let again = Trust::open(&file);
        assert!(again.knows("abc", &[7; 32]) && again.pinned("abc"));
        assert!(again.accepts("abc", &[7; 32], Some(&d1)));
        assert!(!again.accepts("abc", &[7; 32], Some(&d2)));
        assert!(!again.accepts("abc", &[7; 32], None));
        assert!(!again.accepts("abc", &[8; 32], Some(&d1)));
        // pairing anew forgets the kept key; unpairing too
        let mut again = again;
        assert!(again.add("abc", &[7; 32], "Phone", "phone") && !again.pinned("abc"));
        assert!(again.pin("abc", &d2) && again.remove("abc"));
        assert!(!Trust::open(&file).pinned("abc"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_damaged_file_of_kept_keys_refuses_instead_of_forgetting() {
        let dir = std::env::temp_dir().join(format!("mesh-bound-bad-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("peers");
        let mut trust = Trust::open(&file);
        assert!(trust.add("abc", &[7; 32], "Phone", "phone") && trust.pin("abc", &[1; 32]));
        std::fs::write(bound_file(&file), b"not a state file").unwrap();
        let mut again = Trust::open(&file);
        assert!(again.knows("abc", &[7; 32]) && again.pinned("abc"));
        assert!(!again.accepts("abc", &[7; 32], Some(&[1; 32])));
        // pairing anew is the way back
        assert!(again.add("abc", &[7; 32], "Phone", "phone"));
        assert!(again.accepts("abc", &[7; 32], None));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
