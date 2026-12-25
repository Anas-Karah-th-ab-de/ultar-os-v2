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
    // the helper's door, and the system's own choice of a file for its file window (9.2d)
    assert_eq!(manifest.bus, ["office", "launcher.pick"]);
    assert!(!manifest.network_allowed);
    assert_eq!(manifest.kernel_rights, 0);
}

/// Whether a declared entry (`launcher.pick`, `settings.*`) names `call`.
fn names(declared: &str, call: &str) -> bool {
    match declared.strip_suffix('*') {
        Some(start) => call.starts_with(start),
        None => declared == call,
    }
}

/// An app reaches the bus only when its signed manifest declares it, and may call only what the
/// shipped policy says. Both are written by hand: every call the policy gives a system app is
/// declared in its manifest. (Until 23.12.2026 the editor, the PDF reader, the document app and
/// the media player declared nothing: their cells had no bus socket, so "Open", "Save as",
/// printing, signing and "Add a subtitle file" did nothing on the device, although the policy
/// allowed them.)
#[test]
fn what_the_policy_gives_an_app_its_manifest_declares() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let policy = std::fs::read_to_string(root.join("rootfs/etc/ultar/bus-policy.toml")).unwrap();
    let policy: toml::Value = toml::from_str(&policy).unwrap();
    let strings = |table: &toml::Value, key: &str| -> Vec<String> {
        let list = table.get(key).and_then(toml::Value::as_array);
        let words = list.into_iter().flatten().filter_map(toml::Value::as_str);
        words.map(str::to_owned).collect()
    };
    let mut missing = Vec::new();
    let mut seen = 0;
    for entry in std::fs::read_dir(root.join("apps")).unwrap() {
        let file = entry.unwrap().path().join("ultar-app.toml");
        let Ok(text) = std::fs::read_to_string(&file) else {
            continue;
        };
        let manifest: toml::Value = toml::from_str(&text).unwrap();
        let identity = format!("app.{}", manifest["id"].as_str().unwrap());
        let declared = strings(&manifest["permissions"], "bus");
        for rule in policy["rule"].as_array().unwrap() {
            if rule["identity"].as_str() != Some(&identity) {
                continue;
            }
            for call in strings(rule, "call") {
                seen += 1;
                if !declared.iter().any(|d| names(d, &call)) {
                    missing.push(format!("{identity}: {call}"));
                }
            }
        }
    }
    assert!(
        seen > 100,
        "only {seen} calls found: policy or manifests moved"
    );
    assert!(
        missing.is_empty(),
        "in bus-policy.toml, not in the manifest: {missing:#?}"
    );
}
