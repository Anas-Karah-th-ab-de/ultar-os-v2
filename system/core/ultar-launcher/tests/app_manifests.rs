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
    assert_eq!(manifest.bus, ["office"]);
    assert!(!manifest.network_allowed);
    assert_eq!(manifest.kernel_rights, 0);
}
