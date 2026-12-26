//! `sysdialog.drive_password` on the phone (OFFEN-PLAN 9.9b): the password of an encrypted drive
//! as a sheet. One field to open a drive, two for a new password; a slip is said at the field it
//! is about; every button has a finger's size. And what a drive is called in the other questions.
//! With `ULTAR_MOBILE_OUT=<dir>` the pictures are written there.

use ultar_bus::messages::auth::Secret;
use ultar_bus::messages::bluetooth::{DeviceKind, PairConfirm, PairQuestion};
use ultar_bus::messages::sysdialog::{ActionSubject, AskConsent, Authenticate};
use ultar_bus::messages::volumes::{DriveKind, Mounted};
use ultar_bus::messages::volumes_crypt::{AskDrivePassword, DriveSecret};
use ultar_dialog_core::{Answer, DialogEffect, Dialogs, Question};
use ultar_mobile::dialog::{build, choose, Choice, DialogBuilt, DialogClick};
use ultar_ui::geom::Size;
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{size, InputMode, ThemeKind};
use ultar_ui::ui::Ui;
use ultar_ui::Lang;

const PHONE: Size = Size::new(360.0, 760.0);

fn ask(purpose: DriveSecret) -> Dialogs {
    ask_named(purpose, "")
}

fn ask_named(purpose: DriveSecret, name: &str) -> Dialogs {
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

fn sheet(d: &Dialogs, lang: Lang, theme: ThemeKind) -> (Ui, DialogBuilt) {
    let tr = ultar_mobile::i18n::translator(lang).unwrap();
    let mut ui = Ui::new(PaintEnv::new(lang, theme), InputMode::Touch, PHONE, tr).unwrap();
    let built = build(&mut ui, d, 0).unwrap().expect("a question is shown");
    ui.layout();
    (ui, built)
}

/// All that a screen reader says of the sheet.
fn said(d: &Dialogs, lang: Lang) -> String {
    let (mut ui, _) = sheet(d, lang, ThemeKind::Dark);
    let tree = ui.a11y_tree();
    let said = tree.iter().map(|n| n.describe(ui.translator()));
    said.collect::<Vec<_>>().join("\n")
}

fn picture(ui: &mut Ui, name: &str) {
    if let Some(dir) = std::env::var_os("ULTAR_MOBILE_OUT") {
        let canvas = ultar_ui::snapshot::render(ui).unwrap();
        let picture = ultar_ui::snapshot::Image::from_canvas(&canvas);
        std::fs::create_dir_all(&dir).unwrap();
        let file = std::path::Path::new(&dir).join(format!("{name}.png"));
        std::fs::write(file, picture.encode_png().unwrap()).unwrap();
    }
}

fn long(text: &str) -> Secret {
    Secret::new(text.into())
}

#[test]
fn the_sheet_asks_once_to_open_and_twice_for_a_new_password() {
    for lang in [Lang::De, Lang::En, Lang::Ar] {
        for purpose in [DriveSecret::Open, DriveSecret::Again, DriveSecret::New] {
            let mut d = ask(purpose);
            let new = purpose == DriveSecret::New;
            if new {
                assert_eq!(
                    d.submit_drive_password(long("lang genug"), &long("anders")),
                    []
                );
            }
            let (mut ui, built) = sheet(&d, lang, ThemeKind::Dark);
            let first = built.password.unwrap();
            assert_eq!(
                ui.focused(),
                Some(first),
                "{lang}: the person types at once"
            );
            assert_eq!(built.again.is_some(), new);
            assert_eq!(ui.error(first).is_some(), purpose == DriveSecret::Again);
            assert!(built.again.is_none_or(|n| ui.error(n).is_some()));
            let (yes, no) = (DialogClick::Authenticate, DialogClick::Safe);
            for click in [yes, no] {
                let r = ui.rect(built.node(click).unwrap()).unwrap();
                let inside = r.x >= 0.0 && r.x + r.w <= PHONE.w && r.y + r.h <= PHONE.h;
                assert!(
                    inside && r.h >= size::TARGET_TOUCH_MIN - 0.5,
                    "{lang} {r:?}"
                );
            }
            let tree = ui.a11y_tree();
            let says = tree.iter().map(|n| n.describe(ui.translator()));
            assert!(!says.into_iter().any(|t| t.contains("dialog.")), "{lang}");
            let name = match purpose {
                DriveSecret::New => "CompactDrivePassword",
                DriveSecret::Again => "CompactDriveUnlock",
                DriveSecret::Open => continue,
            };
            picture(&mut ui, &format!("{name}-{lang}"));
        }
    }
}

/// (as on the desktop: `ultar-desktop/tests/drive_question.rs`)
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
        for d in [ask_named(DriveSecret::Open, name), pairing] {
            let said = said(&d, Lang::Ar);
            let hidden = said.find(['\u{202E}', '\u{200B}', '\u{7}']);
            assert!(hidden.is_none() && said.contains(seen), "{said:?}");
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
                    let text = said(&d, lang);
                    assert!(text.contains(name), "{lang} {tool}: {text}");
                    assert!(!text.contains("usb0"), "{lang} {tool}: {text}");
                }
            }
        }
    }
}

#[test]
fn cancel_answers_nothing_and_unlock_takes_the_field() {
    let mut d = ask(DriveSecret::Open);
    assert_eq!(choose(&mut d, DialogClick::Authenticate, 0), Choice::Submit);
    assert!(d.current().is_some(), "the program takes the field first");
    let none = DialogEffect::Reply(1, Answer::DrivePassword(None));
    assert_eq!(
        choose(&mut d, DialogClick::Safe, 0),
        Choice::Effects(vec![none])
    );
    // a tap that belongs to another question does nothing here
    let mut d = ask(DriveSecret::Open);
    assert_eq!(
        choose(&mut d, DialogClick::Accept, 0),
        Choice::Effects(vec![])
    );
    let effects = d.submit_drive_password(long("offen"), &Secret::default());
    let answer = Answer::DrivePassword(Some(long("offen")));
    assert_eq!(effects, [DialogEffect::Reply(1, answer)]);
}
