//! What the window tests share: a stand-in service the test can look into, and the fingers.
#![allow(dead_code)]

use std::cell::RefCell;
use std::rc::Rc;
use ultar_bus::messages::volumes::{
    DriveKind, Ejected, FileSystem, Format, MountOutcome, Mounted, Space, VolumesState, INTERNAL,
};
use ultar_bus::messages::volumes_crypt::UnlockOutcome;
use ultar_bus::messages::volumes_disks::{ChangeDisk, ChangeOutcome, Disk};
use ultar_disks::app::{DisksApp, Target};
use ultar_disks::port::{Drives, Fake};
use ultar_i18n::Lang;
use ultar_ui::event::{Action, ActionKind};
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::Ui;
use ultar_ui::Size;

/// The fake, shared with the test so that it can see what was asked.
pub struct Shared(pub Rc<RefCell<Fake>>);

impl Drives for Shared {
    fn changed(&mut self) -> Option<VolumesState> {
        self.0.borrow_mut().changed()
    }
    fn ask_usage(&mut self) {
        self.0.borrow_mut().ask_usage();
    }
    fn usage(&mut self) -> Option<Option<Vec<Space>>> {
        self.0.borrow_mut().usage()
    }
    fn eject(&mut self, id: &str) -> Option<bool> {
        self.0.borrow_mut().eject(id)
    }
    fn mount(&mut self, id: &str) -> MountOutcome {
        self.0.borrow_mut().mount(id)
    }
    fn unlock(&mut self, id: &str) -> UnlockOutcome {
        self.0.borrow_mut().unlock(id)
    }
    fn format(&mut self, request: &Format) -> bool {
        self.0.borrow_mut().format(request)
    }
    fn ask_disks(&mut self) {
        self.0.borrow_mut().ask_disks();
    }
    fn disks(&mut self) -> Option<Option<Vec<Disk>>> {
        self.0.borrow_mut().disks()
    }
    fn change(&mut self, wish: &ChangeDisk) -> ChangeOutcome {
        self.0.borrow_mut().change(wish)
    }
}

/// The request for the stick `sdb1` as the question sends it.
pub fn asked(label: &str, wipe: bool, fs: FileSystem) -> Format {
    Format {
        id: "sdb1".into(),
        label: label.into(),
        wipe,
        fs,
        encrypt: false,
    }
}

pub fn drive(id: &str, name: &str, internal: bool) -> Mounted {
    Mounted {
        id: id.into(),
        name: name.into(),
        label: name.into(),
        kind: match internal {
            true => DriveKind::Disk,
            false => DriveKind::Usb,
        },
        uri: format!("file:///media/{name}"),
        internal,
        read_only: internal,
        ..Mounted::default()
    }
}

/// A memory card the person ejected and left in.
pub fn card() -> Ejected {
    Ejected {
        id: "sdc1".into(),
        name: "CARD".into(),
        label: "CARD".into(),
        kind: DriveKind::Card,
        ..Ejected::default()
    }
}

pub fn state(mounted: Vec<Mounted>, ejected: Vec<Ejected>) -> VolumesState {
    VolumesState {
        mounted,
        ejected,
        ..VolumesState::default()
    }
}

pub fn space(id: &str, total: u64, free: u64) -> Space {
    Space {
        id: id.into(),
        total_bytes: total,
        free_bytes: free,
        ..Space::default()
    }
}

pub fn open(lang: Lang, size: Size) -> (DisksApp, Rc<RefCell<Fake>>) {
    open_with(lang, size, |fake| {
        fake.states.push_back(state(
            vec![
                drive("sdb1", "STICK", false),
                drive("kern:nvme0-2048", "Windows", true),
            ],
            vec![],
        ));
        fake.spaces = Some(vec![
            space(INTERNAL, 256 << 30, 100 << 30),
            space("sdb1", 32 << 30, 8 << 30),
        ]);
    })
}

/// The window on a stand-in service that `prepare` made ready.
pub fn open_with(
    lang: Lang,
    size: Size,
    prepare: impl FnOnce(&mut Fake),
) -> (DisksApp, Rc<RefCell<Fake>>) {
    let fake = Rc::new(RefCell::new(Fake::default()));
    prepare(&mut fake.borrow_mut());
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

/// Chooses option `i` of a radio group of the question.
pub fn choose(app: &mut DisksApp, target: Target, i: usize) {
    let node = app.button(&target).unwrap_or_else(|| panic!("{target:?}"));
    let kind = ActionKind::Selected(i);
    app.actions(vec![Action { node, kind }]).unwrap();
}

/// Types `text` as the new name.
pub fn name(app: &mut DisksApp, text: &str) {
    let node = app.button(&Target::Name).unwrap();
    app.ui.set_text(node, text).unwrap();
    let kind = ActionKind::TextChanged;
    app.actions(vec![Action { node, kind }]).unwrap();
}

pub fn press(app: &mut DisksApp, target: Target) {
    let node = app.button(&target).unwrap_or_else(|| panic!("{target:?}"));
    let kind = ActionKind::Activated;
    app.actions(vec![Action { node, kind }]).unwrap();
}

pub const WIDE: Size = Size::new(900.0, 600.0);

/// With `ULTAR_DISKS_SHOTS=<dir>`: the window as a picture.
pub fn shot(app: &mut DisksApp, file: &str) {
    if let Ok(dir) = std::env::var("ULTAR_DISKS_SHOTS") {
        let img = ultar_ui::snapshot::Image::from_canvas(
            &ultar_ui::snapshot::render(&mut app.ui).unwrap(),
        );
        let png = img.encode_png().unwrap();
        ultar_ui::snapshot::write_atomic(&std::path::Path::new(&dir).join(file), &png).unwrap();
    }
}
