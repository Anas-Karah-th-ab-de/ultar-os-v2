//! The home screen with a full page of apps on phones of every height (OFFEN-PLAN 7.35 g): the
//! favourites row stands whole above the navigation bar and is tapped there, and the page has as
//! many rows as that leaves room for. Until 2026-12-25 the row lay under the bar on 360 × 760
//! and below the screen's edge on 360 × 820.

mod common;

use common::*;
use std::collections::BTreeSet;
use ultar_bus::messages::agent::{AgentState, Brain};
use ultar_bus::messages::agent_suggest::Suggestion;
use ultar_bus::{Text, TextArg};
use ultar_mobile::click::Click;
use ultar_mobile::i18n::translator_or_keys;
use ultar_mobile::model::apps::App;
use ultar_mobile::model::helper::propose;
use ultar_mobile::view::{self, metrics, Part};
use ultar_mobile::{Effect, Look, MobileApp};
use ultar_ui::geom::Size;
use ultar_ui::icon::IconId;
use ultar_ui::paint::PaintEnv;
use ultar_ui::tokens::{InputMode, ThemeKind};
use ultar_ui::ui::Ui;
use ultar_ui::Lang;

/// Height of the navigation bar.
const NAV: f32 = 44.0;

fn full(lang: Lang, size: Size, battery: bool) -> MobileApp {
    full_in(Look::phone(lang, ThemeKind::Dark), size, battery)
}

fn full_in(look: Look, size: Size, battery: bool) -> MobileApp {
    let mut m = sample(false);
    m.hardware.battery = battery;
    for i in 0..20 {
        let app = App::named(&format!("x.app{i}"), &format!("App {i}"), IconId::Apps);
        m.launcher.apps.push(app);
    }
    let mut a = MobileApp::new(look, size, m).unwrap();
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

/// With the largest text of the shell the row still stands above the bar, and a page has an app.
#[test]
fn the_favourites_row_stands_above_the_bar_with_large_text() {
    for lang in [Lang::Ar, Lang::De, Lang::En] {
        for (w, h) in [
            (360.0, 640.0),
            (320.0, 760.0),
            (360.0, 780.0),
            (412.0, 915.0),
        ] {
            let mut look = Look::phone(lang, ThemeKind::Dark);
            look.text_scale = ultar_mobile::look::MOST_TEXT;
            let mut a = full_in(look, Size::new(w, h), true);
            let dock = a.built().dock.unwrap();
            let dock = a.ui().rect(dock).unwrap();
            assert!(dock.bottom() <= h - NAV, "{lang:?} {w} × {h}: {dock:?}");
            assert!(!rows(&mut a).is_empty(), "{lang:?} {w} × {h}");
        }
    }
}

/// The home screen as a surface of its own, without the bars (how the shell shows it), has the
/// same rows as in one tree with them.
#[test]
fn the_page_has_the_same_rows_without_the_bars() {
    for h in [640.0, 720.0, 760.0, 820.0, 840.0, 915.0] {
        let whole = full(Lang::De, Size::new(360.0, h), true);
        let env = PaintEnv::new(Lang::De, ThemeKind::Dark);
        let size = Size::new(360.0, h - metrics::status() - metrics::nav());
        let tr = translator_or_keys(Lang::De);
        let mut own = Ui::new(env, InputMode::Touch, size, tr).unwrap();
        let built = view::build(&mut own, &whole.model, Part::Body).unwrap();
        assert_eq!(built.fit.per_page(), whole.per_page(), "{h}");
    }
}

/// A proposal of the assistant and a notice of the mesh stand above the navigation bar beside a
/// full page, their buttons are reached with a tap (until 2026-12-25 they lay under it).
#[test]
fn a_notice_beside_a_full_page_is_reached() {
    for lang in [Lang::Ar, Lang::De, Lang::En] {
        for h in [640.0, 720.0, 760.0, 820.0, 915.0] {
            let what = format!("{lang:?} {h}");
            let mut a = full(lang, Size::new(360.0, h), true);
            let alone = a.per_page();
            a.model.status.helper.state = Some(AgentState {
                brain: Brain::Local,
                ..AgentState::default()
            });
            let open = TextArg::Verbatim("files".into());
            let text = Text::key("agent.suggest.open_app").with(open);
            propose(&mut a.model, Suggestion { id: 7, text });
            a.rebuild().unwrap();
            a.ui().layout();
            let yes = Click::HelperProposal(7, true);
            let node = a.built().node(&yes).expect("the proposal's button");
            let rect = a.ui().rect(node).unwrap();
            assert!(rect.bottom() <= h - NAV, "{what}: {rect:?}");
            let dock = a.built().dock.unwrap();
            let dock = a.ui().rect(dock).unwrap();
            assert!(dock.bottom() <= rect.y, "{what}: the favourites {dock:?}");
            assert_eq!(rows(&mut a).len() * 4, a.per_page(), "{what}");
            assert!(a.per_page() <= alone, "{what}");
            let sent = tap_at(&mut a, rect.center());
            assert!(!sent.is_empty(), "{what}: the answer is sent");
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
