//! `ids.toml` beside the shipped service files (part of `shipped_services.rs`).

use super::shipped;
use std::fs;
use std::path::Path;

/// `ids.toml`: users (own group of the same id), other groups, members.
pub struct Ids {
    pub users: Vec<(String, u32)>,
    pub groups: Vec<(String, u32)>,
    pub members: Vec<(String, Vec<String>)>,
}

pub fn ids() -> Ids {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../rootfs/etc/ultar/ids.toml");
    let text = fs::read_to_string(&path).unwrap_or_default();
    let table: toml::Table = text.parse().unwrap_or_else(|e| panic!("{path:?}: {e}"));
    let section = |name: &str| {
        table
            .get(name)
            .and_then(|v| v.as_table())
            .cloned()
            .unwrap_or_default()
    };
    let numbers = |name: &str| -> Vec<(String, u32)> {
        section(name)
            .into_iter()
            .map(|(k, v)| {
                (
                    k,
                    v.as_integer()
                        .and_then(|n| u32::try_from(n).ok())
                        .unwrap_or(u32::MAX),
                )
            })
            .collect()
    };
    let members = section("members")
        .into_iter()
        .map(|(k, v)| {
            let names = v.as_array().map(|a| {
                a.iter()
                    .filter_map(|n| n.as_str().map(str::to_owned))
                    .collect()
            });
            (k, names.unwrap_or_default())
        })
        .collect();
    Ids {
        users: numbers("users"),
        groups: numbers("groups"),
        members,
    }
}

#[test]
fn every_id_a_service_names_is_defined_once() {
    let ids = ids();
    let mut all: Vec<u32> = ids
        .users
        .iter()
        .chain(&ids.groups)
        .map(|(_, id)| *id)
        .collect();
    assert!(!all.contains(&u32::MAX), "an id is not a number");
    all.sort_unstable();
    let count = all.len();
    all.dedup();
    assert_eq!(all.len(), count, "an id is used twice in ids.toml");
    let user_ids: Vec<u32> = ids.users.iter().map(|(_, id)| *id).collect();
    for (path, _, spec) in shipped() {
        let c = &spec.confinement;
        if let Some(uid) = c.uid {
            assert!(
                user_ids.contains(&uid),
                "{path:?}: user {uid} not in ids.toml"
            );
        }
        for gid in c.gid.iter().chain(&c.groups) {
            assert!(all.contains(gid), "{path:?}: group {gid} not in ids.toml");
        }
    }
    let names: Vec<&String> = ids
        .users
        .iter()
        .chain(&ids.groups)
        .map(|(n, _)| n)
        .collect();
    for (group, members) in &ids.members {
        assert!(names.contains(&group), "members of unknown group {group}");
        for member in members {
            assert!(
                ids.users.iter().any(|(n, _)| n == member),
                "unknown member {member}"
            );
        }
    }
}
