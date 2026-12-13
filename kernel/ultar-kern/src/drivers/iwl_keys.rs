//! Intel Wi-Fi: the group keys of a connection and what they let in. A WPA/WPA2 mixed network
//! is joined by its WPA2 half (pairwise CCMP), but its access point broadcasts with TKIP: the
//! firmware decrypts those frames with the TKIP group key and checks the Michael MIC; here the
//! frame is held to what TKIP may be used for (group-addressed data of the connected access
//! point, never unicast, never sent) and its sequence counter is checked against replays.

use super::iwl_dev::Ap;
use alloc::format;
use alloc::string::String;
use core::sync::atomic::{AtomicU32, Ordering::Relaxed};
use ultar_iwl::cmd::KeyKind;
use ultar_iwl::guard::PnTrack;
use ultar_iwl::rx::{self, Replay};

/// A group key in the card.
pub(super) struct GroupKey {
    /// Key index (1-3).
    pub(super) idx: u8,
    /// A TKIP key: the replay protection of what it decrypts (`None`: a CCMP key).
    pub(super) tkip: Option<Replay>,
    /// A CCMP key: the packet numbers taken with it, per TID (`iwl_ba.rs:rx_fresh`).
    pub(super) ccmp: Option<PnTrack>,
}

impl GroupKey {
    /// A key with index `idx` as `kind` (TKIP: the first frame taken is the one after `rsc`).
    pub(super) fn new(idx: u8, kind: KeyKind, rsc: u64) -> GroupKey {
        let tkip = kind == KeyKind::GroupTkip;
        GroupKey {
            idx,
            tkip: tkip.then(|| Replay::after(rsc)),
            ccmp: (!tkip).then(|| PnTrack::after(rsc)),
        }
    }

    /// What the firmware was told the key is (the removal names the same).
    pub(super) fn kind(&self) -> KeyKind {
        if self.tkip.is_some() {
            KeyKind::GroupTkip
        } else {
            KeyKind::Group
        }
    }
}

/// Broadcast frames taken with a TKIP group key, and those refused: a wrong Michael MIC, a
/// replayed sequence counter, TKIP where it has no place (since boot).
static TKIP_TAKEN: AtomicU32 = AtomicU32::new(0);
static MICHAEL_FAILURES: AtomicU32 = AtomicU32::new(0);
static TKIP_REPLAYS: AtomicU32 = AtomicU32::new(0);
static TKIP_MISUSED: AtomicU32 = AtomicU32::new(0);

/// Whether the received frame `m` goes on. A frame the firmware decrypted with TKIP must be data
/// the connected access point sent to a group address under a TKIP group key in the card, be
/// newer than every frame taken with that key, and carry the right Michael MIC; a frame that
/// fails is dropped and counted, never reported to the access point.
pub(super) fn admit(ap: Option<&mut Ap>, m: &rx::Mpdu<'_>) -> bool {
    let Some(t) = m.tkip else { return m.ok };
    let group_data =
        m.frame_control() & 0x000c == 0x0008 && m.header.get(4).is_some_and(|b| b & 1 != 0);
    let replay = ap
        .filter(|a| group_data && m.header.get(10..16) == Some(&a.bssid[..]))
        .and_then(|a| a.group_keys.iter_mut().find(|k| k.idx == t.key_id))
        .and_then(|k| k.tkip.as_mut());
    let Some(replay) = replay else {
        TKIP_MISUSED.fetch_add(1, Relaxed);
        return false;
    };
    // the order of the standard: a replayed counter first, so that an old frame never counts as
    // a Michael failure; a frame that fails the MIC does not move the counter
    if !replay.fresh(t.tsc) {
        TKIP_REPLAYS.fetch_add(1, Relaxed);
        return false;
    }
    if !m.ok {
        if !t.mic_ok {
            MICHAEL_FAILURES.fetch_add(1, Relaxed);
        }
        return false;
    }
    TKIP_TAKEN.fetch_add(1, Relaxed);
    replay.admit(t.tsc)
}

/// The line of `/sys/kernel/ultar/wlan` about the group cipher of the connection `ap` (empty
/// without group keys).
pub(super) fn text(ap: &Ap) -> String {
    match ap.group_keys.iter().find(|k| k.tkip.is_some()) {
        Some(k) => format!(
            "group cipher tkip key {} frames {} michael failures {} replays {} refused {}\n",
            k.idx,
            TKIP_TAKEN.load(Relaxed),
            MICHAEL_FAILURES.load(Relaxed),
            TKIP_REPLAYS.load(Relaxed),
            TKIP_MISUSED.load(Relaxed)
        ),
        None if ap.group_keys.is_empty() => String::new(),
        None => String::from("group cipher ccmp\n"),
    }
}
