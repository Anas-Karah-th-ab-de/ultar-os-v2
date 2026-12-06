use super::*;

fn place(text: &str) -> Option<(String, Vec<String>, String)> {
    Place::parse(text, Path::new("/data/ultar/areas")).map(|p| (p.area, p.folders, p.name))
}

#[test]
fn a_place_is_a_file_below_a_known_area_however_it_is_written() {
    let want = Some((
        "documents".to_owned(),
        vec!["a b".to_owned()],
        "n.txt".to_owned(),
    ));
    assert_eq!(place("files://documents/a%20b/n.txt"), want);
    assert_eq!(place("/areas/documents/a b/n.txt"), want);
    assert_eq!(place("/data/ultar/areas/documents/a b/n.txt"), want);
}

#[test]
fn nothing_outside_the_areas_is_a_place() {
    for bad in [
        "",
        "/etc/passwd",
        "/data/ultar/areas",
        "/data/ultar/areas/documents",
        "/data/ultar/areas/documents/",
        "/data/ultar/areasx/documents/a",
        "/data/ultar/areas/secret/a",
        "/data/ultar/areas/trash/a",
        "/data/ultar/areas/documents/../../launcher/state",
        "/areas/documents/./a",
        "/areas/documents//a",
        "files://documents/%2E%2E/a",
        "files://documents/a%2Fb",
        "files://documents/a%00",
        "files://documents/a?pick=file",
        "file:///data/ultar/areas/documents/a",
        "documents/a",
    ] {
        let parsed = place(bad);
        let harmless = parsed.as_ref().is_some_and(|p| p.2 == "a?pick=file");
        assert!(parsed.is_none() || harmless, "{bad:?} -> {parsed:?}");
    }
    let deep = format!("/areas/documents/{}x", "d/".repeat(MAX_DEPTH + 2));
    assert_eq!(place(&deep), None);
}

#[test]
fn by_the_shipped_policy_only_the_mesh_sends_and_only_files_speaks_for_the_choice() {
    let policy = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../rootfs/etc/ultar/bus-policy.toml"
    );
    let admins = crate::service::Admins::load(Some(Path::new(policy)));
    assert!(admins.allows_files("system.mesh"));
    for other in ["system.shell", "app.files", "app.editor", "app.store"] {
        assert!(!admins.allows_files(other), "{other}");
    }
    assert!(admins.allows_choice("app.files"));
    for other in ["system.mesh", "system.shell", "system.agentd", "app.editor"] {
        assert!(!admins.allows_choice(other), "{other}");
    }
    // a ticket is made for a service that may send, never for the one who asks
    assert!(admins.sends_for("app.files", "system.mesh"));
    assert!(!admins.sends_for("system.mesh", "system.mesh"));
    assert!(!admins.sends_for("app.files", "app.editor"));
}

#[test]
fn a_taken_name_gets_a_number() {
    assert_eq!(numbered("a.txt", 1), "a.txt");
    assert_eq!(numbered("a.txt", 2), "a (2).txt");
    assert_eq!(numbered("a", 3), "a (3)");
    assert_eq!(numbered(".x", 2), ".x (2)");
    assert_eq!(percent_encode("a b.txt"), "a%20b.txt");
}
