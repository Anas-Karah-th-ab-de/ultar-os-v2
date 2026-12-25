//! Another device sees this phone's screen (remote view, OFFEN-PLAN 6.7): the pill says who
//! in every language and fits the screen, and it goes with the view; its button and "Stop" in
//! the quick settings end the view.

mod common;

use common::*;
use ultar_mobile::click::Click;
use ultar_mobile::model::{Mobile, Screen};
use ultar_mobile::view::{self, Part};
use ultar_mobile::Effect;
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::Ui;
use ultar_ui::{audit, Lang};

fn watched(who: Option<&str>) -> Mobile {
    let mut m = sample(false);
    m.status.signs.view.watched_by = who.map(str::to_owned);
    m
}

#[test]
fn the_pill_says_who_watches_and_fits_the_screen() {
    for lang in [Lang::Ar, Lang::En, Lang::De] {
        let env = PaintEnv::new(lang, ThemeKind::Dark);
        let tr = ultar_mobile::i18n::translator(lang).unwrap();
        let mut ui = Ui::new(env, InputMode::Touch, PHONE, tr).unwrap();
        let none = view::build(&mut ui, &watched(None), Part::Watched).unwrap();
        assert!(none.node(&Click::ViewStop).is_none(), "nobody watches");
        let long = watched(Some("Das Notebook im Arbeitszimmer oben links"));
        let built = view::build(&mut ui, &long, Part::Watched).unwrap();
        let size = ui.content_size();
        assert!(size.w > 100.0 && size.w <= PHONE.w, "{lang:?}: {size:?}");
        ui.set_size(size).unwrap();
        let (_, drawn) = audit::record(|| ultar_ui::snapshot::render(&mut ui).unwrap());
        let problems = audit::problems(&drawn);
        assert!(problems.is_empty(), "{lang:?}: {problems:?}");
        let says = |t: &audit::DrawnText| t.text.contains("Notebook");
        assert!(drawn.texts.iter().any(says), "{lang:?}");
        let stop = built.node(&Click::ViewStop).unwrap();
        assert!(ui.rect(stop).unwrap().h >= 44.0, "a finger hits it");
    }
}

#[test]
fn stop_in_the_quick_settings_ends_the_view() {
    let mut a = app(Lang::De, ThemeKind::Dark, watched(Some("Laptop")));
    a.model.go(Screen::Quick);
    a.rebuild().unwrap();
    assert_eq!(tap(&mut a, &Click::ViewStop), vec![Effect::ViewStop]);
    a.model.status.signs.view.watched_by = None;
    a.rebuild().unwrap();
    assert!(a.built().node(&Click::ViewStop).is_none());
}
