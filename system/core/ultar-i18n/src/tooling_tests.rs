use super::*;

fn temp(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("ultar-i18n-tooling-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn core_part() -> PartSource {
    PartSource {
        name: "ultar-i18n".into(),
        dir: PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/locales")),
    }
}

#[test]
fn finds_the_parts_of_the_source_tree() {
    let root = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let parts = find_parts(root);
    let names: Vec<&str> = parts.iter().map(|p| p.name.as_str()).collect();
    assert!(names.contains(&"ultar-i18n"), "{names:?}");
    assert!(names.contains(&"ultar-settingsd"), "{names:?}");
    // a nested locales folder of a crate is a part of its own (`ultar-bus`: `locales/agent`)
    let agent = parts.iter().find(|p| p.name == "ultar-bus-agent").unwrap();
    assert!(agent.dir.ends_with("locales/agent"));
    assert!(names.contains(&"ultar-bus-foreign"), "{names:?}");
    // a test folder is never a part
    assert!(parts
        .iter()
        .all(|p| p.dir.ends_with("locales") || p.dir.parent().unwrap().ends_with("locales")));
    assert!(parts
        .iter()
        .all(|p| !p.dir.to_string_lossy().contains("/tests/")));
}

/// The pack shipped with the image has every part that has German texts. The script's pattern
/// did not reach the parts that come with a contract (`locales/agent/de.ftl`): eight were
/// missing, and the helper's and the launcher's sentences stood there in English (G1, 24.12.2026).
#[test]
fn the_shipped_pack_has_every_part_with_german_texts() {
    let root = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../.."));
    let out = temp("shipped");
    let mut script = std::process::Command::new("sh");
    script.arg(root.join("scripts/locale-packs.sh")).arg(&out);
    let made = script.output().unwrap();
    let why = String::from_utf8_lossy(&made.stderr);
    assert!(made.status.success(), "{why}");
    let mut german = 0;
    for part in find_parts(root) {
        let Ok(text) = fs::read_to_string(part.dir.join("de.ftl")) else {
            continue;
        };
        let packed = fs::read_to_string(out.join("de").join(format!("{}.ftl", part.name)));
        assert_eq!(packed.ok().as_deref(), Some(&*text), "{}", part.name);
        german += 1;
    }
    assert!(german > 40, "{german}");
}

#[test]
fn scaffold_lists_every_reference_key() {
    let out = temp("new");
    let info = new_info("tr", "Türkçe", Direction::Ltr, "Latn");
    let dir = scaffold(&[core_part()], &info, &out).unwrap();
    let toml = fs::read_to_string(dir.join("lang.toml")).unwrap();
    let back = LangInfo::parse(&toml).unwrap();
    assert_eq!((back.tag, back.plural.id), ("tr", "en"));
    let file = fs::read_to_string(dir.join("ultar-i18n.ftl")).unwrap();
    let reference = read_catalog(&core_part().dir.join("ar.ftl")).unwrap();
    for key in reference.keys() {
        assert!(file.contains(&format!("\n# {key} =\n")), "{key}");
    }
    // the empty pack parses and covers nothing yet
    assert!(Catalog::parse(&file).unwrap().is_empty());
    assert_eq!(pack_coverage(&[core_part()], &dir).percent(), 0);
}

#[test]
fn coverage_counts_reference_keys() {
    let out = temp("cover").join("tr");
    fs::create_dir_all(&out).unwrap();
    let reference = read_catalog(&core_part().dir.join("ar.ftl")).unwrap();
    let keys: Vec<&str> = reference.keys().collect();
    let half: String = keys[..keys.len() / 2]
        .iter()
        .map(|k| format!("{k} = x\n"))
        .collect();
    fs::write(out.join("ultar-i18n.ftl"), half + "not.in.reference = y\n").unwrap();
    let coverage = pack_coverage(&[core_part()], &out);
    assert_eq!(coverage.tag, "tr");
    assert_eq!(coverage.present, keys.len() / 2);
    assert_eq!(coverage.total, keys.len());
    assert_eq!(coverage.percent(), coverage.present * 100 / coverage.total);
    assert_eq!(tree_coverage(&[core_part()], "de").percent(), 100);
    assert_eq!(Coverage::default().percent(), 100);
}

#[test]
fn test_languages_are_long_and_mirrored() {
    assert_eq!(lengthen("Cancel"), "Cancel Ca");
    assert_eq!(
        lengthen("Step {current} of {total}"),
        "Step {current} of {total} StepofSte"
    );
    assert!(lengthen("{x}").starts_with("{x} "));
    let out = temp("test-langs");
    let long = test_pack(&[core_part()], "xx-long", &out).unwrap();
    let rtl = test_pack(&[core_part()], "xx-rtl", &out).unwrap();
    let info =
        |dir: &Path| LangInfo::parse(&fs::read_to_string(dir.join("lang.toml")).unwrap()).unwrap();
    assert_eq!(info(&long).direction, Direction::Ltr);
    assert_eq!(info(&rtl).direction, Direction::Rtl);
    let en = read_catalog(&core_part().dir.join("en.ftl")).unwrap();
    let long_catalog = read_catalog(&long.join("ultar-i18n.ftl")).unwrap();
    let rtl_catalog = read_catalog(&rtl.join("ultar-i18n.ftl")).unwrap();
    assert_eq!(long_catalog.len(), en.len());
    assert_eq!(rtl_catalog, en);
    let text = |c: &Catalog, k: &str| {
        c.get(k)
            .and_then(|m| m.as_static_text())
            .unwrap()
            .chars()
            .count()
    };
    let (short, longer) = (
        text(&en, "action.cancel"),
        text(&long_catalog, "action.cancel"),
    );
    assert!(
        longer * 100 >= short * (100 + LONG_PERCENT),
        "{short} → {longer}"
    );
    // placeholders and plurals stay intact
    assert!(crate::check::compare_catalogs(&en, &long_catalog).is_clean());
}
