//! The base apps' own manifests (`apps/*/ultar-app.toml`) are ones the launcher accepts, with
//! the `arch` and `exec` the release adds (tools/release/build-apps.sh). (Files still carries
//! the shell id `org.ultar.files`; its image manifest is written by tools/vm/make-vmware.sh.)

use ultar_launcher::manifest::Manifest;

#[test]
fn base_app_manifests_parse() {
    let apps = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../apps");
    for app in [
        "ultar-settings",
        "ultar-store",
        "ultar-editor",
        "ultar-sheet",
        "ultar-doc",
        "ultar-pdf",
        "ultar-terminal",
        "ultar-remote",
        "ultar-camera",
        "ultar-images",
        "ultar-media",
        "ultar-disks",
        "ultar-tasks",
        "ultar-backup",
        "ultar-calendar",
        "ultar-manual",
        "ultar-web",
    ] {
        let file = apps.join(app).join("ultar-app.toml");
        let text = std::fs::read_to_string(&file).unwrap();
        let first = text.find("\n[").map_or(text.len(), |i| i + 1);
        let with = format!(
            "{}arch = \"x86_64\"\nexec = \"/usr/bin/app\"\n\n{}",
            &text[..first],
            &text[first..]
        );
        if let Err(e) = Manifest::parse(with.as_bytes()) {
            panic!("{}: {e:?}", file.display());
        }
    }
}

/// Ultar Office (external/ibis-office/host): its manifest declares the helper's door as the
/// app's `[service]` – a program of the package that the launcher never restarts and never starts
/// with the session (`start = "on-call"`: it leaves when nobody needs it and is started on
/// request) – and the bus for it.
#[test]
fn the_office_suite_declares_its_service_for_the_helper() {
    use ultar_launcher::manifest::Restart;
    use ultar_launcher::perm::Permission;
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../external/ibis-office/host/ultar-app.toml");
    let text = std::fs::read_to_string(&file).unwrap();
    let first = text.find("\n[").map_or(text.len(), |i| i + 1);
    let with = format!(
        "{}arch = \"x86_64\"\nexec = \"/app/ultar-office-suite\"\n\n{}",
        &text[..first],
        &text[first..]
    );
    let manifest = Manifest::parse(with.as_bytes()).unwrap();
    assert_eq!(manifest.id.as_str(), "office-suite");
    let (program, restart, on_call) = manifest.service.unwrap();
    // started only when the helper asks for it, never with the session (OFFEN-PLAN 5.9)
    assert!(on_call);
    assert_eq!(program.exec, "/app/ultar-office-agent");
    assert!(program.args.is_empty());
    assert_eq!(restart, Restart::Never);
    assert!(manifest.declared.has(Permission::Background));
    // the helper's door, the system's own choice of a file for its file window (9.2d), the
    // document it shows for "continue on another device" (6.4), and what the drives are called
    let shown = ["fd:launcher.file_offer", "mesh.set_activity"];
    assert_eq!(manifest.bus[..2], ["offers:office", "launcher.pick"]);
    assert_eq!(manifest.bus[2..4], shown);
    assert_eq!(manifest.bus[4..], ["hears:volumes.state"]);
    assert!(!manifest.network_allowed);
    assert_eq!(manifest.kernel_rights, 0);
}

/// What a bus entry of a manifest means in the policy (docs/archiv/APP-RULES.md §3).
fn meaning(entry: &str) -> Vec<(&'static str, String)> {
    let (kind, name) = entry.split_once(':').unwrap_or(("", entry));
    let keys: &[&'static str] = match kind {
        "" => &["call"],
        "fd" => &["call", "pass_fd"],
        "hears" => &["subscribe"],
        "tells" => &["publish"],
        "offers" => &["register"],
        other => panic!("{entry}: unknown kind {other}"),
    };
    keys.iter().map(|k| (*k, name.to_owned())).collect()
}

type Rights = std::collections::BTreeSet<(&'static str, String)>;

/// All the rules of `identity` in the policy together.
fn rights_in(policy: &toml::Value, identity: &str) -> Rights {
    let rules = policy["rule"].as_array().unwrap().iter();
    let mine = rules.filter(|r| r["identity"].as_str() == Some(identity));
    let mut rights = Rights::new();
    for rule in mine {
        for key in ["call", "pass_fd", "subscribe", "publish", "register"] {
            let list = rule.get(key).and_then(toml::Value::as_array);
            let names = list.into_iter().flatten().filter_map(toml::Value::as_str);
            rights.extend(names.map(|n| (key, n.to_owned())));
        }
    }
    rights
}

/// What an app does on the bus stands in one place, its signed manifest; the broker's rules are
/// made from it (`tools/bus-regeln.py`, OFFEN-PLAN 2.7). This reads both itself: an app has
/// exactly what it declares, and nobody wrote a rule for it by hand. (Until 23.12.2026 the
/// editor, the PDF reader, the document app and the media player declared nothing: their cells
/// had no bus socket, so "Open", "Save as", printing, signing and "Add a subtitle file" did
/// nothing on the device, although the policy allowed them.)
#[test]
fn an_app_may_do_on_the_bus_exactly_what_its_manifest_declares() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let policy = std::fs::read_to_string(root.join("rootfs/etc/ultar/bus-policy.toml")).unwrap();
    let by_hand = policy.split("# >>> Rules of the apps").next().unwrap();
    let policy: toml::Value = toml::from_str(&policy).unwrap();
    let everyone = rights_in(&policy, "app.*");
    let apps = std::fs::read_dir(root.join("apps")).unwrap();
    let apps = apps.map(|e| e.unwrap().path().join("ultar-app.toml"));
    let office = root.join("external/ibis-office/host/ultar-app.toml");
    let mut seen = 0;
    for file in apps.chain([office]).filter(|f| f.is_file()) {
        let text = std::fs::read_to_string(&file).unwrap();
        let manifest: toml::Value = toml::from_str(&text).unwrap();
        let identity = format!("app.{}", manifest["id"].as_str().unwrap());
        let entries = manifest["permissions"].get("bus");
        let entries = entries
            .and_then(toml::Value::as_array)
            .into_iter()
            .flatten();
        let entries = entries.map(|e| e.as_str().unwrap().to_owned()).collect();
        let entries = ultar_launcher::busnames::list(entries).unwrap();
        let declared: Rights = entries.iter().flat_map(|e| meaning(e)).collect();
        let declared: Rights = declared.difference(&everyone).cloned().collect();
        let given: Rights = rights_in(&policy, &identity);
        let given: Rights = given.difference(&everyone).cloned().collect();
        assert_eq!(given, declared, "{identity}: python3 tools/bus-regeln.py");
        let quoted = format!("\"{identity}\"");
        assert!(!by_hand.contains(&quoted), "{identity}: a rule by hand");
        seen += given.len();
    }
    assert!(seen > 200, "only {seen} rights: policy or manifests moved");
}
