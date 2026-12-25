//! Keeping logins in the password vault (draft boards *BrowserVaultSave*, *BrowserVaultNew*,
//! OFFEN-PLAN 11.8): a new vault made by the browser, a login kept for the page and typed into
//! it, another password for one, a password made here; a refusal leaves what was typed, and only
//! a page over https offers any of it. Headless over the test engine; what is written into the
//! file is tested with it (`model/vault_write.rs`).

mod common;

use common::*;
use keepass::config::{DatabaseConfig, KdfConfig};
use keepass::{Database, DatabaseKey};
use ultar_ui::audit::{self, Problem};
use ultar_ui::tokens::ThemeKind;
use ultar_ui::Lang;
use ultar_web::app::{Browser, Overlay, Paths};
use ultar_web::chrome::vault::VaultPanel;
use ultar_web::chrome::vault_forms::{LoginForm, NewForm};
use ultar_web::engine::test_engine::{Recorded, TestEngine};
use ultar_web::engine::EngineEvent;
use ultar_web::model::vault::Vault;

const PASSWORD: u8 = 2;
const MASTER: &str = "Tresor-Probe-7";

fn paths(name: &str) -> Paths {
    let base = std::env::temp_dir().join(format!("ultar-web-vk-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let paths = Paths {
        profile: base.join("profile"),
        downloads: base.join("Downloads"),
    };
    std::fs::create_dir_all(&paths.profile).unwrap();
    std::fs::create_dir_all(&paths.downloads).unwrap();
    paths
}

fn window(paths: &Paths, lang: Lang) -> Browser<TestEngine> {
    let ui = ui(lang, ThemeKind::Light);
    let files = Box::new(Files::default());
    Browser::new(TestEngine::new(), ui, Some(paths.clone()), files).unwrap()
}

/// A vault with one login whose key is derived quickly.
fn write_vault(paths: &Paths) -> std::path::PathBuf {
    let mut config = DatabaseConfig::default();
    config.kdf_config = KdfConfig::Aes { rounds: 10 };
    let mut db = Database::with_config(config);
    db.root_mut().add_entry().edit(|e| {
        e.set_unprotected(keepass::db::fields::USERNAME, "anas");
        e.set_unprotected(keepass::db::fields::URL, "https://bank.example");
        e.set_protected(keepass::db::fields::PASSWORD, "geheim-1");
    });
    let mut out = Vec::new();
    db.save(&mut out, DatabaseKey::new().with_password(MASTER))
        .unwrap();
    let path = paths.downloads.join("privat.kdbx");
    std::fs::write(&path, out).unwrap();
    path
}

fn panel(b: &Browser<TestEngine>) -> VaultPanel {
    match b.overlay() {
        Overlay::Vault(p) => p.clone(),
        other => panic!("no vault panel: {other:?}"),
    }
}

fn login_form(b: &Browser<TestEngine>) -> LoginForm {
    panel(b).login.expect("the form for a login")
}

fn new_form(b: &Browser<TestEngine>) -> NewForm {
    panel(b).new.expect("the form for a new vault")
}

fn page(b: &mut Browser<TestEngine>, url: &str) {
    open(b, url);
    let page = b.chrome().page.unwrap();
    b.ui_mut().focus(page).unwrap();
    let tab = b.state().tabs.active().unwrap().engine;
    let field = Some(PASSWORD);
    b.engine_event(EngineEvent::TextField { tab, field })
        .unwrap();
}

/// The window with the vault of [`write_vault`] opened over `url`.
fn unlocked(paths: &Paths, lang: Lang, url: &str) -> Browser<TestEngine> {
    let mut b = window(paths, lang);
    page(&mut b, url);
    b.open_vault().unwrap();
    let p = panel(&b);
    b.ui_mut().set_text(p.password.unwrap(), MASTER).unwrap();
    click(&mut b, p.unlock.unwrap());
    b.wait_vault().unwrap();
    assert!(b.vault_open());
    b
}

/// Everything the window says, in its language.
fn texts(b: &mut Browser<TestEngine>) -> Vec<String> {
    let tree = b.ui_mut().a11y_tree();
    let tr = b.ui().translator();
    let labels = tree.iter().flat_map(|n| [n.name.clone(), n.value.clone()]);
    let marks = ['\u{2068}', '\u{2069}'];
    labels
        .flatten()
        .map(|l| l.resolve(tr).replace(marks, ""))
        .collect()
}

fn says(b: &mut Browser<TestEngine>, key: &str) -> bool {
    let wanted = b.ui().translator().t(key).into_owned();
    texts(b).contains(&wanted)
}

/// Nothing in the panel is cut or sticks to its edge; with `ULTAR_TAFELN=<dir>` a picture.
fn whole(b: &mut Browser<TestEngine>, name: &str) {
    assert!(
        !texts(b).iter().any(|t| t.starts_with("web.")),
        "{name}: untranslated"
    );
    let inset = b.ui_mut().dialog_inset().expect("the panel");
    assert!(inset >= 12.0, "{name}: {inset}");
    let (canvas, drawn) = audit::record(|| ultar_ui::snapshot::render(b.ui_mut()).unwrap());
    let problems = audit::problems(&drawn);
    let cut = |p: &&Problem| matches!(p, Problem::Cut { .. });
    let cut: Vec<String> = problems.iter().filter(cut).map(|p| p.to_string()).collect();
    assert!(cut.is_empty(), "{name}: {cut:?}");
    if let Some(dir) = std::env::var_os("ULTAR_TAFELN") {
        let png = ultar_ui::snapshot::Image::from_canvas(&canvas)
            .encode_png()
            .unwrap();
        std::fs::write(std::path::Path::new(&dir).join(format!("{name}.png")), png).unwrap();
    }
}

#[test]
fn without_a_vault_the_browser_makes_one_and_keeps_a_login_in_it() {
    let paths = paths("new");
    let mut b = window(&paths, Lang::De);
    page(&mut b, "https://shop.example/anmelden");
    b.open_vault().unwrap();
    let p = panel(&b);
    assert!(p.files.is_empty() && p.password.is_none());
    click(&mut b, p.add.expect("make a new vault"));
    // too short, then two different ones: said, nothing made
    for (master, again, why) in [
        ("kurz", "kurz", "web.vault.err.short"),
        (MASTER, "Tresor-Probe-8", "web.vault.err.differ"),
    ] {
        let f = new_form(&b);
        b.ui_mut().set_text(f.master, master).unwrap();
        b.ui_mut().set_text(f.again, again).unwrap();
        click(&mut b, f.create);
        assert!(says(&mut b, why), "{why}");
    }
    let f = new_form(&b);
    b.ui_mut().set_text(f.master, MASTER).unwrap();
    b.ui_mut().set_text(f.again, MASTER).unwrap();
    click(&mut b, f.create);
    b.wait_vault().unwrap();
    assert!(b.vault_open());
    let file = paths.profile.join("Kennwörter.kdbx");
    assert!(
        file.is_file(),
        "in the browser's own folder, not in Downloads"
    );
    // a login for the page: its password made here
    let button = panel(&b).add.expect("save a login");
    click(&mut b, button);
    let f = login_form(&b);
    click(&mut b, f.save);
    assert!(says(&mut b, "web.vault.missing"));
    let f = login_form(&b);
    b.ui_mut().set_text(f.user.unwrap(), "leila").unwrap();
    click(&mut b, f.make);
    let f = login_form(&b);
    let made = b.ui().text(f.password).unwrap().to_owned();
    assert_eq!(
        (made.len(), b.ui().text(f.user.unwrap()).unwrap()),
        (20, "leila")
    );
    click(&mut b, f.save);
    b.wait_vault().unwrap();
    assert!(says(&mut b, "web.vault.saved"));
    let v = Vault::open_file(&file, MASTER).unwrap();
    assert!(v.holds("shop.example", "leila", &made));
    // … and into the page's password field
    let p = panel(&b);
    assert_eq!(p.pass.len(), 1);
    click(&mut b, p.pass[0].0);
    let typed = b.engine().recorded().iter().filter_map(|r| match r {
        Recorded::Key(_, k) if k.pressed => char::from_u32(k.character),
        _ => None,
    });
    assert!(typed.collect::<String>().ends_with(&made));
}

#[test]
fn a_password_is_changed_in_the_persons_own_file() {
    let paths = paths("change");
    let file = write_vault(&paths);
    let mut b = unlocked(&paths, Lang::En, "https://login.bank.example/");
    let p = panel(&b);
    click(&mut b, p.change[0].0);
    let f = login_form(&b);
    assert!(f.user.is_none(), "whose password it is, is said, not asked");
    assert!(texts(&mut b).iter().any(|t| t == "anas"));
    // Enter keeps it
    b.ui_mut().focus(f.password).unwrap();
    type_enter(&mut b, "geheim-2");
    b.wait_vault().unwrap();
    let v = Vault::open_file(&file, MASTER).unwrap();
    assert!(v.holds("bank.example", "anas", "geheim-2"));
    assert_eq!(v.len(), 1, "the same entry");
    // the file is gone when the next change is written: said, and what was typed is still there
    std::fs::remove_file(&file).unwrap();
    let button = panel(&b).change[0].0;
    click(&mut b, button);
    let f = login_form(&b);
    b.ui_mut().set_text(f.password, "geheim-3").unwrap();
    click(&mut b, f.save);
    b.wait_vault().unwrap();
    assert!(says(&mut b, "web.vault.err.read"));
    let f = login_form(&b);
    assert_eq!(b.ui().text(f.password).unwrap(), "geheim-3");
    click(&mut b, f.cancel);
    assert!(b.vault_open() && panel(&b).login.is_none());
}

#[test]
fn a_page_without_encryption_offers_nothing_to_keep() {
    let paths = paths("http");
    write_vault(&paths);
    let mut b = unlocked(&paths, Lang::En, "http://bank.example/");
    let p = panel(&b);
    assert!(p.add.is_none() && p.change.is_empty());
    // a vault without its file cannot be written
    b.close_overlay().unwrap();
    b.set_vault(Vault::with(vec![(
        "Bank",
        "anas",
        "https://bank.example/",
        "x",
    )]));
    page(&mut b, "https://bank.example/");
    b.open_vault().unwrap();
    let p = panel(&b);
    assert!(p.pass.len() == 1 && p.change.is_empty() && p.add.is_none());
}

#[test]
fn an_idle_vault_locks_and_takes_the_form_with_it() {
    let paths = paths("idle");
    write_vault(&paths);
    let mut b = unlocked(&paths, Lang::En, "https://bank.example/");
    let button = panel(&b).add.unwrap();
    click(&mut b, button);
    let f = login_form(&b);
    b.ui_mut().set_text(f.password, "halb getippt").unwrap();
    b.tick(10 * 60 * 1000).unwrap();
    assert!(!b.vault_open() && matches!(b.overlay(), Overlay::None));
    b.open_vault().unwrap();
    assert!(panel(&b).login.is_none() && panel(&b).password.is_some());
}

#[test]
fn the_forms_are_whole_in_every_language() {
    for lang in [Lang::Ar, Lang::De, Lang::En] {
        let code = lang.code();
        let paths = paths(&format!("look-{code}"));
        let mut b = window(&paths, lang);
        b.open_vault().unwrap();
        whole(&mut b, &format!("ober-browser-tresor-leer-{code}"));
        let button = panel(&b).add.unwrap();
        click(&mut b, button);
        whole(&mut b, &format!("ober-browser-tresor-neu-{code}"));
        write_vault(&paths);
        let mut b = unlocked(&paths, lang, "https://bank.example/");
        whole(&mut b, &format!("ober-browser-tresor-offen-{code}"));
        let button = panel(&b).add.unwrap();
        click(&mut b, button);
        let f = login_form(&b);
        b.ui_mut()
            .set_text(f.user.unwrap(), "leila@post.example")
            .unwrap();
        click(&mut b, f.make);
        whole(&mut b, &format!("ober-browser-tresor-sichern-{code}"));
    }
}
