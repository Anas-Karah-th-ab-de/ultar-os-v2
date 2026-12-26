//! Over every field for a password or a PIN on the phone stands whose it is, in every language and
//! seen above the box one types in (boards CompactSignIn, CompactWasItYou, CompactDriveUnlock and
//! CompactDrivePassword).

mod common;

use common::*;
use ultar_bus::messages::auth::{Method, UserInfo};
use ultar_bus::messages::sysdialog::{AskOwner, Authenticate, Doubt};
use ultar_bus::messages::volumes_crypt::{AskDrivePassword, DriveSecret};
use ultar_dialog_core::{Dialogs, Question};
use ultar_lock_core::{LockState, Stage};
use ultar_mobile::view::{build_lock, lock::Cover};
use ultar_mobile::MobileApp;
use ultar_ui::audit::DrawnText;
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{size, InputMode, ThemeKind};
use ultar_ui::ui::{A11yNode, Role, Ui};
use ultar_ui::Lang;

/// The person who is asked.
const NAME: &str = "Leila Haddad";

/// The text over each password field, as it is seen: above the box one types in.
fn over_the_fields(ui: &mut Ui) -> Vec<String> {
    let drawn = drawn(ui);
    let is_field = |n: &A11yNode| n.role == Role::PasswordField && n.part.is_none();
    let fields = ui.a11y_tree().into_iter().filter(is_field);
    let over = fields.map(|field| {
        let label = field
            .name
            .expect("a name")
            .resolve(ui.translator())
            .into_owned();
        let whole = field.rect;
        let box_ = whole.bottom() - size::TARGET_TOUCH_MIN;
        let above = |t: &&DrawnText| t.area.y >= whole.y - 0.5 && t.area.bottom() <= box_;
        let seen = drawn.texts.iter().filter(above).any(|t| t.text == label);
        assert!(seen, "{label:?} stands over no field: {:?}", drawn.texts);
        label.replace(['\u{2066}', '\u{2067}', '\u{2068}', '\u{2069}'], "")
    });
    over.collect()
}

fn person(has_pin: bool) -> UserInfo {
    UserInfo {
        name: "leila".into(),
        display_name: NAME.into(),
        has_pin,
        admin: true,
    }
}

/// The sheet of a system question; `someone`: there is an account that can answer it.
fn dialog(question: Question, someone: bool, lang: Lang) -> Ui {
    let mut d = Dialogs::default();
    d.ask(1, question, 0);
    if someone {
        d.admin = Some(person(false));
        d.owner = Some(person(true));
    }
    let tr = ultar_mobile::i18n::translator(lang).unwrap();
    let env = PaintEnv::new(lang, ThemeKind::Dark);
    let mut ui = Ui::new(env, InputMode::Touch, PHONE, tr).unwrap();
    let built = ultar_mobile::dialog::build(&mut ui, &d, 0).unwrap();
    assert!(built.is_some());
    ui
}

fn drive(purpose: DriveSecret) -> Question {
    Question::DrivePassword(AskDrivePassword {
        drive: "URLAUB".into(),
        purpose,
        ..AskDrivePassword::default()
    })
}

/// The sign-in of the phone's lock for `s`.
fn sign_in(s: &LockState, lang: Lang) -> MobileApp {
    let apps = ultar_mobile::model::apps::system_apps();
    let m = sample(true);
    let cover = Cover {
        now: m.now,
        waiting: Vec::new(),
        torch: None,
        apps: &apps,
        camera: false,
        emergency: false,
        secure: false,
        ssh: false,
    };
    let mut a = app(lang, ThemeKind::Dark, m.clone());
    build_lock(a.ui(), s, &cover, &m, 0).unwrap();
    a
}

#[test]
fn over_a_field_for_a_secret_stands_whose_it_is() {
    let owner = || {
        Question::Owner(AskOwner {
            doubt: Doubt::Voice,
        })
    };
    let settings = || {
        Question::Authenticate(Authenticate {
            app_id: "org.ultar.settings".into(),
            app_name: "Settings".into(),
            action: ultar_bus::Text::key("mobile.power.restart"),
            subject: None,
        })
    };
    for lang in [Lang::Ar, Lang::De, Lang::En] {
        // the person's, of whom the question is
        for question in [owner(), settings()] {
            let over = over_the_fields(&mut dialog(question.clone(), true, lang));
            assert!(
                over.len() == 1 && over[0].contains(NAME),
                "{lang}: {over:?}"
            );
            // with nobody to answer it is nobody's: a plain word, no gap where a name would be
            let over = over_the_fields(&mut dialog(question, false, lang));
            assert!(
                !over[0].contains("  ") && !over[0].contains("„“"),
                "{over:?}"
            );
            assert_eq!(over[0].trim(), over[0], "{lang}");
        }
        // a drive's: one to open it, two that differ for a new one
        assert_eq!(
            over_the_fields(&mut dialog(drive(DriveSecret::Open), true, lang)).len(),
            1
        );
        let new = over_the_fields(&mut dialog(drive(DriveSecret::New), true, lang));
        assert!(new.len() == 2 && new[0] != new[1], "{lang}: {new:?}");
    }
}

/// Signing in: the chosen person's, by the way they sign in.
#[test]
fn the_sign_in_says_whose_password_or_pin_it_asks() {
    for lang in [Lang::Ar, Lang::De, Lang::En] {
        let mut said = Vec::new();
        for method in [Method::Password, Method::Pin] {
            let mut s = LockState {
                users: vec![person(true)],
                ..LockState::default()
            };
            s.locked();
            s.choose_user(0);
            s.method = method;
            let over = over_the_fields(sign_in(&s, lang).ui());
            assert!(
                over.len() == 1 && over[0].contains(NAME),
                "{lang}: {over:?}"
            );
            said.extend(over);
        }
        assert_ne!(said[0], said[1], "{lang}: a PIN is no password");
        let mut nobody = LockState::default();
        nobody.locked();
        nobody.stage = Stage::SignIn;
        let over = over_the_fields(sign_in(&nobody, lang).ui());
        assert_eq!(over[0].trim(), over[0], "{lang}: {over:?}");
    }
}
