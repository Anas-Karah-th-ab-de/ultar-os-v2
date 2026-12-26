//! The page "Disks" on a stand-in service (OFFEN-PLAN 9.9a, 9.9c, 9.13): what is shown of each disk,
//! that the system's own disk and start partitions offer nothing, and that every change is a wish
//! the service gets only after the question.
#![allow(clippy::unwrap_used)]

mod kit;

use kit::*;
use std::cell::RefCell;
use std::rc::Rc;
use ultar_bus::messages::volumes::{DriveKind, FileSystem, VolumesState};
use ultar_bus::messages::volumes_disks::{
    ChangeDisk, ChangeOutcome, Condition, Content, Disk, DiskChange, DiskWork, EraseWay, Health,
    PartRole, Reason, Slice, TableKind, WorkState,
};
use ultar_disks::app::{DisksApp, Target};
use ultar_disks::port::Fake;
use ultar_i18n::Lang;
use ultar_ui::event::{Action, ActionKind};
use ultar_ui::Size;

const MIB: u64 = 1 << 20;
const GIB: u64 = 1 << 30;
const NVME: &str = "nvme0n1";

fn slice(start: u64, size_bytes: u64, role: PartRole, name: &str, content: Content) -> Slice {
    Slice {
        start,
        size_bytes,
        role,
        name: name.into(),
        content,
        ..Slice::default()
    }
}

/// The testing device: another system on the built-in disk, Ultar OS on a stick, an old stick.
fn disks() -> Vec<Disk> {
    let files = PartRole::Files;
    let mut pictures = slice(GIB, 100 * GIB, files, "Bilder", Content::Ext4);
    (pictures.mounted, pictures.grow_to) = (true, 300 * GIB);
    let built_in = Disk {
        id: NVME.into(),
        kind: DriveKind::Disk,
        model: "Muster SSD 1TB".into(),
        size_bytes: 1_000 * GIB,
        table: TableKind::Gpt,
        slices: vec![
            slice(MIB, GIB - MIB, PartRole::Boot, "", Content::Fat),
            pictures,
            slice(101 * GIB, 200 * GIB, PartRole::Free, "", Content::Unknown),
            slice(301 * GIB, 600 * GIB, PartRole::Pool, "", Content::Unknown),
        ],
        health: Health {
            condition: Condition::Good,
            celsius: Some(41),
            worn_percent: Some(3),
            hours: Some(1234),
            written_bytes: Some(12 << 40),
            ..Health::default()
        },
        erase: vec![EraseWay::Blocks, EraseWay::Key, EraseWay::Overwrite],
        ..Disk::default()
    };
    let (ultar, unknown) = (PartRole::Ultar, Content::Unknown);
    let data = slice(MIB, 55 * GIB, ultar, "ultar-data", unknown);
    let own = Disk {
        id: "usb0".into(),
        kind: DriveKind::Usb,
        size_bytes: 57 * GIB,
        system: true,
        table: TableKind::Gpt,
        slices: vec![data],
        ..Disk::default()
    };
    let old = Disk {
        id: "usb1".into(),
        kind: DriveKind::Usb,
        size_bytes: 8 * GIB,
        table: TableKind::Mbr,
        slices: vec![slice(MIB, 8 * GIB - MIB, files, "", Content::Fat)],
        health: Health {
            condition: Condition::Failing,
            reasons: vec![Reason::ReadOnly, Reason::BadSectors],
            ..Health::default()
        },
        erase: vec![EraseWay::Overwrite],
        ..Disk::default()
    };
    vec![built_in, own, old]
}

/// The window with the page open and the three disks on it.
fn page(lang: Lang, size: Size) -> (DisksApp, Rc<RefCell<Fake>>) {
    let (mut app, fake) = open(lang, size);
    fake.borrow_mut().whole.list = Some(disks());
    choose(&mut app, Target::Page, 1);
    (app, fake)
}

fn menu(app: &mut DisksApp, start: u64, entry: u32) {
    let target = Target::Part(NVME.into(), start);
    press(app, target.clone());
    let node = app.button(&target).unwrap();
    let kind = ActionKind::MenuChosen(entry);
    app.actions(vec![Action { node, kind }]).unwrap();
}

fn typed(app: &mut DisksApp, target: Target, text: &str) {
    let node = app.button(&target).unwrap();
    app.ui.set_text(node, text).unwrap();
    let kind = ActionKind::TextChanged;
    app.actions(vec![Action { node, kind }]).unwrap();
}

/// Every text of the window, without the marks that keep a value's direction.
fn texts(app: &mut DisksApp) -> Vec<String> {
    let tree = app.ui.a11y_tree().into_iter();
    let tr = app.ui.translator();
    let labels = tree.flat_map(|n| [n.name, n.value]).flatten();
    let all = labels.map(|l| l.resolve(tr).into_owned());
    let bare = all.map(|t| t.replace(['\u{2068}', '\u{2069}'], ""));
    bare.collect()
}

fn wishes(fake: &Rc<RefCell<Fake>>) -> Vec<DiskChange> {
    let all = fake.borrow().whole.wishes.clone();
    all.into_iter().map(|w| w.what).collect()
}

#[test]
fn every_disk_is_shown_with_its_state_and_its_partitions() {
    for lang in [Lang::Ar, Lang::De, Lang::En] {
        let (mut app, _) = page(lang, WIDE);
        let shown = texts(&mut app);
        let raw = |t: &&String| t.contains('{') || t.contains("disks.");
        let raw: Vec<_> = shown.iter().filter(raw).collect();
        assert!(raw.is_empty(), "{lang:?}: {raw:?}");
        assert!(shown.iter().any(|t| t == "Muster SSD 1TB"));
    }
    let (mut app, _) = page(Lang::De, WIDE);
    let shown = texts(&mut app);
    for text in [
        "Zustand gut",
        "41 °C",
        "1.234 Betriebsstunden",
        "Startpartition",
        "1.023,0 MB · FAT",
        "Bilder",
        "100,0 GB · ext4 · eingehängt",
        "Freier Platz",
        "Logische Laufwerke",
        "Ultar OS läuft davon",
        "USB-Speicher 57,0 GB",
        "Der Datenträger kann jederzeit ausfallen",
        "Er lässt sich nur noch lesen.",
        "Alte Partitionstabelle (MBR): Zum Ändern den Datenträger neu einteilen.",
    ] {
        assert!(shown.iter().any(|t| t == text), "{text}: {shown:?}");
    }
    shot(&mut app, "disks-partitions-de.png");
    let (mut app, _) = page(Lang::Ar, Size::new(420.0, 860.0));
    shot(&mut app, "disks-partitions-ar-phone.png");
}

/// The disk the system runs from, a start partition and a disk with an old table offer nothing
/// that could destroy a system.
#[test]
fn what_is_not_to_be_changed_offers_nothing() {
    let (app, fake) = page(Lang::En, WIDE);
    let there = |t: Target| app.button(&t).is_some();
    let (own, old) = ("usb0".to_owned(), "usb1".to_owned());
    assert!(!there(Target::Table(own.clone())) && !there(Target::Wipe(own.clone())));
    assert!(!there(Target::Part(own, MIB)));
    assert!(there(Target::Table(old.clone())) && there(Target::Wipe(old.clone())));
    assert!(
        !there(Target::Part(old, MIB)),
        "an old table is only replaced"
    );
    let nvme = || NVME.to_owned();
    assert!(!there(Target::Part(nvme(), MIB)), "the start partition");
    assert!(there(Target::Part(nvme(), GIB)) && there(Target::Create(nvme(), 101 * GIB)));
    assert!(fake.borrow().whole.wishes.is_empty());
}

/// Board DisksCreate: the name, the size, the file system, a password.
#[test]
fn a_partition_is_made_in_free_room() {
    let (mut app, fake) = page(Lang::De, WIDE);
    let create = || Target::Create(NVME.into(), 101 * GIB);
    press(&mut app, create());
    assert!(app.change_state().is_some());
    press(&mut app, Target::Cancel);
    assert!(app.change_state().is_none() && wishes(&fake).is_empty());
    press(&mut app, create());
    assert_eq!(app.change_state().unwrap().name, "Dateien");
    // too much: said below the field, and the button waits
    typed(&mut app, Target::Size, "300");
    let (size, go) = (
        app.button(&Target::Size).unwrap(),
        app.button(&Target::Change).unwrap(),
    );
    assert!(app.ui.error(size).is_some() && app.ui.is_disabled(go));
    press(&mut app, Target::Change);
    assert!(wishes(&fake).is_empty());
    typed(&mut app, Target::Size, "1,5");
    assert!(app.ui.error(size).is_none() && !app.ui.is_disabled(go));
    typed(&mut app, Target::Name, "Musik");
    shot(&mut app, "disks-create-de.png");
    choose(&mut app, Target::FileSystem, 2);
    let node = app.button(&Target::Encrypt).unwrap();
    let kind = ActionKind::Toggled(true);
    app.actions(vec![Action { node, kind }]).unwrap();
    press(&mut app, Target::Change);
    let made = DiskChange::Create {
        start: 101 * GIB,
        size_bytes: 1536 * MIB,
        name: "Musik".into(),
        fs: FileSystem::Ext4,
        encrypt: true,
    };
    assert_eq!(wishes(&fake), [made]);
    assert!(app.change_state().is_none());
    assert_eq!(app.notice(), None, "the system dialog speaks");
}

/// The menu of a partition (`disks.part.menu`): another name, more room, or that it goes.
#[test]
fn a_partition_is_named_enlarged_and_deleted() {
    let (mut app, fake) = page(Lang::Ar, WIDE);
    menu(&mut app, GIB, 0);
    assert_eq!(app.change_state().unwrap().name, "Bilder");
    typed(&mut app, Target::Name, "صور");
    let node = app.button(&Target::Name).unwrap();
    let kind = ActionKind::Submitted;
    app.actions(vec![Action { node, kind }]).unwrap();
    menu(&mut app, GIB, 1);
    press(&mut app, Target::Change);
    menu(&mut app, GIB, 2);
    shot(&mut app, "disks-delete-ar.png");
    press(&mut app, Target::Change);
    let start = GIB;
    let want = [
        DiskChange::Rename {
            start,
            name: "صور".into(),
        },
        DiskChange::Grow {
            start,
            size_bytes: 300 * GIB,
        },
        DiskChange::Delete { start },
    ];
    assert_eq!(wishes(&fake), want);
}

/// Board DisksErase: the most thorough way first, each with what it does; and setting up anew.
#[test]
fn a_disk_is_erased_the_way_that_was_chosen() {
    let (mut app, fake) = page(Lang::En, WIDE);
    press(&mut app, Target::Wipe(NVME.into()));
    shot(&mut app, "disks-erase-en.png");
    press(&mut app, Target::Change);
    press(&mut app, Target::Wipe(NVME.into()));
    choose(&mut app, Target::Way, 1);
    press(&mut app, Target::Change);
    press(&mut app, Target::Wipe("usb1".into()));
    press(&mut app, Target::Change);
    press(&mut app, Target::Table("usb1".into()));
    press(&mut app, Target::Change);
    let all = fake.borrow().whole.wishes.clone();
    let wish = |disk: &str, what| ChangeDisk {
        disk: disk.into(),
        what,
    };
    let erase = |way| DiskChange::Erase { way };
    let want = [
        wish(NVME, erase(EraseWay::Blocks)),
        wish(NVME, erase(EraseWay::Key)),
        wish("usb1", erase(EraseWay::Overwrite)),
        wish("usb1", DiskChange::NewTable),
    ];
    assert_eq!(all, want);
}

/// While a change goes on its disk says how far it is and nothing else is offered; how it ended
/// is said for one that was asked for here.
#[test]
fn the_card_says_how_far_a_change_is_and_how_it_ended() {
    let (mut app, fake) = page(Lang::De, WIDE);
    let work = |state| VolumesState {
        work: Some(DiskWork {
            disk: NVME.into(),
            what: DiskChange::NewTable,
            state,
        }),
        ..VolumesState::default()
    };
    let says = |app: &mut DisksApp, state, text: &str| {
        fake.borrow_mut().states.push_back(work(state));
        app.poll().unwrap();
        texts(app).iter().any(|t| t == text)
    };
    // the end of somebody else's change is nothing new here
    let refused = "Nicht bestätigt: Es wurde nichts geändert.";
    assert!(!says(&mut app, WorkState::Refused, refused));
    press(&mut app, Target::Table(NVME.into()));
    press(&mut app, Target::Change);
    let asking = "Ein Verwalter wird nach seinem Kennwort gefragt.";
    assert!(says(&mut app, WorkState::Asking, asking));
    assert!(
        app.button(&Target::Table("usb1".into())).is_none(),
        "one thing at a time"
    );
    assert!(says(
        &mut app,
        WorkState::Running(40),
        "Wird geändert… 40 %"
    ));
    shot(&mut app, "disks-work-de.png");
    let open = "Nichts geändert: Eine seiner Dateien ist noch offen. Programme schließen und noch \
                einmal versuchen.";
    assert!(says(&mut app, WorkState::InUse, open));
    assert!(says(&mut app, WorkState::Refused, refused));
    assert!(app.button(&Target::Table("usb1".into())).is_some());
}

#[test]
fn a_wish_that_is_not_taken_is_explained() {
    let (mut app, fake) = page(Lang::En, WIDE);
    for (outcome, key) in [
        (ChangeOutcome::Busy, "disks.notice.change_busy"),
        (ChangeOutcome::System, "disks.notice.change_system"),
        (ChangeOutcome::Unknown, "disks.notice.change_gone"),
        (ChangeOutcome::Invalid, "disks.notice.change_invalid"),
        (
            ChangeOutcome::Unsupported,
            "disks.notice.change_unsupported",
        ),
    ] {
        fake.borrow_mut().whole.refuses = Some(outcome);
        press(&mut app, Target::Table(NVME.into()));
        press(&mut app, Target::Change);
        let said = app.notice().cloned().unwrap();
        assert_eq!(said, (key, "Muster SSD 1TB".to_owned()));
    }
    // the drives' page is as before, and the disks may be missing
    choose(&mut app, Target::Page, 0);
    assert!(app.button(&Target::Eject("sdb1".into())).is_some());
    fake.borrow_mut().whole.list = None;
    choose(&mut app, Target::Page, 1);
    assert!(app.button(&Target::Table(NVME.into())).is_none());
}

/// On a phone every question fits its screen: the buttons are inside it.
#[test]
fn the_questions_fit_a_phone() {
    let size = Size::new(400.0, 720.0);
    let (mut app, _) = page(Lang::De, size);
    for target in [
        Target::Create(NVME.into(), 101 * GIB),
        Target::Wipe(NVME.into()),
        Target::Table(NVME.into()),
    ] {
        press(&mut app, target.clone());
        app.ui.layout();
        for button in [Target::Cancel, Target::Change] {
            let node = app.button(&button).unwrap();
            let r = app.ui.rect(node).unwrap();
            let inside = r.x >= 0.0 && r.x + r.w <= size.w && r.y >= 0.0 && r.y + r.h <= size.h;
            assert!(inside, "{target:?} {button:?}: {r:?}");
        }
        press(&mut app, Target::Cancel);
    }
}
