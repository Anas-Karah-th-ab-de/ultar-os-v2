//! The other devices whose versions lie in the same backup. Each device clears away only its own old
//! versions ([`crate::vault::Vault::of`]): those of one that is lost, or that was set up anew, stay
//! until the person removes them.

use crate::vault::Version;
use serde::{Deserialize, Serialize};

/// What one other device has in the backup.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Other {
    /// What it is called in there: random.
    pub device: String,
    /// What the person called it last; empty: not known.
    pub called: String,
    /// Its versions.
    pub ids: Vec<String>,
    /// When the oldest was made (Unix seconds).
    pub from: i64,
    /// When the newest was made.
    pub to: i64,
    /// Bytes in the newest, as the files have them; 0: not known.
    pub bytes: u64,
}

/// The other devices in `versions` (the newest first), without the device `own`. The one that
/// backed up last comes first.
pub fn others(versions: &[Version], own: &str) -> Vec<Other> {
    let mut others: Vec<Other> = Vec::new();
    for v in versions.iter().filter(|v| v.device != own) {
        let known = others.iter().position(|o| o.device == v.device);
        let place = known.unwrap_or(others.len());
        if known.is_none() {
            others.push(Other {
                device: v.device.clone(),
                to: v.time,
                bytes: v.bytes,
                ..Other::default()
            });
        }
        let other = &mut others[place];
        if other.called.is_empty() {
            other.called.clone_from(&v.called);
        }
        other.ids.push(v.id.clone());
        other.from = v.time;
    }
    others
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version(id: &str, device: &str, called: &str, time: i64) -> Version {
        Version {
            id: id.into(),
            device: device.into(),
            called: called.into(),
            time,
            bytes: time as u64,
            ..Version::default()
        }
    }

    #[test]
    fn every_other_device_is_named_once_with_what_it_has() {
        let versions = [
            version("f", "me", "tablet", 600),
            version("e", "b", "", 500),
            version("d", "a", "laptop", 400),
            version("c", "a", "alt", 300),
            version("b", "b", "werkstatt", 200),
            version("a", "me", "", 100),
        ];
        let ids = |ids: &[&str]| ids.iter().map(|id| (*id).to_owned()).collect();
        let b = Other {
            device: "b".into(),
            // (its newest version does not know the name, the one before does)
            called: "werkstatt".into(),
            ids: ids(&["e", "b"]),
            from: 200,
            to: 500,
            bytes: 500,
        };
        let a = Other {
            device: "a".into(),
            called: "laptop".into(),
            ids: ids(&["d", "c"]),
            from: 300,
            to: 400,
            bytes: 400,
        };
        assert_eq!(others(&versions, "me"), [b, a]);
        assert_eq!(others(&versions[..1], "me"), []);
    }
}
