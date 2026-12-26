//! The sheets of the bar on the screen they have (found at the device, 26.12.2026): with six long
//! notifications the calendar sheet was higher than the screen; it lay over the bar, squeezed into
//! the room there is, and a click on "Do it" went elsewhere. Now a sheet ends below the top of the
//! screen, and what is too much for it scrolls: the notifications, the appointments, a long answer
//! of the helper, any other sheet as a whole.

mod common;

use common::*;
use ultar_bus::messages::agent::{Answer, Brain};
use ultar_bus::messages::calendar::DayEvent;
use ultar_bus::messages::net::{NetState, NetworkInfo, WifiSecurity};
use ultar_bus::messages::notify::{Body, Post, Posted};
use ultar_bus::{Text, TextArg};
use ultar_desktop::model::{Desktop, Open, QuickPage, Shape};
use ultar_desktop::shell::Outcome;
use ultar_desktop::view::geometry::{SHADOW_BELOW, SHEET_BOTTOM, SHEET_END};
use ultar_desktop::view::Target;
use ultar_i18n::Lang;
use ultar_ui::event::Event;
use ultar_ui::geom::{Point, Rect, Size};
use ultar_ui::tokens::{size, ThemeKind};

const SCREENS: [Size; 3] = [Size::new(1366.0, 768.0), SCREEN, Size::new(1920.0, 1080.0)];
const DAY: (u16, u8, u8) = (2026, 11, 22);

/// The open sheet with `notes` notifications of `lines` sentences and `events` appointments.
fn opened(lang: Lang, screen: Size, (notes, lines): (u64, usize), events: u64) -> Harness {
    let mut d: Desktop = board_desktop(lang, ThemeKind::Dark);
    for id in 1..=notes {
        let body = "One more sentence of a notification that says a lot. ".repeat(lines);
        d.notes.add(Posted {
            id,
            timestamp_ms: BOARD_MS,
            sender: "app.files".into(),
            post: Post {
                urgency: Default::default(),
                category: Default::default(),
                app_id: format!("org.ultar.app{}", id % 2),
                title: ultar_bus::Text::key("desk.cal.notes"),
                body: Body::Verbatim(body),
                actions: Vec::new(),
            },
            show: Default::default(),
        });
    }
    let mut h = Harness::shaped(d, lang, ThemeKind::Dark, Shape::default(), screen);
    h.click_bar(Target::Clock);
    let event = |id: u64| DayEvent {
        id,
        start_minute: 60 * id as u16,
        duration_minutes: 30,
        title: format!("Appointment {id}"),
    };
    h.shell.d.svc.day = Some((DAY, (1..=events).map(event).collect()));
    h.apply(Outcome::surfaces());
    h
}

/// Where the sheet's card stands on `screen`.
fn card(h: &Harness, screen: Size) -> Rect {
    let popup = h.popup.as_ref().expect("the sheet is open");
    // (its place is told from the bar's top edge; below the card its shadow has its room)
    let y = screen.h - size::BAR_HEIGHT + popup.offset.1 as f32 + popup.inset_top;
    let high = popup.size.h - popup.inset_top - SHADOW_BELOW.points();
    Rect::new(0.0, y, popup.size.w, high)
}

/// The place of `target` in the sheet's surface.
fn place(h: &mut Harness, target: &Target) -> Rect {
    let view = &mut h.popup.as_mut().expect("the sheet is open").view;
    let _ = view.ui.content_size();
    let node = view.node(target).unwrap_or_else(|| panic!("no {target:?}"));
    view.ui.rect(node).expect("laid out")
}

fn scroll(h: &mut Harness, at: Rect, lines: f32) {
    let pos = Point::new(at.x + at.w / 2.0, at.y + at.h / 2.0);
    let view = &mut h.popup.as_mut().expect("the sheet is open").view;
    view.ui.handle(Event::Scroll { pos, lines });
}

#[test]
fn a_full_sheet_ends_below_the_top_of_the_screen_and_scrolls() {
    for lang in [Lang::Ar, Lang::De] {
        for screen in SCREENS {
            let mut h = opened(lang, screen, (8, 6), 14);
            let card = card(&h, screen);
            let what = format!("{lang:?} {screen:?}: {card:?}");
            assert!(card.y >= SHEET_END.points(), "above the screen, {what}");
            let bottom = screen.h - SHEET_BOTTOM;
            assert!((card.bottom() - bottom).abs() <= 1.0, "bar, {what}");
            let end = h.popup.as_ref().unwrap().inset_top + card.h;
            // "Clear all" stays; the oldest notification and the last appointment are scrolled to
            let clear = place(&mut h, &Target::ClearAll);
            for (first, last) in [
                (Target::Dismiss(8), Target::Dismiss(1)),
                (Target::Event(1), Target::Event(14)),
            ] {
                assert!(place(&mut h, &last).bottom() > end, "{last:?}, {what}");
                let at = place(&mut h, &first);
                scroll(&mut h, at, 500.0);
                let seen = place(&mut h, &last);
                assert!(seen.bottom() < end && seen.y > 0.0, "{seen:?}, {what}");
            }
            assert_eq!(place(&mut h, &Target::ClearAll), clear, "{what}");
        }
    }
}

#[test]
fn a_few_stand_there_whole_in_a_sheet_as_high_as_they_are() {
    let mut h = opened(Lang::De, SCREEN, (2, 1), 2);
    let two = card(&h, SCREEN);
    let first = place(&mut h, &Target::Dismiss(2));
    scroll(&mut h, first, 500.0);
    assert_eq!(
        place(&mut h, &Target::Dismiss(2)),
        first,
        "nothing to scroll"
    );
    let three = card(&opened(Lang::De, SCREEN, (6, 1), 2), SCREEN);
    assert!(
        two.y > SHEET_END.points() && three.h > two.h,
        "{two:?} {three:?}"
    );
}

/// The sheet `open` of `d` on `screen` with text as large as it gets.
fn large(mut d: Desktop, open: Open, screen: Size) -> Harness {
    d.open = open;
    let mut h = Harness::shaped(d, Lang::De, ThemeKind::Dark, Shape::default(), screen);
    h.look = h.look.with_access(false, true);
    h.apply(Outcome::surfaces());
    h
}

#[test]
fn a_page_with_too_much_for_the_screen_scrolls_as_a_whole() {
    for screen in SCREENS {
        let mut d = board_desktop(Lang::De, ThemeKind::Dark);
        let network = |n: u8| NetworkInfo {
            ssid: format!("Network {n:02}"),
            bssid: format!("aa:bb:cc:dd:ee:{n:02x}"),
            signal_percent: 90 - n,
            frequency_mhz: 5180,
            security: WifiSecurity::Wpa2Personal,
            known: false,
            joinable: true,
            connected: false,
        };
        d.svc.wifi.set_networks((0..40).map(network).collect());
        d.svc.net = Some(NetState {
            wifi_present: true,
            wifi_on: true,
            networks_supported: true,
            ..NetState::default()
        });
        d.presence.net_service = true;
        let mut h = large(d, Open::Quick(QuickPage::Wifi), screen);
        let card = card(&h, screen);
        assert!(card.y >= SHEET_END.points() && card.h > 300.0, "{card:?}");
        let end = h.popup.as_ref().unwrap().inset_top + card.h;
        let last = Target::WifiSettings;
        assert!(place(&mut h, &last).bottom() > end, "{screen:?}");
        let middle = Rect::new(0.0, end / 2.0, h.popup.as_ref().unwrap().size.w, 1.0);
        scroll(&mut h, middle, 500.0);
        assert!(place(&mut h, &last).bottom() < end, "{screen:?}");
    }
}

#[test]
fn a_long_answer_scrolls_and_the_field_stays_below_it() {
    for screen in SCREENS {
        let mut d = board_desktop(Lang::De, ThemeKind::Dark);
        d.overview.sources.helper = true;
        let helper = &mut d.overview.helper;
        helper.brain = Some(Brain::Local);
        helper.ask("Tell me all of it");
        let said = "One more sentence of an answer that goes on and on. ".repeat(80);
        let answer = Answer {
            text: Text::key("agent.says").with(TextArg::Verbatim(said)),
            brain: Brain::Local,
            steps: Vec::new(),
        };
        assert!(helper.answer("Tell me all of it", answer));
        let mut h = large(d, Open::Helper, screen);
        let card = card(&h, screen);
        assert!(card.y >= SHEET_END.points(), "{screen:?}: {card:?}");
        let end = h.popup.as_ref().unwrap().inset_top + card.h;
        let field = place(&mut h, &Target::HelperSend);
        assert!(field.bottom() < end, "{field:?} {end}");
        // the answer scrolls, the field stands still
        let above = Rect::new(0.0, end / 2.0, h.popup.as_ref().unwrap().size.w, 1.0);
        let at = Point::new(above.w / 2.0, above.y);
        let view = &mut h.popup.as_mut().expect("the sheet is open").view;
        let moved = view.ui.handle(Event::Scroll {
            pos: at,
            lines: 3.0,
        });
        assert!(moved.consumed, "the answer scrolls, {screen:?}");
        assert_eq!(place(&mut h, &Target::HelperSend), field);
    }
}
