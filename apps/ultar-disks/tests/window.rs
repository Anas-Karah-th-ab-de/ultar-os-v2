//! The drives window on a stand-in service: what is shown, ejecting, and that a drive is
//! formatted only after the question – and a built-in disk never.
#![allow(clippy::unwrap_used)]

use std::cell::RefCell;
use std::rc::Rc;
use ultar_bus::messages::volumes::{Mounted, Space, INTERNAL};
use ultar_disks::app::{DisksApp, Target};
use ultar_disks::port::{Drives, Fake};
use ultar_i18n::Lang;
use ultar_ui::event::{Action, ActionKind};
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::Ui;
use ultar_ui::Size;

/// The fake, shared with the test so that it can see what was asked.
struct Shared(Rc<RefCell<Fake>>);

impl Drives for Shared {
    fn changed(&mut self) -> Option<Vec<Mounted>> {
        self.0.borrow_mut().changed()
    }
    fn usage(&mut self) -> Option<Vec<Space>> {
        self.0.borrow_mut().usage()
    }
    fn eject(&mut self, id: &str) -> Option<bool> {
        self.0.borrow_mut().eject(id)
    }
    fn format(&mut self, id: &str, name: &str, wipe: bool) -> bool {
        self.0.borrow_mut().format(id, name, wipe)
    }
}

fn drive(id: &str, name: &str, internal: bool) -> Mounted {
    Mounted {
        id: id.into(),
        name: name.into(),
        uri: format!("file:///media/{name}"),
        internal,
        ..Mounted::default()
    }
}

fn space(id: &str, total: u64, free: u64) -> Space {
    Space {
        id: id.into(),
        name: String::new(),
        total_bytes: total,
        free_bytes: free,
    }
}

fn open(lang: Lang, size: Size) -> (DisksApp, Rc<RefCell<Fake>>) {
    let fake = Rc::new(RefCell::new(Fake::default()));
    fake.borrow_mut().states.push_back(vec![
        drive("sdb1", "STICK", false),
        drive("kern:nvme0-2048", "Windows", true),
    ]);
    fake.borrow_mut().spaces = Some(vec![
        space(INTERNAL, 256 << 30, 100 << 30),
        space("sdb1", 32 << 30, 8 << 30),
    ]);
    let ui = Ui::new(
        PaintEnv::new(lang, ThemeKind::Dark),
        InputMode::Pointer,
        size,
        ultar_disks::i18n::translator(lang),
    )
    .unwrap();
    let app = DisksApp::new(ui, Box::new(Shared(fake.clone()))).unwrap();
    (app, fake)
}

fn press(app: &mut DisksApp, target: Target) {
    let node = app.button(&target).unwrap_or_else(|| panic!("{target:?}"));
    let kind = ActionKind::Activated;
    app.actions(vec![Action { node, kind }]).unwrap();
}

const WIDE: Size = Size::new(900.0, 600.0);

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
    press(&mut app, Target::Full);
    assert_eq!(
        fake.borrow().formatted,
        [("sdb1".to_owned(), "STICK".to_owned(), true)]
    );
    assert_eq!(app.notice().map(|n| n.0), Some("disks.notice.formatting"));
    assert_eq!(
        app.drives().len(),
        1,
        "the drive leaves the list until it is done"
    );
    // it comes back (empty) with the service's next list
    fake.borrow_mut()
        .states
        .push_back(vec![drive("sdb1", "STICK", false)]);
    assert!(app.poll().unwrap());
    press(&mut app, Target::Format("sdb1".into()));
    press(&mut app, Target::Quick);
    assert!(
        !fake.borrow().formatted[1].2,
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
    press(&mut app, Target::Quick);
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
fn every_button_is_inside_the_window_and_without_a_service_it_says_so() {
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
            Target::Quick,
            Target::Full,
        ];
        for target in targets {
            let r = app.ui.rect(app.button(&target).unwrap()).unwrap();
            assert!(
                r.x >= 0.0 && r.x + r.w <= size.w + 0.5 && r.y + r.h <= size.h + 0.5,
                "{lang:?} {target:?} {r:?}"
            );
        }
        if let Ok(dir) = std::env::var("ULTAR_DISKS_SHOTS") {
            let img = ultar_ui::snapshot::Image::from_canvas(
                &ultar_ui::snapshot::render(&mut app.ui).unwrap(),
            );
            let file = format!("disks-{}-{}.png", lang.code(), size.w as u32);
            let png = img.encode_png().unwrap();
            ultar_ui::snapshot::write_atomic(&std::path::Path::new(&dir).join(file), &png).unwrap();
        }
    }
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
    let full = app.button(&Target::Full).unwrap();
    app.ui.focus(full).unwrap();
    app.refresh().unwrap();
    let full = app.button(&Target::Full).unwrap();
    assert_eq!(app.ui.focused(), Some(full), "nothing changed");
    // the drive filled up meanwhile: the bar shows it, the focus stays where it was
    fake.borrow_mut().spaces = Some(vec![
        space(INTERNAL, 256 << 30, 100 << 30),
        space("sdb1", 32 << 30, 1 << 30),
    ]);
    app.refresh().unwrap();
    let full = app.button(&Target::Full).unwrap();
    assert_eq!(app.ui.focused(), Some(full), "new numbers");
    assert_eq!(app.asking(), Some("sdb1"), "the question is still open");
    assert_ne!(free(&mut app), before, "the new numbers are shown");
}
