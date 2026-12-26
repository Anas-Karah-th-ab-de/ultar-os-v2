//! `sysdialog.consent`: an ordinary step of the helper is allowed or denied without a password.
//! The dialog names the action and why it is asked, "Deny" has the focus, there is no field for
//! a password. `sysdialog.owner`: "was that you?" asks the person in front for their own PIN.
//! With `ULTAR_CONSENT_OUT` set, each language is written there as a picture.

use ultar_bus::messages::auth::UserInfo;
use ultar_bus::messages::sysdialog::{ActionSubject, AskConsent, AskOwner, Doubt};
use ultar_bus::Text;
use ultar_desktop::dialog::view::{build, frame_title};
use ultar_desktop::dialog::{Dialogs, Question};
use ultar_desktop::view::{Look, Target};
use ultar_i18n::Lang;
use ultar_ui::tokens::ThemeKind;

fn ask() -> Dialogs {
    let mut d = Dialogs::default();
    let question = Question::Consent(AskConsent {
        app_id: "org.ultar.helper".into(),
        app_name: "helper".into(),
        subject: ActionSubject::new("open_app", &[("app", "editor")]),
        why: Some(Text::key("agent.confirm.data")),
    });
    d.ask(1, question, 0);
    d
}

/// What the dialog offers, says, and has the focus (`first`) in `lang`.
fn seen(name: &str, d: &Dialogs, first: Target, lang: Lang) -> (Vec<Target>, Vec<String>, bool) {
    let tr = ultar_desktop::i18n::translator(lang).unwrap();
    assert!(!frame_title(d, &tr).is_empty());
    let look = Look::new(lang, ThemeKind::Light);
    let mut view = build(d, 0, look, &tr).unwrap().unwrap();
    if let Some(dir) = std::env::var_os("ULTAR_CONSENT_OUT") {
        let canvas = ultar_ui::snapshot::render(&mut view.ui).unwrap();
        let picture = ultar_ui::snapshot::Image::from_canvas(&canvas);
        let file = std::path::Path::new(&dir).join(format!("{name}-{lang}.png"));
        std::fs::write(file, picture.encode_png().unwrap()).unwrap();
    }
    let tree = view.ui.a11y_tree();
    let known = tree.iter().filter_map(|n| view.target(n.id).cloned());
    let mut targets: Vec<Target> = known.collect();
    // (a field stands in the tree with its label: the same node twice)
    targets.dedup();
    // (what is wrong with a field is said beside its name)
    let names = tree.iter().flat_map(|n| [&n.name, &n.error]).flatten();
    // (names inside a sentence stand between marks of their own direction)
    let plain = |l: String| l.replace(['\u{2068}', '\u{2069}'], "");
    let names = names.map(|l| plain(l.resolve(&tr).into_owned())).collect();
    let first = view.node(&first);
    (
        targets,
        names,
        first.is_some() && view.ui.focused() == first,
    )
}

#[test]
fn an_ordinary_step_is_allowed_or_denied_without_a_password() {
    for (lang, action, why, allow) in [
        (Lang::En, "open the app editor", "text from other", "Allow"),
        (
            Lang::De,
            "Die App editor öffnen",
            "Texte aus anderen",
            "Erlauben",
        ),
        (Lang::Ar, "editor", "نصوصًا من مصدر آخر", "سماح"),
    ] {
        let (targets, names, deny_first) = seen("consent", &ask(), Target::Deny, lang);
        assert_eq!(targets, [Target::Deny, Target::AllowOnce], "{lang}");
        assert!(deny_first, "{lang}: Enter alone allows nothing");
        let says = |text: &str| {
            let text = text.to_lowercase();
            names.iter().any(|n| n.to_lowercase().contains(&text))
        };
        assert!(
            says(action) && says(why) && says(allow),
            "{lang}: {names:?}"
        );
        // who asks stands alone, and that a yes is for this step only (board SysHelperConsent)
        let tr = ultar_desktop::i18n::translator(lang).unwrap();
        for key in [
            "desk.helper.title",
            "dialog.consent.once",
            "dialog.consent.allow",
        ] {
            assert!(names.contains(&tr.t(key).into_owned()), "{lang}: {key}");
        }
        assert!(!names.iter().any(|n| n.contains("agent.")), "{names:?}");
    }
}

fn person(has_pin: bool) -> Option<UserInfo> {
    Some(UserInfo {
        name: "anas".into(),
        display_name: "Anas".into(),
        has_pin,
        admin: false,
    })
}

#[test]
fn was_that_you_asks_the_person_in_front_for_their_pin() {
    let question = || {
        Question::Owner(AskOwner {
            doubt: Doubt::Voice,
        })
    };
    let fields = [Target::Password, Target::Deny, Target::Confirm];
    for (lang, title, pin, password, wrong) in [
        (
            Lang::En,
            "Was that you?",
            "PIN of Anas",
            "Password of",
            "Wrong PIN",
        ),
        (
            Lang::De,
            "Warst du das?",
            "PIN von Anas",
            "Kennwort von",
            "Falsche PIN",
        ),
        (
            Lang::Ar,
            "هل كنت أنت؟",
            "PIN لـ Anas",
            "كلمة مرور",
            "PIN غير صحيح",
        ),
    ] {
        let mut d = Dialogs {
            owner: person(true),
            ..Dialogs::default()
        };
        d.ask(1, question(), 0);
        let (targets, names, field_first) = seen("owner", &d, Target::Password, lang);
        assert_eq!(targets, fields, "{lang}");
        assert!(field_first, "{lang}");
        let has = |names: &[String], text: &str| names.iter().any(|n| n.contains(text));
        assert!(has(&names, title) && has(&names, pin), "{lang}: {names:?}");
        assert!(!has(&names, "dialog.") && !has(&names, wrong), "{names:?}");
        // a wrong one says so, in the words for a PIN
        d.wrong_until = Some(5_000);
        let (_, names, _) = seen("owner-wrong", &d, Target::Deny, lang);
        assert!(has(&names, wrong), "{lang}: {names:?}");
        // somebody without a PIN is asked for the password they sign in with
        d.wrong_until = None;
        d.owner = person(false);
        let (_, names, _) = seen("owner-password", &d, Target::Password, lang);
        assert!(has(&names, password) && !has(&names, pin), "{names:?}");
        // nobody signed in: only "Cancel" is left
        d.owner = None;
        let (_, _, cancel_first) = seen("owner-nobody", &d, Target::Deny, lang);
        assert!(cancel_first, "{lang}");
    }
}
