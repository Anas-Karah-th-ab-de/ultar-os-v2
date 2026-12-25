//! The home screen with a full page of apps on phones of every height (OFFEN-PLAN 7.35 g): the
//! favourites row stands whole above the navigation bar and is tapped there, and the page has as
//! many rows as that leaves room for. Until 2026-12-25 the row lay under the bar on 360 × 760
//! and below the screen's edge on 360 × 820.

mod common;

use common::*;
use std::collections::BTreeSet;
use ultar_bus::{Text, TextArg};
use ultar_mobile::click::Click;
use ultar_mobile::model::apps::App;
use ultar_mobile::{Effect, Look, MobileApp};
use ultar_ui::geom::Size;
use ultar_ui::icon::IconId;
use ultar_ui::tokens::ThemeKind;
use ultar_ui::Lang;

/// Height of the navigation bar.
const NAV: f32 = 44.0;

fn full(lang: Lang, size: Size, battery: bool) -> MobileApp {
    let mut m = sample(false);
    m.hardware.battery = battery;
    for i in 0..20 {
        let app = App::named(&format!("x.app{i}"), &format!("App {i}"), IconId::Apps);
        m.launcher.apps.push(app);
    }
    let mut a = MobileApp::new(Look::phone(lang, ThemeKind::Dark), size, m).unwrap();
    a.ui().layout();
    a
}

/// The rows of apps above the favourites row, by where they begin.
fn rows(a: &mut MobileApp) -> Vec<f32> {
    let dock = a.built().dock.unwrap();
    let dock = a.ui().rect(dock).unwrap();
    let is_cell = |c: &Click| matches!(c, Click::App(_) | Click::Folder(_));
    let clicks = a.built().clicks.iter().filter(|(_, c)| is_cell(c));
    let cells: Vec<_> = clicks.map(|(node, _)| *node).collect();
    let rects = cells.iter().filter_map(|c| a.ui().rect(*c));
    let above: Vec<_> = rects.filter(|r| r.y < dock.y).collect();
    let tops: BTreeSet<i32> = above.iter().map(|r| r.y.round() as i32).collect();
    assert!(above.iter().all(|r| r.bottom() <= dock.y), "under the row");
    tops.into_iter().map(|y| y as f32).collect()
}

#[test]
fn the_favourites_row_stands_above_the_navigation_bar_on_every_phone() {
    // (the rows a page has on a phone with a battery)
    let phones = [
        (360.0, 640.0, 1),
        (360.0, 680.0, 2),
        (360.0, 720.0, 2),
        (320.0, 760.0, 3),
        (360.0, 760.0, 3),
        (360.0, 780.0, 3),
        (360.0, 800.0, 3),
        (360.0, 820.0, 3),
        (360.0, 840.0, 4),
        (412.0, 915.0, 4),
        (430.0, 932.0, 4),
    ];
    for lang in [Lang::Ar, Lang::De, Lang::En] {
        for (w, h, wanted) in phones {
            for battery in [true, false] {
                let what = format!("{lang:?} {w} × {h}, battery {battery}");
                let mut a = full(lang, Size::new(w, h), battery);
                let dock = a.built().dock.unwrap();
                let dock = a.ui().rect(dock).unwrap();
                assert!(dock.bottom() <= h - NAV, "{what}: {dock:?}");
                let shown = rows(&mut a).len();
                assert_eq!(shown * 4, a.per_page(), "{what}");
                if battery {
                    assert_eq!(shown, wanted, "{what}");
                } else {
                    assert!(shown >= wanted, "{what}: {shown}");
                }
                // a favourite is reached with a tap, not the bar above it
                let first = a.model.dock_apps()[0].id.clone();
                let node = a.built().clicks.iter().rev();
                let is_it = |(_, c): &&(_, Click)| *c == Click::App(first.clone());
                let node = node.clone().find(is_it).unwrap().0;
                let at = a.ui().rect(node).unwrap().center();
                assert_eq!(tap_at(&mut a, at), [Effect::Launch(first)], "{what}");
            }
        }
    }
}

/// A notice above the bar is seen whole and answered there on every phone, and the apps keep
/// their places: the two cards make room for it. Until 2026-12-25 the home screen pushed it below
/// the screen's edge on every phone with a full page.
#[test]
fn a_notice_stands_above_the_navigation_bar_and_takes_no_app_away() {
    let phones = [(360.0, 640.0), (360.0, 760.0), (360.0, 820.0), (412.0, 915.0)];
    let text = Text::key("agent.suggest.start_usual");
    let text = text.with(TextArg::Verbatim("Arbeit am Morgen".into()));
    for lang in [Lang::Ar, Lang::De, Lang::En] {
        for (w, h) in phones {
            let what = format!("{lang:?} {w} × {h}");
            let mut a = full(lang, Size::new(w, h), true);
            let apps = a.per_page();
            a.model.status.helper.proposed = Some((7, text.clone()));
            a.rebuild().unwrap();
            assert_eq!(a.per_page(), apps, "{what}");
            let dock = a.built().dock.unwrap();
            let dock = a.ui().rect(dock).unwrap().bottom();
            for yes in [true, false] {
                let node = a.built().node(&Click::HelperProposal(yes)).unwrap();
                let at = a.ui().rect(node).unwrap();
                assert!(at.y >= dock && at.bottom() <= h - NAV, "{what}: {at:?}");
            }
            dump(&mut a, &format!("home-notice-{lang:?}-{w}x{h}"));
            let yes = a.built().node(&Click::HelperProposal(true)).unwrap();
            let at = a.ui().rect(yes).unwrap().center();
            assert_eq!(tap_at(&mut a, at), [Effect::AnswerProposal(7, true)]);
            assert!(a.built().beside.cards.is_some(), "{what}: the cards are back");
            assert_eq!(a.per_page(), apps, "{what}");
        }
    }
}

/// Every app is on one of the pages, whatever the rows are, and a page turned back is the same.
#[test]
fn the_pages_hold_every_app_on_a_low_phone() {
    let mut a = full(Lang::Ar, Size::new(360.0, 640.0), true);
    let all = a.model.grid_items().len();
    let pages = a.model.page_count(a.per_page());
    assert_eq!(pages, all.div_ceil(4));
    let mut seen = 0;
    for page in 0..pages {
        tap(&mut a, &Click::Page(page));
        assert_eq!(a.model.launcher.page, page);
        let cells = a.built().clicks.iter();
        let cells = cells.filter(|(_, c)| matches!(c, Click::App(_) | Click::Folder(_)));
        seen += cells.count() - a.model.dock_apps().len();
    }
    assert_eq!(seen, all);
}

/// Pictures of the full home screen on low phones (`ULTAR_MOBILE_OUT=<folder>`).
#[test]
fn pictures_of_low_phones() {
    for (lang, name) in [(Lang::Ar, "ar"), (Lang::De, "de"), (Lang::En, "en")] {
        for h in [640.0, 760.0, 820.0] {
            let mut a = full(lang, Size::new(360.0, h), true);
            dump(&mut a, &format!("home-full-{name}-360x{h}"));
        }
    }
}
