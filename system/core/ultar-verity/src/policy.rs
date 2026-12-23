//! The start decision for the running slot's system partition.
//!
//! | Situation | release build | laboratory build (`verity-labor`) |
//! |---|---|---|
//! | no verity area, slot record without root | **refused** | unverified start ("ungeprüft") |
//! | verity area not signed, record without root | **refused** | unverified start |
//! | no area or not signed, but the slot record names a root | refused | refused |
//! | signature, configuration or geometry wrong | refused | refused |
//! | root ≠ the slot record's root | refused | refused |
//! | floor unreadable (both copies damaged) or version below it | refused | refused |
//! | everything right | verified start, every block checked when read | same |
//!
//! A refused start of a trial restarts the machine (the loader then spends the next attempt and
//! falls back); a refused regular start mounts no system and says why on the console.

use crate::area::{Header, HeaderError, HEADER};
use crate::conf::{self, Conf};
use crate::floor::Corrupt;
use crate::sign::{self, SignError};
use crate::tree::{Geometry, BLOCK};

/// Why the start is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// No verity area (release build).
    Missing,
    /// Verity area without signature (release build).
    Unsigned,
    /// The slot record names a root, the image has no signed verity area.
    RecordWithoutVerity,
    /// Header damaged.
    Header(HeaderError),
    /// Signature refused.
    Sign(SignError),
    /// `verity.conf` unusable.
    Conf,
    /// Sizes and offsets do not fit the partition or the file system.
    Geometry,
    /// The signed root is not the one the updater recorded for the slot.
    RecordMismatch,
    /// The rollback floor cannot be read.
    Floor,
    /// The signed version is older than the floor.
    Rollback {
        /// version of the image
        signed: u64,
        /// floor
        floor: u64,
    },
}

impl Refusal {
    /// Short German text for the log and `/proc/ultar/verity`.
    pub fn text(&self) -> &'static str {
        match self {
            Self::Missing => "kein Verity-Bereich (Release-Kern verlangt ihn)",
            Self::Unsigned => "verity.conf nicht signiert (Release-Kern verlangt die Signatur)",
            Self::RecordWithoutVerity => {
                "Slot-Datensatz nennt eine Wurzel, das Abbild hat keinen signierten Verity-Bereich"
            }
            Self::Header(_) => "Verity-Kopf beschaedigt",
            Self::Sign(SignError::UnknownKey) => "verity.sig von einem unbekannten Signierer",
            Self::Sign(SignError::BadSignature) => "Signatur verity.sig passt nicht",
            Self::Sign(SignError::ConfChanged) => "verity.conf ist nicht die signierte Fassung",
            Self::Sign(SignError::NoTrustedKeys) => "kein Signierer eingebaut",
            Self::Sign(SignError::Malformed) => "verity.sig defekt",
            Self::Sign(SignError::Cert(e)) => e.text(),
            Self::Conf => "verity.conf unbrauchbar",
            Self::Geometry => "Groessen in verity.conf passen nicht zur Partition",
            Self::RecordMismatch => "Wurzel passt nicht zum Slot-Datensatz",
            Self::Floor => "Zaehler gegen aeltere Fassungen unlesbar",
            Self::Rollback { .. } => "Fassung aelter als die zuletzt bestaetigte",
        }
    }
}

/// The decision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    /// Mount through the verifier with this configuration.
    Verified(Conf),
    /// Laboratory build: mount without checks (reason for the log).
    Unverified(&'static str),
    /// Do not mount.
    Refused(Refusal),
}

/// What the kernel knows at start.
pub struct Facts<'a> {
    /// Laboratory build (`verity-labor`).
    pub lab: bool,
    /// End of the ext4 file system ([`crate::area::data_bytes`]); `None`: no ext4 superblock.
    pub data_bytes: Option<u64>,
    /// Size of the partition in bytes.
    pub part_bytes: u64,
    /// The header behind the file system.
    pub header: Result<Option<Header<'a>>, HeaderError>,
    /// Root hash in the slot record (written by the updater from the signed manifest).
    pub record_root: Option<[u8; 32]>,
    /// The updater's rollback floor.
    pub floor: Result<u64, Corrupt>,
    /// Trusted keys ([`sign::trusted_keys`]).
    pub keys: &'a [[u8; 32]],
    /// Roots of the start chain ([`crate::kernsig::Keys::builtin`]): their certificates for the role
    /// `system` count as well.
    pub roots: &'a [[u8; 32]],
}

/// Decides how the system partition is mounted.
pub fn decide(f: &Facts<'_>) -> Decision {
    let header = match f.header {
        Err(e) => return Decision::Refused(Refusal::Header(e)),
        Ok(h) => h,
    };
    let Some(header) = header else {
        return match (f.record_root, f.lab) {
            (Some(_), _) => Decision::Refused(Refusal::RecordWithoutVerity),
            (None, true) => Decision::Unverified("kein Verity-Bereich"),
            (None, false) => Decision::Refused(Refusal::Missing),
        };
    };
    let Some(sig) = header.sig else {
        return match (f.record_root, f.lab) {
            (Some(_), _) => Decision::Refused(Refusal::RecordWithoutVerity),
            (None, true) => Decision::Unverified("verity.conf nicht signiert"),
            (None, false) => Decision::Refused(Refusal::Unsigned),
        };
    };
    if let Err(e) = sign::verify_any(header.conf, sig, f.keys, f.roots) {
        return Decision::Refused(Refusal::Sign(e));
    }
    let Some(c) = conf::parse(header.conf) else {
        return Decision::Refused(Refusal::Conf);
    };
    let geometry_ok = match (f.data_bytes, Geometry::new(c.data_blocks)) {
        (Some(d), Some(g)) => {
            c.data_blocks.checked_mul(BLOCK as u64) == Some(d)
                && d.checked_add(HEADER) == Some(c.hash_offset)
                && c.hash_offset
                    .checked_add(g.tree_bytes())
                    .is_some_and(|end| end <= f.part_bytes)
        }
        _ => false,
    };
    if !geometry_ok {
        return Decision::Refused(Refusal::Geometry);
    }
    if f.record_root.is_some_and(|r| r != c.root) {
        return Decision::Refused(Refusal::RecordMismatch);
    }
    let floor = match f.floor {
        Ok(v) => v,
        Err(Corrupt) => return Decision::Refused(Refusal::Floor),
    };
    if c.rollback_index < floor {
        return Decision::Refused(Refusal::Rollback {
            signed: c.rollback_index,
            floor,
        });
    }
    Decision::Verified(c)
}
