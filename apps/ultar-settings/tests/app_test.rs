//! Sharing › "Test your application" (OFFEN-PLAN 5.16, draft board *SettingsAppTest*): the wish
//! goes to the service, which asks an administrator; the page follows the test, shows what was
//! found with its weight, and stops it.
mod common;
mod groups_world;
mod pages_world;

use common::*;
use pages_world::*;
use ultar_bus::messages::apptest::{
    End, Finding, JournalLine, Phase, Report, Started, TestState, Weight,
};
use ultar_bus::{Text, TextArg};
use ultar_i18n::Lang;
use ultar_settings::action::Act;
use ultar_settings::service::fake::Shared;
use ultar_settings::state::SubPage;
use ultar_settings::App;
use ultar_ui::widgets::{ButtonVariant, Widget};

const PAGE: Act = Act::OpenPage(SubPage::AppTest);

fn data(words: &str) -> TextArg {
    TextArg::Verbatim(words.into())
}

/// The report of a test that found something of every weight.
fn report() -> Report {
    let finding = |weight, place: &str, what: Text, advice: &str| Finding {
        weight,
        place: place.into(),
        what,
        advice: Text::key(&format!("apptest.advice.{advice}")),
    };
    let shop = "https://shop.example";
    let web = TextArg::Key("apptest.service.web".into());
    Report {
        at: 1_766_600_000,
        apps: vec!["shop.example (203.0.113.7) :443".into()],
        end: Some(End::Done),
        sent: 27,
        findings: vec![
            finding(
                Weight::High,
                &format!("{shop}/.env"),
                Text::key("apptest.found.exposed").with(data("/.env")),
                "exposed",
            ),
            finding(
                Weight::Medium,
                shop,
                Text::key("apptest.found.cookie")
                    .with(data("session"))
                    .with(data("HttpOnly, SameSite")),
                "cookie",
            ),
            finding(
                Weight::Low,
                shop,
                Text::key("apptest.found.version").with(data("nginx/1.25.3")),
                "version",
            ),
            finding(
                Weight::Info,
                "shop.example:443",
                Text::key("apptest.found.port").with(data("443")).with(web),
                "port",
            ),
        ],
        journal: vec![JournalLine {
            at_ms: 1_240,
            place: "shop.example:443".into(),
            decision: Text::key("apptest.went.allowed").with(data("203.0.113.7:443")),
        }],
    }
}

fn world(report: Report) -> Shared {
    let world = groups_world::world();
    world.borrow_mut().system.accounts.app_test.report = Some(report);
    world
}

fn page(world: &Shared, lang: Lang) -> App {
    let mut app = tall(world, lang, "sharing", 1500.0);
    press(&mut app, PAGE);
    app
}

/// The service says that the test is in `phase` now.
fn told(world: &Shared, app: &mut App, phase: Phase) {
    let state = TestState {
        phase,
        sent: 12,
        approved: 2_000,
        findings: 3,
    };
    world.borrow_mut().system.accounts.app_test.told = Some(state);
    app.poll().unwrap();
}

fn typed(app: &mut App, act: Act, words: &str) {
    let field = node(app, act);
    click(app, field);
    type_text(app, words);
}

#[test]
fn the_wish_goes_to_the_service_and_the_page_follows_the_test() {
    let world = world(Report::default());
    let mut app = page(&world, Lang::De);
    assert!(said(&mut app).contains("Nur für Anwendungen, die dir gehören"));
    typed(&mut app, Act::TestAddress, "https://shop.example");
    typed(&mut app, Act::TestPorts, "22");
    press(&mut app, Act::TestStart);
    assert_eq!(last(&world), "apptest.start https://shop.example 22");
    // one wish at a time, and what was typed stays
    let calls = log(&world).len();
    press(&mut app, Act::TestStart);
    assert_eq!(log(&world).len(), calls);
    world.borrow_mut().system.accounts.app_test.answer = Some(Started::Asked);
    told(&world, &mut app, Phase::Asking);
    assert!(said(&mut app).contains("Wartet auf die Bestätigung im Systemdialog"));
    told(&world, &mut app, Phase::Running);
    let running = said(&mut app);
    assert!(
        running.contains("12 von höchstens 2.000 Anfragen · 3 Funde"),
        "{running}"
    );
    shot(&mut app, "ayo-pruefmodus-laeuft-de");
    let Some(Widget::Button(stop)) = app.ui.widget(node(&app, Act::TestStop)) else {
        panic!("no button");
    };
    assert_eq!(stop.variant, ButtonVariant::Plain, "it takes nothing away");
    assert_eq!(bars(&app), [12.0 / 2_000.0]);
    press(&mut app, Act::TestStop);
    assert_eq!(last(&world), "apptest.stop");
    world.borrow_mut().system.accounts.app_test.report = Some(report());
    told(&world, &mut app, Phase::Ended(End::Done));
    let ended = said(&mut app);
    assert!(
        ended.contains("Jeder kann ") && ended.contains("Dringend"),
        "{ended}"
    );
    assert_eq!(
        app.state.more.developer.test.address,
        "https://shop.example"
    );
    press(&mut app, Act::TestStart);
    assert_eq!(log(&world).len(), calls + 2, "the next test may begin");
}

/// How far the bars of the page are.
fn bars(app: &App) -> Vec<f32> {
    let (mut found, mut open) = (Vec::new(), vec![app.ui.root()]);
    while let Some(id) = open.pop() {
        open.extend(app.ui.children(id));
        if let Some(Widget::Progress(p)) = app.ui.widget(id) {
            found.extend(p.value);
        }
    }
    found
}

/// Draft board *SettingsAppTest*: the fields and "Test" in one line, the journal in the head of the
/// card, at the end of each find how much it matters. On a phone the fields stand one below another.
#[test]
fn the_page_is_laid_out_as_drawn() {
    let ports = |app: &mut App| {
        [Act::TestAddress, Act::TestPorts, Act::TestStart].map(|act| place_of(app, act))
    };
    for lang in LANGS {
        let mut app = page(&world(report()), lang);
        let [address, more, start] = ports(&mut app);
        assert!(in_line(address, more) && in_line(more, start), "{lang:?}");
        let last = word(&app, "app.settings.apptest.last");
        let title = places(&mut app, &last)[0];
        let journal = place_of(&mut app, Act::TestJournal);
        let first = word(&app, "app.settings.apptest.weight.high");
        let mark = places(&mut app, &first)[0];
        assert!(
            journal.y < mark.y && (journal.y - title.y).abs() < 30.0,
            "{lang:?}"
        );
        // the mark at the end of its line, as the journal is at the end of the head
        let ends = match lang == Lang::Ar {
            true => mark.x - journal.x,
            false => mark.right() - journal.right(),
        };
        assert!(ends.abs() < 1.0, "{lang:?}: {mark:?} {journal:?}");
    }
    let mut app = phone(&world(report()), Lang::De, "sharing", 2200.0);
    press(&mut app, PAGE);
    let [address, more, start] = ports(&mut app);
    assert!(address.bottom() < more.y && more.bottom() < start.y);
    assert!((start.w - address.w).abs() < 1.0, "as wide as the page");
}

/// A test that did not go through says so; one request and one find are not said in the plural.
#[test]
fn how_a_test_ended_and_one_of_a_kind_are_said_right() {
    let mut stopped = report();
    (stopped.end, stopped.sent) = (Some(End::Stopped), 1);
    let world = world(stopped);
    let mut app = page(&world, Lang::De);
    let words = said(&mut app);
    let ended = "Die Prüfung wurde angehalten · Eine Anfrage, jede Entscheidung aufgeschrieben";
    assert!(words.contains(ended), "{words}");
    let state = TestState {
        phase: Phase::Running,
        sent: 18,
        approved: 200,
        findings: 1,
    };
    world.borrow_mut().system.accounts.app_test.told = Some(state);
    app.poll().unwrap();
    let words = said(&mut app);
    assert!(
        words.contains("18 von höchstens 200 Anfragen · ein Fund"),
        "{words}"
    );
}

#[test]
fn a_wish_that_cannot_be_asked_for_says_why() {
    let world = world(Report::default());
    let mut app = page(&world, Lang::En);
    typed(&mut app, Act::TestAddress, "ftp://shop");
    press(&mut app, Act::TestStart);
    let why = Text::key("apptest.refused.address").with(data("ftp://shop"));
    world.borrow_mut().system.accounts.app_test.answer = Some(Started::Refused(why));
    app.poll().unwrap();
    let said = said(&mut app).replace(['\u{2068}', '\u{2069}'], "");
    assert!(
        said.contains("“ftp://shop” is no address of an application"),
        "{said}"
    );
    assert!(!app.state.more.developer.test.busy());
}

#[test]
fn what_was_found_is_told_in_every_language() {
    for lang in LANGS {
        let mut app = page(&world(report()), lang);
        press(&mut app, Act::TestJournal);
        let said = said(&mut app).replace(['\u{2068}', '\u{2069}'], "");
        for shown in [
            "/.env",
            "nginx/1.25.3",
            "HttpOnly, SameSite",
            "203.0.113.7:443",
        ] {
            assert!(said.contains(shown), "{lang:?}: {shown}\n{said}");
        }
        assert!(
            !said.contains("{arg") && !said.contains("apptest."),
            "{lang:?}\n{said}"
        );
        assert_eq!(untranslated(&mut app), Vec::<String>::new(), "{lang:?}");
        shot(&mut app, &format!("ayo-pruefmodus-{}", lang.code()));
        press(&mut app, Act::TestJournal);
        assert!(!app.state.more.developer.test.journal);
    }
    // nothing found is no promise
    let mut nothing = report();
    nothing.findings.clear();
    let mut app = page(&world(nothing), Lang::En);
    assert!(said(&mut app).contains("That does not mean it is safe"));
}

#[test]
fn the_page_has_its_address_its_way_back_and_fits_a_phone() {
    let world = world(report());
    let mut app = tall(&world, Lang::Ar, "displays", 900.0);
    app.open_address(Some("settings://sharing/app-test"))
        .unwrap();
    assert_eq!(app.state.sub, SubPage::AppTest);
    press(&mut app, Act::PageBack);
    assert!(app.view.node(PAGE).is_some());
    let mut app = phone(&world, Lang::Ar, "sharing", 2200.0);
    press(&mut app, PAGE);
    assert!(app.view.node(Act::TestStart).is_some());
    let width = app.ui.size().w;
    let outside = |id| {
        app.ui
            .rect(id)
            .is_none_or(|r| r.x < -0.5 || r.right() > width + 0.5)
    };
    for act in [
        Act::TestAddress,
        Act::TestPorts,
        Act::TestStart,
        Act::TestJournal,
    ] {
        assert!(!outside(node(&app, act)), "{act:?}");
    }
    shot(&mut app, "ayo-pruefmodus-handy-ar");
    // a device without the test mode has no way there
    world.borrow_mut().system.accounts.app_test.report = None;
    let app = tall(&world, Lang::Ar, "sharing", 900.0);
    assert!(app.view.node(PAGE).is_none());
}
