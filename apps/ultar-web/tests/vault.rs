//! The password vault (`app/vault.rs`): a KeePass file from Documents opened with its master
//! password, and a login typed into the page only where it belongs – over https, on its own
//! host or one below it, the password only into a password field. Headless over the test engine.

mod common;

use common::*;
use keepass::config::{DatabaseConfig, KdfConfig};
use keepass::{Database, DatabaseKey};
use ultar_ui::tokens::ThemeKind;
use ultar_ui::Lang;
use ultar_web::app::{Browser, Overlay};
use ultar_web::chrome::vault::VaultPanel;
use ultar_web::engine::test_engine::{Recorded, TestEngine};
use ultar_web::engine::{EngineEvent, TabId};
use ultar_web::model::vault::Vault;

const PASSWORD: u8 = 2;
const TEXT: u8 = 0;
const MASTER: &str = "Tresor-Probe-7";

fn panel(b: &Browser<TestEngine>) -> VaultPanel {
    match b.overlay() {
        Overlay::Vault(p) => p.clone(),
        other => panic!("no vault panel: {other:?}"),
    }
}

/// The characters the page got (presses only).
fn typed(b: &Browser<TestEngine>) -> String {
    b.engine()
        .recorded()
        .iter()
        .filter_map(|r| match r {
            Recorded::Key(_, k) if k.pressed => char::from_u32(k.character),
            _ => None,
        })
        .collect()
}

/// On `url`, the page with the keyboard and a field of `kind` focused.
fn on(b: &mut Browser<TestEngine>, url: &str, kind: u8) -> TabId {
    open(b, url);
    let page = b.chrome().page.unwrap();
    b.ui_mut().focus(page).unwrap();
    let tab = b.state().tabs.active().unwrap().engine;
    b.engine_event(EngineEvent::TextField {
        tab,
        field: Some(kind),
    })
    .unwrap();
    tab
}

fn bank() -> Vault {
    Vault::with(vec![("Bank", "anas", "https://bank.example/", "geheim-1")])
}

#[test]
fn a_login_is_typed_into_the_fields_of_its_own_site() {
    let mut b = browser(Lang::En, ThemeKind::Light);
    b.set_vault(bank());
    on(&mut b, "https://login.bank.example/", TEXT);
    b.open_vault().unwrap();
    let p = panel(&b);
    assert_eq!((p.user.len(), p.pass.len()), (1, 1));
    // the password does not go into a plain field
    click(&mut b, p.pass[0].0);
    assert_eq!(typed(&b), "");
    click(&mut b, p.user[0].0);
    assert_eq!(typed(&b), "anas");
    assert!(matches!(b.overlay(), Overlay::None), "the panel closes");
    let tab = b.state().tabs.active().unwrap().engine;
    b.engine_event(EngineEvent::TextField {
        tab,
        field: Some(PASSWORD),
    })
    .unwrap();
    b.open_vault().unwrap();
    let p = panel(&b);
    click(&mut b, p.pass[0].0);
    assert_eq!(typed(&b), "anasgeheim-1");
}

#[test]
fn a_look_alike_or_unencrypted_site_gets_nothing() {
    let mut b = browser(Lang::En, ThemeKind::Light);
    b.set_vault(bank());
    on(&mut b, "https://bank.example.evil.net/", PASSWORD);
    b.open_vault().unwrap();
    assert!(panel(&b).pass.is_empty(), "no login offered");
    b.close_overlay().unwrap();
    on(&mut b, "http://bank.example/", PASSWORD);
    b.open_vault().unwrap();
    assert!(panel(&b).pass.is_empty(), "not over http");
    assert_eq!(typed(&b), "");
}

#[test]
fn the_vault_opens_from_documents_with_its_master_password_and_locks_when_idle() {
    let (mut b, paths) = browser_with_profile("vault", Files::default());
    let documents = paths.downloads.parent().unwrap().join("Documents");
    std::fs::create_dir_all(&documents).unwrap();
    std::fs::write(documents.join("privat.kdbx"), kdbx()).unwrap();
    on(&mut b, "https://bank.example/", PASSWORD);
    b.open_vault().unwrap();
    let p = panel(&b);
    assert_eq!(p.files.len(), 1, "the only file is chosen");
    let field = p.password.unwrap();
    // a wrong master password: said, the field emptied
    b.ui_mut().set_text(field, "falsch").unwrap();
    click(&mut b, p.unlock.unwrap());
    b.wait_vault().unwrap();
    assert!(!b.vault_open());
    let p = panel(&b);
    assert_eq!(b.ui().text(p.password.unwrap()).unwrap(), "");
    b.ui_mut().set_text(p.password.unwrap(), MASTER).unwrap();
    click(&mut b, p.unlock.unwrap());
    b.wait_vault().unwrap();
    assert!(b.vault_open());
    let p = panel(&b);
    click(&mut b, p.pass[0].0);
    assert_eq!(typed(&b), "geheim-1");
    // five minutes without use
    b.tick(10 * 60 * 1000).unwrap();
    assert!(!b.vault_open());
    std::fs::remove_dir_all(paths.downloads.parent().unwrap()).unwrap();
}

fn kdbx() -> Vec<u8> {
    let mut config = DatabaseConfig::default();
    config.kdf_config = KdfConfig::Argon2id {
        iterations: 2,
        memory: 1024 * 1024,
        parallelism: 1,
        version: argon2::Version::Version13,
    };
    let mut db = Database::with_config(config);
    {
        let mut root = db.root_mut();
        let mut e = root.add_entry();
        e.set_unprotected(keepass::db::fields::TITLE, "Bank");
        e.set_unprotected(keepass::db::fields::URL, "https://bank.example");
        e.set_protected(keepass::db::fields::PASSWORD, "geheim-1");
    }
    let mut out = Vec::new();
    db.save(&mut out, DatabaseKey::new().with_password(MASTER))
        .unwrap();
    out
}
