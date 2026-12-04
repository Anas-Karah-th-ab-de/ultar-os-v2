//! Scenarios S27–S30 of the UI plan (§3.6): a language comes as a data pack, read at run time.

use std::fs;
use std::path::{Path, PathBuf};

use ultar_i18n::plural::PluralCategory;
use ultar_i18n::tooling::{pack_coverage, test_pack, PartSource};
use ultar_i18n::{registry, Arg, Direction, Lang, Part, PhysicalSide, Side, Translator};

const LOCALES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/locales");

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ultar-i18n-packs-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn copy_pack(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap().flatten() {
        fs::copy(entry.path(), to.join(entry.file_name())).unwrap();
    }
}

fn core_part() -> PartSource {
    PartSource {
        name: "ultar-i18n".into(),
        dir: PathBuf::from(LOCALES),
    }
}

const TEST_PART: Part = Part {
    name: "test-part",
    ar: "greeting = مرحباً\nonly.ar = عربي\n",
    en: "greeting = Hello\nonly.en = English\n",
    dev_dir: None,
};

/// S27: Persian, installed from a folder at run time – no build – is right to left, offered in
/// the language list and shows its own texts; what it lacks comes in English.
#[test]
fn s27_persian_pack_is_loaded_at_run_time() {
    assert_eq!(Lang::parse("fa"), None, "fa is not part of the program");
    let dir = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/packs/fa"));
    let fa = registry::register_dir(dir).unwrap();
    assert_eq!(Lang::parse("fa_IR.UTF-8"), Some(fa));
    assert!(Lang::available().contains(&fa));
    assert_eq!(fa.direction(), Direction::Rtl);
    assert!(fa.is_rtl());
    assert_eq!(Side::Start.resolve_for(fa), PhysicalSide::Right);
    assert_eq!(
        (fa.native_name(), fa.script(), fa.locale()),
        ("فارسی", "Arab", "fa_IR.UTF-8")
    );
    let mut tr = Translator::new(fa);
    assert_eq!(tr.t("action.cancel"), "لغو");
    assert_eq!(
        tr.t("action.next"),
        "Next",
        "missing text falls back to English"
    );
    // the plural rule comes from lang.toml: 0 and 1 are "one" in Persian
    assert_eq!(ultar_i18n::plural::category(fa, 0), PluralCategory::One);
    assert_eq!(
        tr.t_args("count.files", &[("count", Arg::Int(0))]),
        "0 پرونده"
    );
    tr.add_part(&TEST_PART).unwrap();
    assert_eq!(tr.t("greeting"), "سلام");
    assert_eq!(tr.t("only.en"), "English");
    assert_eq!(tr.t("only.ar"), "عربي");
    // a translator that was started in English switches to the pack at run time
    let mut en = Translator::new(Lang::En);
    en.add_part(&TEST_PART).unwrap();
    en.set_lang(fa);
    assert_eq!(
        (en.t("action.ok"), en.t("greeting")),
        ("تأیید".into(), "سلام".into())
    );
}

/// S28: Turkish with 60 % of the texts: the rest is English, never a key; the coverage is 60 %.
#[test]
fn s28_partial_turkish_falls_back_to_english() {
    let root = temp("s28");
    let dir = root.join("tr");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("lang.toml"),
        "tag = \"tr\"\nname = \"Türkçe\"\ndirection = \"ltr\"\nscript = \"Latn\"\nplural = \"en\"\n",
    )
    .unwrap();
    let base_keys = ultar_i18n::Catalog::parse(include_str!("../locales/ar.ftl")).unwrap();
    let keys: Vec<String> = base_keys.keys().map(String::from).collect();
    let translated = (keys.len() * 60).div_ceil(100);
    let source: String = keys[..translated]
        .iter()
        .map(|k| format!("{k} = TR {k}\n"))
        .collect();
    fs::write(dir.join("ultar-i18n.ftl"), source).unwrap();
    let parts = [core_part()];
    let coverage = pack_coverage(&parts, &dir);
    assert_eq!(coverage.total, base_keys.len());
    assert_eq!(coverage.percent(), 60, "{coverage:?}");

    let tr_lang = registry::register_dir(&dir).unwrap();
    let tr = Translator::new(tr_lang);
    let english = Translator::new(Lang::En);
    for key in &keys {
        let text = tr.t(key);
        assert_ne!(text, key.as_str(), "key shown as text");
        if !keys[..translated].contains(key) && english.catalog(Lang::En).contains(key) {
            assert_eq!(text, english.t(key), "{key}");
        }
    }
}

/// S29 base: the test languages can be made from English and are read like any pack.
#[test]
fn s29_test_languages_are_made_and_loaded() {
    let root = temp("s29");
    let parts = [core_part()];
    let long = registry::register_dir(&test_pack(&parts, "xx-long", &root).unwrap()).unwrap();
    let rtl = registry::register_dir(&test_pack(&parts, "xx-rtl", &root).unwrap()).unwrap();
    assert_eq!(long.direction(), Direction::Ltr);
    assert_eq!(rtl.direction(), Direction::Rtl);
    let en = Translator::new(Lang::En);
    let long_tr = Translator::new(long);
    let rtl_tr = Translator::new(rtl);
    let count = |s: &str| s.chars().count();
    for key in [
        "action.cancel",
        "settings.display.title",
        "installer.welcome",
    ] {
        assert!(
            count(&long_tr.t(key)) * 100 >= count(&en.t(key)) * 140,
            "{key}"
        );
        assert_eq!(rtl_tr.t(key), en.t(key));
    }
    assert_eq!(Lang::parse("xx-rtl"), Some(rtl));
}

/// S30: the active pack is removed: no crash, the texts fall back to English, the language is no
/// longer offered and a stored choice resolves to English.
#[test]
fn s30_removing_the_active_pack_falls_back() {
    let root = temp("s30");
    let dir = root.join("ckb");
    copy_pack(
        Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/packs/fa")),
        &dir,
    );
    let toml = fs::read_to_string(dir.join("lang.toml")).unwrap();
    fs::write(
        dir.join("lang.toml"),
        toml.replace("tag = \"fa\"", "tag = \"ckb\""),
    )
    .unwrap();
    let ckb = registry::register_dir(&dir).unwrap();
    let mut tr = Translator::new(ckb);
    assert_eq!(tr.t("action.cancel"), "لغو");

    fs::remove_dir_all(&dir).unwrap();
    registry::rescan();
    assert!(!ckb.is_available());
    assert_eq!(Lang::parse("ckb"), None);
    assert!(!Lang::available().contains(&ckb));
    assert_eq!(ckb.or_fallback(), Lang::En);
    tr.reload();
    assert_eq!(tr.t("action.cancel"), "Cancel");
    assert_eq!(tr.t("action.ok"), "OK");
    let fresh = Translator::new(ckb.or_fallback());
    assert_eq!(fresh.t("action.back"), "Back");
}

#[test]
fn bad_packs_are_refused() {
    let root = temp("bad");
    let wrong_name = root.join("fa2");
    copy_pack(
        Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/packs/fa")),
        &wrong_name,
    );
    assert_eq!(
        registry::register_dir(&wrong_name).unwrap_err(),
        registry::PackError::NameMismatch
    );
    let arabic = root.join("ar");
    copy_pack(&wrong_name, &arabic);
    let toml = fs::read_to_string(arabic.join("lang.toml")).unwrap();
    fs::write(
        arabic.join("lang.toml"),
        toml.replace("tag = \"fa\"", "tag = \"ar\""),
    )
    .unwrap();
    assert!(
        registry::register_dir(&arabic).is_err(),
        "built-in languages cannot be replaced"
    );
    assert!(registry::register_dir(&root.join("missing")).is_err());
}

/// A program that shows a language list (Settings, installer) calls `registry::refresh`: a pack
/// removed while it runs disappears from the list without a restart (at most two seconds late).
#[test]
fn refresh_notices_a_removed_pack_without_a_restart() {
    let root = temp("refresh");
    let dir = root.join("sd");
    copy_pack(
        Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/packs/fa")),
        &dir,
    );
    let toml = fs::read_to_string(dir.join("lang.toml")).unwrap();
    fs::write(
        dir.join("lang.toml"),
        toml.replace("tag = \"fa\"", "tag = \"sd\""),
    )
    .unwrap();
    let sd = registry::register_dir(&dir).unwrap();
    registry::refresh();
    assert!(
        Lang::available().contains(&sd),
        "still there after a refresh"
    );
    fs::remove_dir_all(&dir).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(2100));
    registry::refresh();
    assert!(!Lang::available().contains(&sd));
    assert_eq!(Lang::parse("sd"), None, "no folder: no rescan, no language");
}

/// The brand texts of a pack language come from the part `ultar-brand` of its pack (German is not
/// built in any more); a pack without that part shows them in English, the facts in every case.
#[test]
fn brand_texts_of_a_pack_language_come_from_its_pack() {
    let de = Lang::parse("de").expect("the German pack of the source tree");
    let tr = Translator::new(de);
    assert_eq!(
        tr.t("brand.developed_by"),
        "Entwickelt von Mohamad Anas Kara Mohamad"
    );
    assert_eq!(tr.t("brand.product"), ultar_brand::PRODUCT);
    let root = temp("brand");
    let dir = test_pack(&[core_part()], "xx-rtl", &root).unwrap();
    let rtl = registry::register_dir(&dir).unwrap();
    let tr = Translator::new(rtl);
    assert_eq!(
        tr.t("brand.developed_by"),
        "Developed by Mohamad Anas Kara Mohamad"
    );
}
