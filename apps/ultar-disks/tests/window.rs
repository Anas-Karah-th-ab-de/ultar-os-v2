//! The drives window on a stand-in service: what is shown, ejecting and mounting again, and
//! that a drive is formatted only after the question – and a built-in disk never.
#![allow(clippy::unwrap_used)]

mod kit;

use kit::*;
use std::cell::RefCell;
use std::rc::Rc;
use ultar_bus::messages::volumes::{
    DriveKind, Ejected, FileSystem, Formatting, Mounted, VolumesState, INTERNAL,
};
use ultar_disks::app::{DisksApp, Target};
use ultar_disks::port::Fake;
use ultar_i18n::Lang;
use ultar_ui::canvas::{Canvas, PixelFormat};
use ultar_ui::event::{Event, PointerButton};
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::Ui;
use ultar_ui::{Point, Size};

#[test]
fn a_drive_is_formatted_only_after_the_question_and_a_built_in_disk_never() {
    let (mut app, fake) = open(Lang::En, WIDE);
    assert_eq!(app.drives().len(), 2);
    // the built-in disk has neither button
    for target in [
        Target::Eject("kern:nvme0-2048".into()),
        Target::Format("kern:nvme0-2048".into()),
    ] {
        assert!(app.button(&target).is_none(), "{target:?}");
    }
    press(&mut app, Target::Format("sdb1".into()));
    assert_eq!(app.asking(), Some("sdb1"));
    assert!(
        fake.borrow().formatted.is_empty(),
        "nothing happens before the answer"
    );
    press(&mut app, Target::Cancel);
    assert!(app.asking().is_none() && fake.borrow().formatted.is_empty());
    press(&mut app, Target::Format("sdb1".into()));
    choose(&mut app, Target::Erase, 1);
    press(&mut app, Target::Go);
    let erased = asked("STICK", true, FileSystem::ExFat);
    assert_eq!(fake.borrow().formatted, [erased]);
    assert_eq!(app.notice().map(|n| n.0), Some("disks.notice.formatting"));
    assert_eq!(
        app.drives().len(),
        1,
        "the drive leaves the list until it is done"
    );
    // it comes back (empty) with the service's next list
    fake.borrow_mut()
        .states
        .push_back(state(vec![drive("sdb1", "STICK", false)], vec![]));
    assert!(app.poll().unwrap());
    press(&mut app, Target::Format("sdb1".into()));
    press(&mut app, Target::Go);
    assert!(
        !fake.borrow().formatted[1].wipe,
        "format only does not overwrite everything"
    );
}

#[test]
fn ejecting_says_how_it_went() {
    let (mut app, fake) = open(Lang::En, WIDE);
    fake.borrow_mut().busy.push("sdb1".into());
    press(&mut app, Target::Eject("sdb1".into()));
    assert_eq!(app.notice().map(|n| n.0), Some("disks.notice.busy"));
    assert_eq!(app.drives().len(), 2);
    // a busy drive is not formatted either
    press(&mut app, Target::Format("sdb1".into()));
    press(&mut app, Target::Go);
    assert_eq!(app.notice().map(|n| n.0), Some("disks.notice.refused"));
    fake.borrow_mut().busy.clear();
    press(&mut app, Target::Eject("sdb1".into()));
    assert_eq!(fake.borrow().ejected, ["sdb1"]);
    assert_eq!(
        app.notice(),
        Some(&("disks.notice.ejected", "STICK".to_owned()))
    );
    assert_eq!(app.drives().len(), 1);
}

#[test]
fn every_button_is_inside_the_window() {
    for (lang, size) in [
        (Lang::Ar, Size::new(360.0, 640.0)),
        (Lang::De, Size::new(360.0, 640.0)),
        (Lang::En, WIDE),
    ] {
        let (mut app, _) = open(lang, size);
        press(&mut app, Target::Format("sdb1".into()));
        app.ui.layout();
        let targets = [
            Target::Eject("sdb1".into()),
            Target::Format("sdb1".into()),
            Target::Cancel,
            Target::Go,
            Target::Name,
            Target::FileSystem,
            Target::Erase,
            Target::Encrypt,
        ];
        for target in targets {
            let r = app.ui.rect(app.button(&target).unwrap()).unwrap();
            // the name and the choices scroll inside the question: only their width
            // must fit; the buttons stay on the screen
            let scrolls = matches!(
                target,
                Target::Name | Target::FileSystem | Target::Erase | Target::Encrypt
            );
            assert!(
                r.x >= 0.0 && r.x + r.w <= size.w + 0.5 && (scrolls || r.y + r.h <= size.h + 0.5),
                "{lang:?} {target:?} {r:?}"
            );
        }
        shot(
            &mut app,
            &format!("disks-{}-{}.png", lang.code(), size.w as u32),
        );
        // "Mount" of the ejected drive, where "Eject" was
        press(&mut app, Target::Cancel);
        press(&mut app, Target::Eject("sdb1".into()));
        app.ui.layout();
        let r = app
            .ui
            .rect(app.button(&Target::Mount("sdb1".into())).unwrap());
        let r = r.unwrap();
        assert!(
            r.x >= 0.0 && r.x + r.w <= size.w + 0.5 && r.y + r.h <= size.h + 0.5,
            "{lang:?} Mount {r:?}"
        );
        shot(
            &mut app,
            &format!("disks-{}-{}-ejected.png", lang.code(), size.w as u32),
        );
    }
}

/// As the program does it: the window the compositor opens on a screen of 1280 × 800 is lower
/// than the question; the button is pressed with the pointer, and every step is painted.
#[test]
fn the_question_opens_under_the_pointer_in_a_low_window() {
    let (w, h) = (768, 456);
    let (mut app, _) = open(Lang::En, Size::new(w as f32, h as f32));
    let mut canvas = Canvas::new(w, h, PixelFormat::Bgrx8).unwrap();
    app.ui.paint(&mut canvas);
    let button = app.button(&Target::Format("sdb1".into())).unwrap();
    let r = app.ui.rect(button).unwrap();
    let pos = Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0);
    let button = PointerButton::Primary;
    for event in [
        Event::PointerMove { pos },
        Event::PointerDown { pos, button },
        Event::PointerUp { pos, button },
    ] {
        let actions = app.ui.handle(event).actions;
        app.actions(actions).unwrap();
        app.ui.paint(&mut canvas);
    }
    assert_eq!(app.asking(), Some("sdb1"));
    assert_eq!(app.ui.focused(), app.button(&Target::Name));
    // what is lost is read without scrolling, right above the button that does it
    let go = app.ui.rect(app.button(&Target::Go).unwrap()).unwrap();
    assert!(go.y + go.h <= h as f32, "{go:?}");
    let lost = lost_line(&mut app).expect("the warning");
    assert!(lost.y > 0.0 && lost.y + lost.h <= go.y, "{lost:?} {go:?}");
    shot(&mut app, "disks-en-low.png");
    // a choice below: rolled there and chosen, it stays under the pointer
    let system = |app: &DisksApp| {
        let node = app.button(&Target::FileSystem).unwrap();
        app.ui.rect(node).unwrap()
    };
    let top = system(&app).y;
    let pos = Point::new(w as f32 / 2.0, h as f32 / 2.0);
    for _ in 0..3 {
        app.ui.handle(Event::Scroll { pos, lines: 3.0 });
    }
    app.ui.layout();
    let rolled = system(&app).y;
    assert!(rolled < top - 100.0, "{top} {rolled}");
    choose(&mut app, Target::FileSystem, 2);
    app.ui.layout();
    assert_eq!(system(&app).y, rolled);
}

/// Where the line stands that says what formatting deletes.
fn lost_line(app: &mut DisksApp) -> Option<ultar_ui::Rect> {
    let tree = app.ui.a11y_tree();
    let tr = app.ui.translator();
    let says = |l: &ultar_ui::widgets::Label| l.resolve(tr).contains("will be deleted");
    let node = tree.iter().find(|n| n.name.as_ref().is_some_and(says))?;
    app.ui.rect(node.id)
}

#[test]
fn without_a_service_the_window_says_so() {
    let ui = Ui::new(
        PaintEnv::new(Lang::En, ThemeKind::Dark),
        InputMode::Pointer,
        WIDE,
        ultar_disks::i18n::translator(Lang::En),
    )
    .unwrap();
    let app = DisksApp::new(ui, Box::new(Fake::default())).unwrap();
    assert!(app.drives().is_empty() && app.button(&Target::Cancel).is_none());
}

/// With eight drives on a phone the question before formatting the last one is still inside the
/// window (it stood below the cards and fell under the edge, OFFEN-PLAN 11.6).
#[test]
fn the_format_question_stays_inside_a_phone_with_many_drives() {
    let fake = Rc::new(RefCell::new(Fake::default()));
    let drives: Vec<Mounted> = (1..=8)
        .map(|i| drive(&format!("sd{i}1"), &format!("STICK {i}"), false))
        .collect();
    fake.borrow_mut().states.push_back(state(drives, vec![]));
    let size = Size::new(360.0, 640.0);
    let ui = Ui::new(
        PaintEnv::new(Lang::De, ThemeKind::Dark),
        InputMode::Pointer,
        size,
        ultar_disks::i18n::translator(Lang::De),
    )
    .unwrap();
    let mut app = DisksApp::new(ui, Box::new(Shared(fake.clone()))).unwrap();
    app.ui.layout();
    // counter-check: the last drive's own button lies below the edge (the window scrolls)
    let last = app
        .ui
        .rect(app.button(&Target::Format("sd81".into())).unwrap())
        .unwrap();
    assert!(last.y + last.h > size.h, "{last:?}");
    press(&mut app, Target::Format("sd81".into()));
    app.ui.layout();
    for target in [Target::Name, Target::Cancel, Target::Go] {
        let r = app.ui.rect(app.button(&target).unwrap()).unwrap();
        assert!(
            r.x >= 0.0 && r.x + r.w <= size.w + 0.5 && r.y >= 0.0 && r.y + r.h <= size.h + 0.5,
            "{target:?} {r:?}"
        );
    }
    assert_eq!(app.asking(), Some("sd81"));
}

/// The window asks the service every 10 seconds how full the drives are. Before, every such
/// turn built the whole window again and the keyboard focus was gone – a person on the
/// keyboard who had just reached "Erase completely" landed nowhere. Now the focus stays on
/// the same button, also when the numbers changed, and nothing is rebuilt when nothing did.
#[test]
fn the_regular_look_at_the_service_keeps_the_focus() {
    let (mut app, fake) = open(Lang::De, WIDE);
    let free = |app: &mut DisksApp| {
        let tree = app.ui.a11y_tree();
        let texts = tree.into_iter().filter_map(|n| n.name);
        let free = |l: &ultar_ui::widgets::Label| matches!(l, ultar_ui::widgets::Label::Key { key, .. } if key == "disks.free");
        texts.filter(free).collect::<Vec<_>>()
    };
    let before = free(&mut app);
    press(&mut app, Target::Format("sdb1".into()));
    let full = app.button(&Target::Go).unwrap();
    app.ui.focus(full).unwrap();
    app.refresh().unwrap();
    let full = app.button(&Target::Go).unwrap();
    assert_eq!(app.ui.focused(), Some(full), "nothing changed");
    // the drive filled up meanwhile: the bar shows it, the focus stays where it was
    fake.borrow_mut().spaces = Some(vec![
        space(INTERNAL, 256 << 30, 100 << 30),
        space("sdb1", 32 << 30, 1 << 30),
    ]);
    app.refresh().unwrap();
    let full = app.button(&Target::Go).unwrap();
    assert_eq!(app.ui.focused(), Some(full), "new numbers");
    assert_eq!(app.asking(), Some("sdb1"), "the question is still open");
    assert_ne!(free(&mut app), before, "the new numbers are shown");
}

/// After "Eject" the drive keeps its card, with "Mount" where "Eject" was (and the keyboard
/// focus moves there); "Mount" asks the service, says how it went, and the drive comes back
/// among the mounted ones with the service's next list.
#[test]
fn an_ejected_drive_is_mounted_again_from_its_card() {
    let (mut app, fake) = open(Lang::De, WIDE);
    // a card ejected before the window opened has "Mount" too
    let windows = drive("kern:nvme0-2048", "Windows", true);
    let mounted = vec![drive("sdb1", "STICK", false), windows.clone()];
    fake.borrow_mut()
        .states
        .push_back(state(mounted, vec![card()]));
    assert!(app.poll().unwrap());
    assert_eq!(app.ejected(), [card()]);
    assert!(app.button(&Target::Mount("sdc1".into())).is_some());
    let stick = Target::Eject("sdb1".into());
    app.ui.focus(app.button(&stick).unwrap()).unwrap();
    press(&mut app, stick.clone());
    let mount = Target::Mount("sdb1".into());
    let node = app.button(&mount).expect("Mount where Eject was");
    assert_eq!(app.ui.focused(), Some(node), "the focus follows to Mount");
    for gone in [stick, Target::Format("sdb1".into())] {
        assert!(app.button(&gone).is_none(), "{gone:?}");
    }
    let ids: Vec<_> = app.ejected().iter().map(|e| e.id.as_str()).collect();
    assert_eq!(ids, ["sdc1", "sdb1"]);
    // the service's list says the same: nothing changes
    let stick_ejected = Ejected {
        id: "sdb1".into(),
        name: "STICK".into(),
        label: "STICK".into(),
        kind: DriveKind::Usb,
        ..Ejected::default()
    };
    fake.borrow_mut().states.push_back(state(
        vec![windows.clone()],
        vec![card(), stick_ejected.clone()],
    ));
    assert!(app.poll().unwrap());
    assert!(app.button(&mount).is_some());
    // the kernel refuses: said so, the card stays
    fake.borrow_mut().unmountable.push("sdb1".into());
    press(&mut app, mount.clone());
    let failed = ("disks.notice.mount_failed", "STICK".to_owned());
    assert_eq!(app.notice(), Some(&failed));
    assert!(app.button(&mount).is_some() && fake.borrow().mounted.is_empty());
    // mounted again
    fake.borrow_mut().unmountable.clear();
    press(&mut app, mount.clone());
    assert_eq!(fake.borrow().mounted, ["sdb1"]);
    let done = ("disks.notice.mounted", "STICK".to_owned());
    assert_eq!(app.notice(), Some(&done));
    assert!(app.button(&mount).is_none());
    fake.borrow_mut().states.push_back(state(
        vec![drive("sdb1", "STICK", false), windows],
        vec![card()],
    ));
    assert!(app.poll().unwrap());
    assert!(app.button(&Target::Eject("sdb1".into())).is_some());
    assert_eq!(app.drives().len(), 2);
}

/// Board DisksFormat (OFFEN-PLAN 9.13): the name of the new file system (`disks.format.name`)
/// with its limit per file system, the file system (`disks.format.fs`), the way of erasing
/// (`disks.format.erase`), "Format" (`disks.format.go`) and "Cancel" (`disks.format.cancel`).
#[test]
fn the_format_question_takes_name_file_system_and_way() {
    let (mut app, fake) = open(Lang::Ar, WIDE);
    press(&mut app, Target::Format("sdb1".into()));
    let ask = app.ask_state().unwrap().clone();
    assert_eq!(
        (ask.name.as_str(), ask.fs, ask.wipe),
        ("STICK", FileSystem::ExFat, false)
    );
    // exFAT keeps 11 characters: a longer name is said under the field and "Format" waits
    name(&mut app, "صور الرحلة إلى حلب");
    let field = app.button(&Target::Name).unwrap();
    assert!(app.ui.error(field).is_some());
    press(&mut app, Target::Go);
    assert!(fake.borrow().formatted.is_empty() && app.asking().is_some());
    // ext4 keeps 16 bytes (8 Arabic letters): still too long; FAT32 refuses Arabic
    choose(&mut app, Target::FileSystem, 2);
    assert_eq!(app.ask_state().unwrap().fs, FileSystem::Ext4);
    name(&mut app, "صور");
    choose(&mut app, Target::FileSystem, 1);
    assert_eq!(
        app.ask_state().unwrap().name_error(),
        Some("disks.format.name_fat")
    );
    choose(&mut app, Target::FileSystem, 0);
    name(&mut app, "صور الرحلة");
    let field = app.button(&Target::Name).unwrap();
    assert!(app.ui.error(field).is_none());
    choose(&mut app, Target::Erase, 1);
    press(&mut app, Target::Go);
    let erased = asked("صور الرحلة", true, FileSystem::ExFat);
    assert_eq!(fake.borrow().formatted, [erased]);
    // "Cancel" writes nothing
    fake.borrow_mut()
        .states
        .push_back(state(vec![drive("sdb1", "STICK", false)], vec![]));
    app.poll().unwrap();
    press(&mut app, Target::Format("sdb1".into()));
    press(&mut app, Target::Cancel);
    assert_eq!(fake.borrow().formatted.len(), 1);
}

/// Board DisksFormatProgress: while the service formats, the window shows the per cent of
/// `volumes.state` in a dialog; "In the background" closes it, the format goes on.
#[test]
fn the_per_cent_of_a_running_format_and_in_the_background() {
    let (mut app, fake) = open(Lang::Ar, WIDE);
    press(&mut app, Target::Format("sdb1".into()));
    choose(&mut app, Target::Erase, 1);
    press(&mut app, Target::Go);
    assert_eq!(app.progress().map(|f| f.percent), Some(0), "at once");
    let running = |percent| VolumesState {
        mounted: vec![drive("kern:nvme0-2048", "Windows", true)],
        ejected: vec![],
        formatting: vec![Formatting {
            id: "sdb1".into(),
            label: "STICK".into(),
            fs: FileSystem::ExFat,
            wipe: true,
            percent,
        }],
        ..VolumesState::default()
    };
    fake.borrow_mut().states.push_back(running(64));
    assert!(app.poll().unwrap());
    assert_eq!(app.progress().map(|f| f.percent), Some(64));
    let texts: Vec<String> = app
        .ui
        .a11y_tree()
        .into_iter()
        .filter_map(|n| n.name)
        .map(|l| l.resolve(app.ui.translator()).to_string())
        .collect();
    assert!(
        texts.iter().any(|t| t.contains("64")),
        "the per cent is shown: {texts:?}"
    );
    shot(&mut app, "disks-format-progress-ar.png");
    press(&mut app, Target::Background);
    assert!(app.progress().is_none(), "the dialog is gone");
    fake.borrow_mut().states.push_back(running(80));
    app.poll().unwrap();
    assert!(app.progress().is_none(), "and stays gone for this format");
    assert_eq!(app.notice().map(|n| n.0), Some("disks.notice.formatting"));
    // done: the drive is back, nothing is running
    fake.borrow_mut()
        .states
        .push_back(state(vec![drive("sdb1", "STICK", false)], vec![]));
    app.poll().unwrap();
    assert!(app.progress().is_none() && app.drives().len() == 1);
    assert_eq!(app.notice(), None, "the window no longer says that it runs");
}

/// The only drive is formatted and nobody can measure it meanwhile: the window shows the per
/// cent. It said "no drives" instead, kept the list of the page before in mind and ended on it
/// (QEMU, 25.12.2026, a stick as slow as a real one).
#[test]
fn the_only_drive_is_shown_while_it_is_formatted() {
    let fake = Rc::new(RefCell::new(Fake::default()));
    let stick = drive("sdb1", "STICK", false);
    fake.borrow_mut()
        .states
        .push_back(state(vec![stick], vec![]));
    let ui = Ui::new(
        PaintEnv::new(Lang::En, ThemeKind::Dark),
        InputMode::Pointer,
        WIDE,
        ultar_disks::i18n::translator(Lang::En),
    )
    .unwrap();
    let mut app = DisksApp::new(ui, Box::new(Shared(fake.clone()))).unwrap();
    press(&mut app, Target::Format("sdb1".into()));
    press(&mut app, Target::Go);
    assert!(fake.borrow().spaces.is_none(), "nobody measures it");
    for _ in 0..2 {
        assert_eq!(app.progress().map(|f| f.percent), Some(0));
        assert!(app.button(&Target::Background).is_some());
        app.refresh().unwrap();
        app.rebuild().unwrap();
    }
    // pulled out meanwhile: the empty window, and the page again with the next drive
    for drives in [vec![], vec![drive("sdc1", "KARTE", false)]] {
        let shown = drives.len();
        fake.borrow_mut().states.push_back(state(drives, vec![]));
        assert!(app.poll().unwrap());
        assert!(app.button(&Target::Background).is_none());
        assert_eq!(app.drives().len(), shown);
    }
}

/// The name of a drive is what somebody wrote into it: nothing in it hides, in the list, in the
/// question before it is erased and in what the window says afterwards.
#[test]
fn the_name_of_a_drive_hides_nothing() {
    let strange = "FOTOS\u{202E}PYEK\u{200B}\u{7}";
    let seen = "FOTOS\u{FFFD}PYEK\u{FFFD}\u{FFFD}";
    for (name, seen) in [(strange, seen), ("قرص أنس", "قرص أنس")] {
        let (mut app, _) = open_with(Lang::De, WIDE, |fake| {
            let drives = vec![drive("sdb1", name, false)];
            fake.states.push_back(state(drives, vec![]));
        });
        let named = |app: &mut DisksApp, place: &str| {
            let tree = app.ui.a11y_tree();
            let said = tree.iter().map(|n| n.describe(app.ui.translator()));
            let said = said.collect::<Vec<_>>().join("\n");
            let hidden = said.find(['\u{202E}', '\u{200B}', '\u{7}']);
            assert!(hidden.is_none() && said.contains(seen), "{place}: {said:?}");
        };
        named(&mut app, "list");
        press(&mut app, Target::Format("sdb1".into()));
        named(&mut app, "question");
        press(&mut app, Target::Cancel);
        press(&mut app, Target::Eject("sdb1".into()));
        named(&mut app, "ejected");
    }
}

/// Every word of the question before a drive is erased is there whole, in each language: the name
/// of the slow way ended with "…" on its narrow card (QEMU, 26.12.2026).
#[test]
fn nothing_in_the_question_is_cut_short() {
    let screen = Size::new(1920.0, 1032.0);
    for (lang, size) in [Lang::Ar, Lang::De, Lang::En]
        .into_iter()
        .flat_map(|lang| [(lang, screen), (lang, WIDE)])
    {
        let (mut app, _) = open(lang, size);
        press(&mut app, Target::Format("sdb1".into()));
        let (_, seen) = ultar_ui::audit::record(|| ultar_ui::snapshot::render(&mut app.ui));
        assert!(seen.texts.iter().any(|t| t.text.contains("STICK")));
        let cut = seen.texts.iter().filter(|t| t.truncated);
        let cut: Vec<&str> = cut.map(|t| t.text.as_str()).collect();
        assert!(cut.is_empty(), "{lang:?} {size:?}: {cut:?}");
    }
}
