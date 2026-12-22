//! Tests of `previous.rs`: the kept record, the container, the history.
use super::*;

fn kept(version: &str) -> Kept {
    Kept {
        version: version.into(),
        profile: ProfileName::Standard,
        signer: "ab".repeat(32),
        manifest: b"id = \"acme.game\"\n".to_vec(),
    }
}

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ulaunch-prev-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn a_record_reads_back_and_a_bad_one_is_nothing() {
    let k = kept("1.2.0");
    assert_eq!(
        Kept::parse(&k.record(), k.manifest.clone()),
        Some(k.clone())
    );
    for bad in [
        "",
        "ultar-previous 2\n1.0 app.standard x\n",
        &format!("{MAGIC}\n1.0 app.standard {}\n", "ab".repeat(8)),
        &format!("{MAGIC}\n1 0 app.standard {}\n", "ab".repeat(32)),
        &format!("{MAGIC}\n1.0 app.nothing {}\n", "ab".repeat(32)),
        &format!("{MAGIC}\n1.0 app.standard {}\nmore\n", "ab".repeat(32)),
    ] {
        assert_eq!(Kept::parse(bad, Vec::new()), None, "{bad}");
    }
}

#[test]
fn a_container_is_only_whole_with_its_program() {
    let root = scratch("container");
    let id = AppId::new("acme.game").unwrap();
    let old = root.join(".old-acme.game");
    std::fs::create_dir_all(old.join("bin")).unwrap();
    // a running app: announced first, nothing to load yet
    announce(&root, &id, &kept("1.0"));
    assert_eq!(load(&root, &id), None);
    // a container that never got its program goes at start
    let names = vec![".prev-acme.game".to_owned()];
    recover(&root, &names);
    assert!(!programs::previous_dir(&root, &id).exists());
    announce(&root, &id, &kept("1.0"));
    attach(&root, &id, &old);
    assert!(!old.exists());
    let (back, program) = load(&root, &id).unwrap();
    assert_eq!(back, kept("1.0"));
    assert!(program.join("bin").is_dir());
    // a second old version without an announcement goes, the container stays as it is
    std::fs::create_dir_all(&old).unwrap();
    attach(&root, &id, &old);
    assert!(!old.exists());
    assert_eq!(load(&root, &id).unwrap().0, kept("1.0"));
    // the next update replaces it
    std::fs::create_dir_all(old.join("lib")).unwrap();
    keep(&root, &id, &kept("1.1"), &old);
    let (back, program) = load(&root, &id).unwrap();
    assert_eq!(back.version, "1.1");
    assert!(program.join("lib").is_dir() && !program.join("bin").exists());
    let mode = std::fs::metadata(programs::previous_dir(&root, &id))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o700);
    // a half-built one goes at start
    std::fs::create_dir_all(root.join(".prevnew-acme.game")).unwrap();
    recover(&root, &[".prevnew-acme.game".to_owned()]);
    assert!(!root.join(".prevnew-acme.game").exists());
    remove(&root, &id);
    assert_eq!(std::fs::read_dir(&root).unwrap().count(), 0);
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn the_history_keeps_the_last_lines_and_skips_bad_ones() {
    let state = scratch("history");
    let id = AppId::new("camera").unwrap();
    assert!(history(&state, &id).is_empty());
    note(&state, &id, HistoryKind::Installed, "1.0");
    note(&state, &id, HistoryKind::Updated, "1.1");
    let lines = history(&state, &id);
    assert_eq!(lines.len(), 2);
    assert_eq!(
        (lines[1].kind, lines[1].version.as_str()),
        (HistoryKind::Updated, "1.1")
    );
    // a damaged line is passed over
    let file = history_file(&state, &id);
    let mut text = std::fs::read_to_string(&file).unwrap();
    text.push_str("x updated 1.2\n1 nothing 1.2\n1 updated a b\n");
    std::fs::write(&file, text).unwrap();
    assert_eq!(history(&state, &id).len(), 2);
    for n in 0..40 {
        note(&state, &id, HistoryKind::Updated, &format!("2.{n}"));
    }
    let lines = history(&state, &id);
    assert_eq!(lines.len(), MAX_HISTORY);
    assert_eq!(lines.last().unwrap().version, "2.39");
    std::fs::remove_dir_all(&state).unwrap();
}

#[test]
fn only_the_same_full_signer_counts() {
    let full = "0123456789abcdef".repeat(4);
    assert!(same_signer(&full, &full));
    assert!(same_signer("0123456789abcdef", &full));
    assert!(!same_signer(&full, "0123456789abcdef"));
    assert!(!same_signer(&"fedcba9876543210".repeat(4), &full));
}
