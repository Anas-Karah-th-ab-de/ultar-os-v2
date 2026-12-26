//! What the approved boards ask of the phone's surfaces: every sheet from the bottom edge has its
//! mark, and the two cards of the home screen are equally high (board CompactHomeLow).

mod common;

use common::*;
use ultar_bus::messages::model::{Fit, ModelState, Pack};
use ultar_bus::messages::volumes_crypt::{AskDrivePassword, DriveSecret};
use ultar_dialog_core::{Dialogs, Question};
use ultar_mobile::model::{Screen, Window};
use ultar_mobile::MobileApp;
use ultar_ui::geom::Size;
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::{NodeId, Ui};
use ultar_ui::widgets::{BrickKind, Widget};
use ultar_ui::Lang;

const LANGS: [Lang; 3] = [Lang::Ar, Lang::De, Lang::En];

/// The sheet that asks for the password of a drive.
fn drive(purpose: DriveSecret, lang: Lang) -> Ui {
    let mut d = Dialogs::default();
    let question = AskDrivePassword {
        drive: "URLAUB".into(),
        purpose,
        ..AskDrivePassword::default()
    };
    d.ask(1, Question::DrivePassword(question), 0);
    let tr = ultar_mobile::i18n::translator(lang).unwrap();
    let env = PaintEnv::new(lang, ThemeKind::Dark);
    let mut ui = Ui::new(env, InputMode::Touch, PHONE, tr).unwrap();
    let built = ultar_mobile::dialog::build(&mut ui, &d, 0).unwrap();
    assert!(built.is_some());
    ui
}

/// The marks on the screen, each with the sheet it stands in.
fn marks(ui: &Ui) -> Vec<(NodeId, NodeId)> {
    let is_mark = |w: &Widget| matches!(w, Widget::Brick(b) if matches!(b.kind, BrickKind::Grip));
    let marks = nodes(ui).into_iter().filter(|(_, w)| is_mark(w));
    let within = |id| ui.parent(id).and_then(|row| ui.parent(row));
    marks
        .filter_map(|(id, _)| Some((id, within(id)?)))
        .collect()
}

/// One mark in the middle of the upper edge, above all that is written on the sheet.
fn has_its_mark(ui: &mut Ui, what: &str) {
    ui.layout();
    let [(mark, sheet)] = marks(ui)[..] else {
        panic!("{what}: {} marks", marks(ui).len());
    };
    let (mark, sheet) = (ui.rect(mark).unwrap(), ui.rect(sheet).unwrap());
    assert_eq!((mark.w, mark.h), (48.0, 4.0), "{what}");
    assert!(
        (mark.center().x - PHONE.w / 2.0).abs() < 0.6,
        "{what}: {mark:?}"
    );
    assert!(
        sheet.y < mark.y && mark.y < sheet.y + 24.0,
        "{what}: {mark:?}"
    );
    let drawn = drawn(ui);
    let on_it = drawn.texts.iter().filter(|t| t.area.y > sheet.y);
    let first = on_it.map(|t| t.area.y).fold(f32::MAX, f32::min);
    assert!(mark.bottom() < first, "{what}: under the title");
}

#[test]
fn every_sheet_from_the_bottom_edge_has_its_mark() {
    for lang in LANGS {
        for purpose in [DriveSecret::Open, DriveSecret::New] {
            has_its_mark(&mut drive(purpose, lang), "a system question");
        }
        let mut m = sample(false);
        m.windows = vec![Window {
            id: 1,
            app: "org.ultar.editor".into(),
            title: String::new(),
            minimized: false,
            focused: true,
            waiting: false,
        }];
        m.go(Screen::Mesh);
        has_its_mark(app(lang, ThemeKind::Dark, m).ui(), "the choice of a device");
        // (with no model installed the assistant is a sheet that offers one)
        let mut m = sample(false);
        let pack = Pack {
            id: "small".into(),
            tier: "klein".into(),
            size: 2_100_000_000,
            fit: Fit::Best,
            ..Pack::default()
        };
        m.status.assistant.set(ModelState {
            packs: vec![pack],
            ram_mb: 8192,
            free: 41_000_000_000,
            ..ModelState::default()
        });
        m.go(Screen::Helper);
        has_its_mark(app(lang, ThemeKind::Dark, m).ui(), "the assistant");
    }
}

/// The next appointment and the device, side by side: as high as the higher one, whatever they say.
#[test]
fn the_two_cards_of_the_home_screen_are_equally_high() {
    for lang in LANGS {
        for (w, h) in [
            (320.0, 640.0),
            (360.0, 640.0),
            (360.0, 760.0),
            (412.0, 915.0),
        ] {
            for battery in [true, false] {
                let mut m = sample(false);
                m.hardware.battery = battery;
                let look = ultar_mobile::Look::phone(lang, ThemeKind::Dark);
                let mut a = MobileApp::new(look, Size::new(w, h), m).unwrap();
                a.ui().layout();
                let ui = a.ui();
                let is_card = |(_, w): &(NodeId, Widget)| matches!(w, Widget::Card(_));
                let cards = nodes(ui).into_iter().filter(is_card);
                let cards: Vec<_> = cards.map(|(id, _)| ui.rect(id).unwrap()).take(2).collect();
                let what = format!("{lang} {w} × {h}, battery {battery}: {cards:?}");
                assert_eq!(cards.len(), 2, "{what}");
                assert!(
                    (cards[0].y, cards[0].h) == (cards[1].y, cards[1].h),
                    "{what}"
                );
                assert!((cards[0].w - cards[1].w).abs() < 1.0, "{what}");
            }
        }
    }
}
