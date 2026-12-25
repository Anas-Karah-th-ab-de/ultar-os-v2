//! The bus entries of a manifest (`[permissions] bus`, docs/archiv/APP-RULES.md §3): what the app does
//! on the bus. The broker's rules of the system's own apps are made from them
//! (`tools/bus-regeln.py`, OFFEN-PLAN 2.7).
//!
//! | Entry | The app |
//! |---|---|
//! | `service.method`, `service.*` | calls it |
//! | `fd:service.method` | calls it and may hand an open file along |
//! | `hears:topic` | subscribes to it |
//! | `tells:topic` | publishes it |
//! | `offers:service` | offers it |
//!
//! Manifests from before these kinds name everything without a kind; they stay valid.

use crate::manifest::{ManifestError, MAX_TEXT};

/// Most bus entries of a manifest (Settings names every method of its pages).
pub const MAX_ENTRIES: usize = 256;

/// The kinds that are written in front of a name.
const KINDS: [&str; 4] = ["fd", "hears", "tells", "offers"];

/// The kind (empty: a call) and the name of an entry.
fn split(entry: &str) -> (&str, &str) {
    entry.split_once(':').unwrap_or(("", entry))
}

/// Checks the entries of a manifest.
pub fn list(entries: Vec<String>) -> Result<Vec<String>, ManifestError> {
    let ok = |entry: &String| {
        let (kind, name) = split(entry);
        // a star only for every method of one service
        let name = name.strip_suffix(".*").unwrap_or(name);
        let word = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-".contains(&b);
        (kind.is_empty() && !entry.starts_with(':') || KINDS.contains(&kind))
            && !name.is_empty()
            && entry.len() <= MAX_TEXT / 4
            && name.bytes().all(word)
    };
    if entries.len() > MAX_ENTRIES || !entries.iter().all(ok) {
        return Err(ManifestError::Permission);
    }
    Ok(entries)
}

/// Whether the name `old` (`settings.*`, `settings.get`) stands for `new` as well.
fn names(old: &str, new: &str) -> bool {
    match old.strip_suffix('*') {
        Some(start) => new.starts_with(start),
        None => old == new,
    }
}

/// Whether what `old` declares holds `new` already. An entry without a kind once meant any use
/// of its name, so it covers all of them; one with a kind covers that kind (a call that hands a
/// file along covers the call).
fn covers(old: &str, new: &str) -> bool {
    let ((old_kind, old), (kind, new)) = (split(old), split(new));
    let same = old_kind.is_empty() || old_kind == kind || (old_kind == "fd" && kind.is_empty());
    same && names(old, new)
}

/// Whether `new` declares something on the bus that `old` did not.
pub fn more(new: &[String], old: &[String]) -> bool {
    let known = |n: &String| old.iter().any(|o| covers(o, n));
    !new.iter().all(known)
}

/// Whether the entries name the call `service.method`.
pub fn calls(entries: &[String], call: &str) -> bool {
    let named = |e: &String| {
        let (kind, name) = split(e);
        (kind.is_empty() || kind == "fd") && names(name, call)
    };
    entries.iter().any(named)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(entries: &[&str]) -> Vec<String> {
        entries.iter().map(|e| (*e).to_owned()).collect()
    }

    #[test]
    fn entries_have_a_kind_a_name_and_a_bound() {
        let good = of(&[
            "launcher.pick",
            "settings.*",
            "fd:launcher.save_begin",
            "hears:mesh.state",
            "tells:files.picked",
            "offers:doc",
            "doc",
        ]);
        assert_eq!(list(good.clone()), Ok(good));
        let bad = [
            "",
            ":a.b",
            "fd:",
            "owns:a",
            "A.b",
            "a b",
            "hears:a:b",
            "a.b\n",
            "*",
            "a*",
            "*.b",
        ];
        for bad in bad {
            assert_eq!(list(of(&[bad])), Err(ManifestError::Permission), "{bad:?}");
        }
        let long = "a".repeat(65);
        assert!(list(of(&[&long])).is_err());
        assert!(list(vec!["a.b".to_owned(); MAX_ENTRIES]).is_ok());
        assert!(list(vec!["a.b".to_owned(); MAX_ENTRIES + 1]).is_err());
    }

    #[test]
    fn an_update_asks_for_more_only_when_it_is_more() {
        let wide = |new: &[&str], old: &[&str]| more(&of(new), &of(old));
        // the same, said more exactly than before
        assert!(!wide(
            &["settings.get", "hears:settings.changed"],
            &["settings.*"]
        ));
        assert!(!wide(
            &["offers:doc", "fd:launcher.pick"],
            &["doc", "launcher.pick"]
        ));
        assert!(!wide(&[], &["a.b"]));
        assert!(!wide(&["a.b"], &["fd:a.b"]));
        // more
        assert!(wide(&["settings.*"], &["settings.get"]));
        assert!(wide(&["a.b", "a.c"], &["a.b"]));
        assert!(wide(&["fd:a.b"], &["hears:a.b"]));
        assert!(wide(&["tells:a.b"], &["hears:a.b"]));
        assert!(wide(&["ab.c"], &["a.*"]));
    }

    #[test]
    fn a_topic_is_no_call() {
        let entries = of(&["hears:launcher.pick", "fd:launcher.save_begin", "volumes.*"]);
        assert!(!calls(&entries, "launcher.pick"));
        assert!(calls(&entries, "launcher.save_begin"));
        assert!(calls(&entries, "volumes.eject"));
        assert!(!calls(&of(&["doc"]), "launcher.pick"));
    }
}
