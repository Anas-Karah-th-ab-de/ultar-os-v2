//! The release catalogue shows every permission the apps' manifests declare (OFFEN-PLAN 2.12).
//!
//! The Store refuses and removes a package that declares a permission its signed catalogue
//! entry does not show. So every entry in `tools/release/catalog/` must name at least what the
//! launcher reads from the app's manifest (`[permissions]`: `network` "ask" or "allowed",
//! `background = true`, the `ui` names – `ultar-launcher/src/manifest.rs`, `declared`);
//! otherwise the Store would refuse its own apps.

use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The entry's id and the ids of its `[[app.permissions]]`; `None` for a file without an
/// app entry (header, runtime components). Read as lines: the files hold placeholders
/// (`@SIZE@`) that are no TOML until the release fills them in.
fn entry(text: &str) -> Option<(String, Vec<String>)> {
    let value = |line: &str| {
        line.strip_prefix("id = \"")
            .and_then(|rest| rest.strip_suffix('"'))
            .map(str::to_owned)
    };
    let mut lines = text.lines().map(str::trim);
    lines.find(|l| *l == "[[app]]")?;
    let mut id = None;
    let mut permissions = Vec::new();
    let mut in_permission = false;
    for line in lines {
        if line == "[[app.permissions]]" {
            in_permission = true;
        } else if let Some(v) = value(line) {
            if in_permission {
                permissions.push(v);
                in_permission = false;
            } else if id.is_none() {
                id = Some(v);
            }
        }
    }
    Some((id?, permissions))
}

/// What the launcher reports as declared for the manifest of app `id`, if an app in `apps/`
/// has that id.
fn declared(id: &str) -> Option<Vec<String>> {
    for dir in std::fs::read_dir(root().join("apps")).ok()? {
        let path = dir.ok()?.path().join("ultar-app.toml");
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let manifest: toml::Value = toml::from_str(&text).expect("manifest is TOML");
        if manifest.get("id").and_then(|v| v.as_str()) != Some(id) {
            continue;
        }
        let perms = manifest.get("permissions");
        let field = |name: &str| perms.and_then(|p| p.get(name));
        let mut names = Vec::new();
        if matches!(
            field("network").and_then(|v| v.as_str()),
            Some("ask" | "allowed")
        ) {
            names.push("network".to_string());
        }
        if field("background").and_then(|v| v.as_bool()) == Some(true) {
            names.push("background".to_string());
        }
        if let Some(ui) = field("ui").and_then(|v| v.as_array()) {
            names.extend(ui.iter().filter_map(|v| v.as_str()).map(str::to_owned));
        }
        return Some(names);
    }
    None
}

#[test]
fn every_release_entry_shows_what_its_app_declares() {
    let dir = root().join("tools/release/catalog");
    let mut checked = 0;
    for file in std::fs::read_dir(&dir).unwrap() {
        let path = file.unwrap().path();
        let text = std::fs::read_to_string(&path).unwrap();
        let Some((id, shown)) = entry(&text) else {
            continue;
        };
        let Some(declared) = declared(&id) else {
            continue;
        };
        let missing: Vec<&String> = declared.iter().filter(|d| !shown.contains(d)).collect();
        assert!(
            missing.is_empty(),
            "{}: the manifest of {id} declares {missing:?}, the entry does not show it",
            path.display()
        );
        checked += 1;
    }
    // the release names more than a dozen apps of this repository
    assert!(checked >= 12, "only {checked} entries were compared");
}

#[test]
fn every_permission_an_entry_shows_has_a_name_in_every_language() {
    let dir = root().join("tools/release/catalog");
    for file in std::fs::read_dir(&dir).unwrap() {
        let text = std::fs::read_to_string(file.unwrap().path()).unwrap();
        let Some((id, shown)) = entry(&text) else {
            continue;
        };
        for lang in ultar_i18n::Lang::ALL {
            let tr = ultar_store::i18n::translator(lang).unwrap();
            for perm in &shown {
                let key = format!("store.perm.{perm}");
                assert!(
                    tr.catalog(lang).contains(&key),
                    "{id}: {key} missing in {lang:?}"
                );
            }
        }
    }
}
