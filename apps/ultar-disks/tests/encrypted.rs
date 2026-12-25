//! Encrypted drives in the drives window (OFFEN-PLAN 9.9b, 9.6a): unlocking and formatting with
//! a password. The password itself never comes near this app.
#![allow(clippy::unwrap_used)]

mod kit;

use kit::*;
use ultar_bus::messages::volumes::{DriveKind, FileSystem, Format, VolumesState};
use ultar_bus::messages::volumes_crypt::Encrypted;
use ultar_disks::app::{DisksApp, Target};
use ultar_i18n::Lang;
use ultar_ui::event::{Action, ActionKind};
use ultar_ui::widgets::Label;

/// An encrypted stick that is closed and a partition of another system behind a password.
fn encrypted() -> Vec<Encrypted> {
    let stick = Encrypted {
        id: "kern:usb0-2048".into(),
        name: "usb0-2048".into(),
        internal: false,
        kind: DriveKind::Usb,
        size_bytes: 64 << 30,
        open: false,
    };
    let disk = Encrypted {
        id: "kern:nvme0n1-4096".into(),
        name: "nvme0n1-4096".into(),
        internal: true,
        kind: DriveKind::Disk,
        size_bytes: 500 << 30,
        open: false,
    };
    vec![stick, disk]
}

/// Board DisksLocked (OFFEN-PLAN 9.9b, 9.6a): an encrypted drive that is closed is opened with
/// "Unlock…" (`disks.unlock`, the system dialog asks for the password); a stick can be formatted
/// without knowing its password, a partition of a built-in disk not. Open, it is a drive like
/// every other, marked "encrypted".
#[test]
fn an_encrypted_drive_is_unlocked_from_its_card() {
    let (mut app, fake) = open(Lang::De, WIDE);
    let list = |encrypted| VolumesState {
        encrypted,
        ..state(vec![drive("sdb1", "STICK", false)], vec![])
    };
    fake.borrow_mut().states.push_back(list(encrypted()));
    assert!(app.poll().unwrap());
    assert_eq!(app.closed().count(), 2);
    let (stick, disk) = ("kern:usb0-2048", "kern:nvme0n1-4096");
    let button = |app: &DisksApp, t: Target| app.button(&t).is_some();
    assert!(button(&app, Target::Format(stick.into())));
    assert!(!button(&app, Target::Format(disk.into())));
    shot(&mut app, "disks-locked-de.png");
    press(&mut app, Target::Unlock(stick.into()));
    press(&mut app, Target::Unlock(disk.into()));
    assert_eq!(fake.borrow().unlocked, [stick, disk]);
    assert_eq!(app.notice(), None, "the system dialog speaks");
    fake.borrow_mut().busy.push(stick.into());
    press(&mut app, Target::Unlock(stick.into()));
    let (key, name) = app.notice().cloned().unwrap();
    assert_eq!(key, "disks.notice.unlock_busy");
    assert!(
        name.starts_with("USB-Speicher") && name.contains("64"),
        "{name}"
    );
    // open: its card has "Eject", and says that it is encrypted
    let mut open = encrypted();
    open[0].open = true;
    let mut now = list(open);
    now.mounted.push(drive(stick, "usb0-2048", false));
    fake.borrow_mut().states.push_back(now);
    assert!(app.poll().unwrap());
    assert!(button(&app, Target::Eject(stick.into())));
    assert!(!button(&app, Target::Unlock(stick.into())));
    let says = |app: &mut DisksApp, key: &str| {
        let names = app.ui.a11y_tree().into_iter().filter_map(|n| n.name);
        let wanted = app.ui.translator().t(key).into_owned();
        let texts = names.map(|l| l.resolve(app.ui.translator()).into_owned());
        texts.filter(|t| *t == wanted).count()
    };
    assert_eq!(says(&mut app, "disks.encrypted"), 2, "open and closed ones");
}

/// "Format…" with a password (`disks.format.encrypt`): the service is asked to encrypt, and the
/// window shows no progress before it begins; a drive that is encrypted is offered it again and
/// says that its key is destroyed.
#[test]
fn a_drive_is_formatted_with_a_password() {
    let (mut app, fake) = open(Lang::En, WIDE);
    press(&mut app, Target::Format("sdb1".into()));
    assert!(!app.ask_state().unwrap().encrypt, "only when wanted");
    let node = app.button(&Target::Encrypt).unwrap();
    let kind = ActionKind::Toggled(true);
    app.actions(vec![Action { node, kind }]).unwrap();
    press(&mut app, Target::Go);
    let sealed = Format {
        encrypt: true,
        ..asked("STICK", false, FileSystem::ExFat)
    };
    assert_eq!(fake.borrow().formatted, [sealed]);
    assert!(app.progress().is_none(), "the password is asked for first");
    assert_eq!(app.drives().len(), 2, "nothing happened to it yet");
    fake.borrow_mut().states.push_back(VolumesState {
        encrypted: encrypted(),
        ..VolumesState::default()
    });
    app.poll().unwrap();
    press(&mut app, Target::Format("kern:usb0-2048".into()));
    let ask = app.ask_state().unwrap().clone();
    assert!(ask.encrypt && ask.locked && ask.name.is_empty());
    let texts = app.ui.a11y_tree().into_iter().filter_map(|n| n.value);
    let lost = |l: &Label| matches!(l, Label::Key { key, .. } if key == "disks.format.key_lost");
    assert_eq!(texts.filter(lost).count(), 1);
    shot(&mut app, "disks-format-encrypt-en.png");
}
