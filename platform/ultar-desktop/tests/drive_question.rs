//! `sysdialog.drive_password` (OFFEN-PLAN 9.9b): the password of an encrypted drive. One field to
//! open a drive, two for a new password; what is wrong is said at the field it is about, the
//! person types on at once, and what was typed never stands readable in the dialog. And what a
//! drive is called in the other questions. With
//! `ULTAR_SHOTS_DIR=<dir>` the pictures are written there.

use ultar_bus::messages::auth::Secret;
use ultar_bus::messages::bluetooth::{DeviceKind, PairConfirm, PairQuestion};
use ultar_bus::messages::sysdialog::{ActionSubject, AskConsent, Authenticate};
use ultar_bus::messages::volumes::{DriveKind, Mounted};
use ultar_bus::messages::volumes_crypt::{AskDrivePassword, DriveSecret};
use ultar_desktop::dialog::view::{build, frame_title};
use ultar_desktop::dialog::{Answer, DialogEffect, Dialogs, DriveProblem, Question};
use ultar_desktop::view::{Look, Target, View};
use ultar_i18n::Lang;
use ultar_ui::event::{Event, Key, Modifiers};
use ultar_ui::tokens::ThemeKind;

const LANGS: [Lang; 3] = [Lang::De, Lang::En, Lang::Ar];

fn ask(purpose: DriveSecret, name: &str) -> Dialogs {
    let mut d = Dialogs::default();
    let question = AskDrivePassword {
        drive: name.into(),
        purpose,
        kind: DriveKind::Usb,
        size_bytes: 64 << 30,
    };
    d.ask(1, Question::DrivePassword(question), 0);
    d
}

fn shown(d: &Dialogs, lang: Lang, theme: ThemeKind) -> View {
    let tr = ultar_desktop::i18n::translator(lang).unwrap();
    assert!(
        !frame_title(d, &tr).is_empty(),
        "the frame names the system"
    );
    let mut view = build(d, 0, Look::new(lang, theme), &tr).unwrap().unwrap();
    view.ui.layout();
    view
}

/// All that a screen reader says of the dialog.
fn said(view: &mut View) -> String {
    let tree = view.ui.a11y_tree();
    let lines = tree.iter().map(|n| n.describe(view.ui.translator()));
    let all: Vec<String> = lines.collect();
    all.join("\n").replace(['\u{2068}', '\u{2069}'], "")
}

fn typed(view: &mut View, text: &str) {
    for c in text.chars() {
        view.ui.handle(Event::Key {
            key: Key::Char(c),
            modifiers: Modifiers::default(),
        });
    }
}

fn picture(view: &mut View, name: &str) {
    if let Some(dir) = std::env::var_os("ULTAR_SHOTS_DIR") {
        let canvas = ultar_ui::snapshot::render(&mut view.ui).unwrap();
        let picture = ultar_ui::snapshot::Image::from_canvas(&canvas);
        std::fs::create_dir_all(&dir).unwrap();
        let file = std::path::Path::new(&dir).join(format!("{name}.png"));
        std::fs::write(file, picture.encode_png().unwrap()).unwrap();
    }
}

#[test]
fn a_drive_is_opened_with_one_field_and_a_wrong_password_is_said_there() {
    for (lang, name, wrong) in [
        (Lang::De, "USB-Speicher 64,0 GB", "Falsches Kennwort."),
        (Lang::En, "USB drive 64.0 GB", "Wrong password."),
        (
            Lang::Ar,
            "ذاكرة USB بسعة 64.0 غيغابايت",
            "كلمة المرور غير صحيحة.",
        ),
    ] {
        let mut view = shown(&ask(DriveSecret::Open, ""), lang, ThemeKind::Dark);
        let text = said(&mut view);
        assert!(
            text.contains(name) && !text.contains(wrong),
            "{lang}: {text}"
        );
        assert!(!text.contains("dialog."), "{lang}: {text}");
        let field = view.node(&Target::Password).unwrap();
        assert_eq!(view.ui.focused(), Some(field), "the person types at once");
        assert!(view.node(&Target::PasswordAgain).is_none());
        typed(&mut view, "Sommer in Aleppo");
        assert_eq!(view.ui.text(field).unwrap(), "Sommer in Aleppo");
        assert!(
            !said(&mut view).contains("Sommer"),
            "{lang}: what was typed is hidden"
        );
        // the same question after a wrong password, for a drive with a name of its own
        let mut view = shown(&ask(DriveSecret::Again, "KINGSTON"), lang, ThemeKind::Dark);
        let field = view.node(&Target::Password).unwrap();
        assert!(view.ui.error(field).is_some());
        let text = said(&mut view);
        assert!(
            text.contains("KINGSTON") && text.contains(wrong),
            "{lang}: {text}"
        );
        picture(&mut view, &format!("SysDriveUnlock-{lang}"));
    }
}

#[test]
fn a_new_password_is_typed_twice_and_a_slip_is_said_at_its_field() {
    for lang in LANGS {
        let mut d = ask(DriveSecret::New, "");
        let fields = |view: &View| {
            let first = view.node(&Target::Password).unwrap();
            (first, view.node(&Target::PasswordAgain).unwrap())
        };
        let view = shown(&d, lang, ThemeKind::Light);
        let (first, again) = fields(&view);
        assert!(view.ui.error(first).is_none() && view.ui.error(again).is_none());
        // too short: at the first field
        d.submit_drive_password(Secret::new("kurz".into()), &Secret::new("kurz".into()));
        assert_eq!(d.drive_problem.map(|p| p.0), Some(DriveProblem::Short));
        let view = shown(&d, lang, ThemeKind::Light);
        let (first, again) = fields(&view);
        assert!(view.ui.error(first).is_some() && view.ui.error(again).is_none());
        assert_eq!(view.ui.focused(), Some(first));
        // different: at the second
        let long = |text: &str| Secret::new(text.into());
        d.submit_drive_password(long("lang genug"), &long("lang genuk"));
        let mut view = shown(&d, lang, ThemeKind::Light);
        let (first, again) = fields(&view);
        assert!(view.ui.error(first).is_none() && view.ui.error(again).is_some());
        picture(&mut view, &format!("SysDrivePassword-{lang}"));
        // both the same: the service gets it, nobody else
        let effects = d.submit_drive_password(long("lang genug"), &long("lang genug"));
        let answer = Answer::DrivePassword(Some(long("lang genug")));
        assert_eq!(effects, [DialogEffect::Reply(1, answer)]);
        assert!(d.current().is_none());
    }
}

/// (2026-12-26, in a virtual machine: the second password stood, as dots, behind the first.)
#[test]
fn tab_leads_from_the_new_password_to_its_repetition() {
    for lang in LANGS {
        let mut view = shown(&ask(DriveSecret::New, ""), lang, ThemeKind::Dark);
        typed(&mut view, "lang genug");
        view.ui.handle(Event::Key {
            key: Key::Tab,
            modifiers: Modifiers::default(),
        });
        typed(&mut view, "lang genug");
        for target in [Target::Password, Target::PasswordAgain] {
            let field = view.node(&target).unwrap();
            assert_eq!(view.ui.text(field), Ok("lang genug"), "{lang}");
        }
    }
}

/// The name of a drive or of a device comes from outside: a mark of direction, a blank without a
/// width and a control character are to be seen in the question, and an Arabic name is as it was.
#[test]
fn the_name_in_a_question_hides_nothing() {
    let strange = "FOTOS\u{202E}PYEK\u{200B}\u{7}";
    let seen = "FOTOS\u{FFFD}PYEK\u{FFFD}\u{FFFD}";
    for (name, seen) in [(strange, seen), ("قرص أنس", "قرص أنس")] {
        let mut pairing = Dialogs::default();
        let device = PairConfirm {
            device_name: name.into(),
            address: "AA:BB:CC:DD:EE:FF".into(),
            kind: DeviceKind::Other,
            question: PairQuestion::Consent,
        };
        pairing.ask(1, Question::BtPair(device), 0);
        for (lang, d) in LANGS.map(|l| (l, ask(DriveSecret::Open, name))) {
            for d in [&d, &pairing] {
                let text = said(&mut shown(d, lang, ThemeKind::Dark));
                let hidden = text.find(['\u{202E}', '\u{200B}', '\u{7}']);
                assert!(hidden.is_none() && text.contains(seen), "{lang}: {text:?}");
            }
        }
    }
}

/// A step of the helper on a drive, asked without a password and with an administrator's: `drive`
/// is what the drive service told of it, if it told already.
fn step(args: &[(&str, &str)], tool: &str, drive: Option<Mounted>) -> [Dialogs; 2] {
    let subject = ActionSubject::new(tool, args);
    let consent = Question::Consent(AskConsent {
        app_id: "org.ultar.helper".into(),
        app_name: "helper".into(),
        subject: subject.clone(),
        why: None,
    });
    let admin = Question::Authenticate(Authenticate {
        app_id: "org.ultar.helper".into(),
        app_name: "helper".into(),
        action: subject.text(),
        subject: Some(subject),
    });
    [consent, admin].map(|question| {
        let mut d = Dialogs::default();
        d.drives.mounted.extend(drive.clone());
        d.ask(1, question, 0);
        d
    })
}

/// The person reads the name of the stick, not the kernel's (`usb0-2048`); while nobody told of the
/// stick it is just a USB drive.
#[test]
fn a_step_on_a_drive_names_the_drive() {
    let stick = Mounted {
        id: "kern:usb0-2048".into(),
        uri: "file:///media/usb0-2048".into(),
        kind: DriveKind::Usb,
        label: "URLAUB".into(),
        ..Mounted::default()
    };
    let place = "files://removable/usb0-2048/Fotos/a.pdf";
    let file: &[(&str, &str)] = &[("place", place), ("page", "")];
    let eject: &[(&str, &str)] = &[("drive", "kern:usb0-2048")];
    for (lang, some) in [
        (Lang::De, "USB-Speicher"),
        (Lang::En, "USB drive"),
        (Lang::Ar, "ذاكرة USB"),
    ] {
        for (drive, name) in [(Some(stick.clone()), "URLAUB"), (None, some)] {
            for (tool, args) in [("file_open", file), ("eject", eject)] {
                for d in step(args, tool, drive.clone()) {
                    let text = said(&mut shown(&d, lang, ThemeKind::Dark));
                    assert!(text.contains(name), "{lang} {tool}: {text}");
                    assert!(!text.contains("usb0"), "{lang} {tool}: {text}");
                }
            }
        }
    }
}

#[test]
fn every_part_is_inside_the_dialog() {
    for lang in LANGS {
        for purpose in [DriveSecret::Open, DriveSecret::Again, DriveSecret::New] {
            // the longest name there is, with the marks a name may bring
            let name = "Ein sehr langer Name \u{202E}eines Laufwerks ".repeat(4);
            let view = shown(&ask(purpose, &name), lang, ThemeKind::Dark);
            let size = view.ui.size();
            for target in [
                Target::Password,
                Target::PasswordAgain,
                Target::Deny,
                Target::Confirm,
            ] {
                let Some(node) = view.node(&target) else {
                    assert_eq!(target, Target::PasswordAgain, "{lang}");
                    continue;
                };
                let r = view.ui.rect(node).unwrap();
                let inside = r.x >= 0.0 && r.x + r.w <= size.w && r.y + r.h <= size.h;
                assert!(inside, "{lang} {target:?}: {r:?} in {size:?}");
            }
        }
    }
}
