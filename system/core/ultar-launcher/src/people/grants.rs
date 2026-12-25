//! The rights a person gave the apps. The launcher's state (`crate::store`) holds what is in
//! effect: the rights given by the person in front. While somebody else is in front they lie in
//! the person's own folder (`grants`, one line per app: `app <id> <version> <rights>`).
//!
//! A person who was never here, and an app installed since, start with what an installation
//! gives ([`crate::profile::Profile::initial_grants`]) – never with what somebody else allowed.
//! For an app updated meanwhile the rule of an update holds ([`crate::install::granted_after`]).

use crate::appid::AppId;
use crate::atomic;
use crate::install::granted_after;
use crate::launcher::manifest_of;
use crate::perm::PermissionSet;
use crate::store::{Entry, StateError, Store};
use std::collections::BTreeMap;
use std::path::Path;

const MAGIC: &str = "ultar-grants 1";
/// Name of the file in a person's own folder.
pub const FILE: &str = "grants";
/// Largest file read.
const MAX_BYTES: u64 = 1 << 20;

/// What a person gave one app, and the version it had then.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Kept {
    version: String,
    granted: PermissionSet,
}

type All = BTreeMap<AppId, Kept>;

fn render(all: &All) -> String {
    let mut text = format!("{MAGIC}\n");
    for (id, kept) in all {
        let names = kept.granted.names();
        let names = if names.is_empty() { "-" } else { &names };
        text.push_str(&format!("app {id} {} {names}\n", kept.version));
    }
    text
}

/// The lines that can be read; a file that is none, or a damaged line, gives nothing (the app
/// then has what an installation gives).
fn parse(text: &str) -> All {
    let Some(rest) = text.strip_prefix(MAGIC) else {
        return All::new();
    };
    let line = |line: &str| {
        let mut words = line.strip_prefix("app ")?.split(' ');
        let id = AppId::new(words.next()?).ok()?;
        let version = words.next()?.to_owned();
        let names = words.next().filter(|_| words.next().is_none())?;
        let names = if names == "-" { "" } else { names };
        let granted = PermissionSet::parse_names(names)?;
        Some((id, Kept { version, granted }))
    };
    rest.lines().filter_map(line).collect()
}

fn read(home: &Path) -> All {
    let bytes = atomic::read(&home.join(FILE), MAX_BYTES).unwrap_or_default();
    parse(std::str::from_utf8(&bytes).unwrap_or_default())
}

/// Writes down what is in effect now as what the person of `home` gave.
pub fn save(home: &Path, store: &Store) -> std::io::Result<()> {
    let kept = |e: &Entry| Kept {
        version: e.version.clone(),
        granted: e.granted,
    };
    let all: All = (store.state.apps())
        .filter(|(_, e)| e.installed)
        .map(|(id, e)| (id.clone(), kept(e)))
        .collect();
    atomic::write(&home.join(FILE), render(&all).as_bytes(), 0o600)
}

/// Puts what the person of `home` gave into effect (and stores it).
pub fn apply(home: &Path, store: &mut Store) -> Result<(), StateError> {
    let all = read(home);
    let installed: Vec<AppId> = (store.state.apps())
        .filter(|(_, e)| e.installed)
        .map(|(id, _)| id.clone())
        .collect();
    for id in installed {
        let granted = in_effect(store, &id, all.get(&id));
        if let Some(entry) = store.state.get_mut(&id) {
            entry.granted = granted;
        }
    }
    store.save()
}

fn in_effect(store: &Store, id: &AppId, kept: Option<&Kept>) -> PermissionSet {
    // an app whose manifest cannot be read does not start either: no right
    let (Some(entry), Ok(manifest)) = (store.state.get(id), manifest_of(store, id)) else {
        return PermissionSet::EMPTY;
    };
    match kept {
        Some(kept) if kept.version == entry.version => kept.granted.and(manifest.declared),
        kept => {
            let before = kept.map(|k| Entry {
                granted: k.granted,
                ..entry.clone()
            });
            granted_after(&manifest, entry.profile, before)
        }
    }
}

/// The app `id` was removed: what the person of `home` gave it is forgotten.
pub fn forget(home: &Path, id: &AppId) -> std::io::Result<()> {
    let mut all = read(home);
    if all.remove(id).is_none() {
        return Ok(());
    }
    atomic::write(&home.join(FILE), render(&all).as_bytes(), 0o600)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::perm::Permission;

    #[test]
    fn lines_come_back_and_damaged_ones_give_nothing() {
        let id = |text: &str| AppId::new(text).unwrap();
        let kept = |granted: &[Permission]| Kept {
            version: "1.4.0".into(),
            granted: PermissionSet::of(granted),
        };
        let all: All = [
            (id("camera"), kept(&[Permission::Network])),
            (id("acme.game"), kept(&[])),
        ]
        .into();
        assert_eq!(parse(&render(&all)), all);
        let damaged = "ultar-grants 1\napp camera 1.0 network extra\napp camera\nx\n\
                       app acme.game 1.0 unknown\napp ../x 1.0 -\n";
        assert!(parse(damaged).is_empty());
        assert!(parse("app camera 1.0 network\n").is_empty(), "no such file");
    }
}
