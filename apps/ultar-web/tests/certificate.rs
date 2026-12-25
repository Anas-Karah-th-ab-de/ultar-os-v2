//! A site whose certificate the engine does not take (OFFEN-PLAN 2.25): the window says why in
//! plain words and leads back. There is no way past it. (It said "This page has stopped working"
//! before, which was wrong, and "Reload" led to the same words.)

mod common;

use common::*;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};
use std::sync::Arc;
use ultar_ui::event::{Action, ActionKind, Event, Key, Modifiers};
use ultar_ui::tokens::ThemeKind;
use ultar_ui::widgets::Label;
use ultar_ui::Lang;
use ultar_web::app::{Browser, SystemAnswer};
use ultar_web::chrome::Act;
use ultar_web::engine::certificate::{BadCertificate, Flaw};
use ultar_web::engine::test_engine::{Recorded, TestEngine};
use ultar_web::engine::EngineEvent;
use ultar_web::model::tabs::Tab;
use ultar_web::privacy::gate::home::Net;
use ultar_web::privacy::gate::sites::Why;

const LANGS: [Lang; 3] = [Lang::Ar, Lang::De, Lang::En];
type Window = Browser<TestEngine>;

fn front(b: &Window) -> Tab {
    b.state().tabs.active().unwrap().clone()
}

/// An address of `host` whose certificate the engine does not take: these bits are wrong with it.
fn bad(host: &str, faults: u8) -> String {
    format!("https://{host}/certificate/{faults}")
}

/// The person types it.
fn refused(b: &mut Window, host: &str, faults: u8) {
    let field = b.chrome().address;
    b.open_typed(&bad(host, faults), field).unwrap();
    b.pump(None).unwrap();
}

/// Whether the window says exactly what `label` stands for.
fn shows(b: &mut Window, label: &Label) -> bool {
    let wanted = label.resolve(b.ui().translator()).into_owned();
    texts(b).iter().any(|t| t.contains(&wanted))
}

fn press(b: &mut Window, act: Act) {
    let node = b.chrome().node(act).expect("the card has this button");
    assert_eq!(b.chrome().act(node), Some(act));
    click(b, node);
}

#[test]
fn the_window_names_the_reason_in_every_language_and_offers_no_way_past_it() {
    let host = ("host", "b.example");
    for (faults, key, picture) in [
        (0b0000_0001, "web.cert.issuer", "aussteller"),
        (0b0000_0011, "web.cert.name", "name"),
        (0b0001_0000, "web.cert.revoked", "zurueckgezogen"),
        (0b0010_0000, "web.cert.weak", "schwach"),
        (0b0100_0000, "web.cert.other", "ungueltig"),
    ] {
        for lang in LANGS {
            let mut b = browser(lang, ThemeKind::Light);
            open(&mut b, "https://a.example/");
            refused(&mut b, "b.example", faults);
            let reason = Label::key_with(key, &[host]);
            assert!(shows(&mut b, &reason), "{lang:?} {key}");
            assert!(says(&mut b, "web.cert.title") && !says(&mut b, "web.crashed"));
            let tab = front(&b);
            assert_eq!(tab.url, bad("b.example", faults), "to be put right");
            assert!(!tab.secure && !tab.loading && !tab.crashed);
            assert!(matches!(tab.refused, Some(Why::Certificate(_))));
            // the page is not there, and nothing leads to it
            assert_eq!(b.engine().url(tab.engine), Some("about:blank"));
            assert!(b.chrome().page.is_none());
            for act in [Act::OpenHome, Act::OpenOutside, Act::OpenAddress] {
                assert!(b.chrome().node(act).is_none(), "{act:?}");
            }
            let name = format!("f1-zertifikat-{picture}-{}", lang.code());
            nothing_cut(&mut b, &name);
        }
    }
}

/// What a wrong clock has to do with it is said with the days: only the person can compare them
/// with the calendar on the wall.
#[test]
fn an_expired_one_and_a_wrong_clock_name_the_days() {
    for (lang, theme) in [
        (Lang::Ar, ThemeKind::Dark),
        (Lang::De, ThemeKind::Dark),
        (Lang::En, ThemeKind::Light),
    ] {
        for (faults, title, ways) in [
            (0b1000, "web.cert.title", ["2024", "20"]),
            (0b1100, "web.cert.clock.title", ["2100", "20"]),
        ] {
            let mut b = browser(lang, theme);
            refused(&mut b, "b.example", faults);
            assert!(says(&mut b, title), "{lang:?} {faults}");
            let said = texts(&mut b);
            let reason = said
                .iter()
                .find(|t| t.contains("b.example") && t.len() > 60);
            let reason = reason.expect("a reason");
            assert!(ways.iter().all(|w| reason.contains(w)), "{reason}");
            assert!(!reason.contains('{'), "{reason}");
            let picture = if faults == 0b1000 {
                "abgelaufen"
            } else {
                "uhr"
            };
            nothing_cut(&mut b, &format!("f1-zertifikat-{picture}-{}", lang.code()));
        }
    }
}

#[test]
fn back_leads_to_the_page_before_and_has_the_keyboard() {
    let mut b = browser(Lang::De, ThemeKind::Dark);
    open(&mut b, "https://a.example/");
    refused(&mut b, "b.example", 1);
    assert_eq!(b.ui().focused(), b.chrome().node(Act::LeaveRefused));
    let enter = Event::Key {
        key: Key::Enter,
        modifiers: Modifiers::NONE,
    };
    let response = b.ui_mut().handle(enter);
    b.handle_actions(&response.actions).unwrap();
    b.pump(None).unwrap();
    let tab = front(&b);
    assert_eq!(
        (tab.url.as_str(), tab.refused),
        ("https://a.example/", None)
    );
    assert!(b.chrome().page.is_some() && !says(&mut b, "web.cert.title"));
}

#[test]
fn without_a_page_before_it_back_leads_to_the_start_page() {
    let mut b = browser(Lang::En, ThemeKind::Light);
    refused(&mut b, "b.example", 1);
    assert!(!front(&b).can_back);
    press(&mut b, Act::LeaveRefused);
    assert!(front(&b).on_start_page() && says(&mut b, "web.start.note"));
    assert_eq!(b.ui().focused(), b.chrome().start_search);
    // a late word of the empty page that stood behind the card
    let late = EngineEvent::Navigated {
        tab: front(&b).engine,
        url: "about:blank".into(),
        can_back: false,
        can_forward: false,
    };
    b.engine_mut().report(late);
    b.pump(None).unwrap();
    assert!(front(&b).on_start_page());
    open(&mut b, "https://a.example/");
    assert!(b.chrome().page.is_some());
}

/// The site may show another certificate by now: "Reload" asks it, and not the empty page behind
/// the card.
#[test]
fn reload_asks_the_site_again() {
    let mut b = browser(Lang::Ar, ThemeKind::Dark);
    refused(&mut b, "b.example", 0b1000);
    let reload = b.chrome().reload;
    let kind = ActionKind::Activated;
    b.handle_actions(&[Action { node: reload, kind }]).unwrap();
    assert_eq!(front(&b).refused, None, "it is on the way there");
    assert_eq!(front(&b).url, bad("b.example", 0b1000));
    b.pump(None).unwrap();
    assert!(says(&mut b, "web.cert.title"), "it shows the same one");
}

#[test]
fn a_late_word_about_the_site_before_is_not_about_this_one() {
    let mut b = browser(Lang::De, ThemeKind::Light);
    open(&mut b, "https://c.example/");
    let certificate = BadCertificate {
        faults: 1,
        ..BadCertificate::default()
    };
    let (tab, url) = (front(&b).engine, bad("b.example", 1));
    b.engine_mut().report(EngineEvent::BadCertificate {
        tab,
        url,
        certificate,
    });
    b.pump(None).unwrap();
    let tab = front(&b);
    assert_eq!(
        (tab.url.as_str(), tab.refused),
        ("https://c.example/", None)
    );
    // the card of one site does not keep the words of another
    refused(&mut b, "b.example", 1);
    refused(&mut b, "d.example", 1);
    let of = |host| Label::key_with("web.cert.issuer", &[("host", host)]);
    assert!(shows(&mut b, &of("d.example")) && !shows(&mut b, &of("b.example")));
}

/// A home network with one device in it, which has a name.
struct House;

const ROUTER: IpAddr = IpAddr::V4(Ipv4Addr::new(192, 168, 0, 1));

impl Net for House {
    fn look_up(&self, host: &str) -> Vec<IpAddr> {
        (host == "router.lan")
            .then_some(ROUTER)
            .into_iter()
            .collect()
    }

    fn is_own(&self, ip: IpAddr) -> bool {
        ip.is_loopback()
    }

    fn is_near(&self, _ip: IpAddr) -> bool {
        false
    }

    fn connect(&self, _to: SocketAddr) -> std::io::Result<TcpStream> {
        Err(std::io::Error::other("nobody there"))
    }
}

/// Hardly a device at home has a certificate somebody vouches for. The browser takes the one it
/// made itself at its address only: the card of its name leads there, without another question.
#[test]
fn a_device_at_home_that_was_opened_by_its_name_is_opened_at_its_address() {
    for lang in LANGS {
        let (engine, dialog) = (TestEngine::with_homes(), Dialog::default());
        let files = Box::new(Files::default());
        let b = Browser::new(engine, ui(lang, ThemeKind::Dark), None, files).unwrap();
        let b = b.with_home(Arc::new(House), true);
        let mut b = b.with_asker(Box::new(dialog.clone()));
        refused(&mut b, "router.lan:8443", 0b0011);
        press(&mut b, Act::OpenHome);
        for _ in 0..500 {
            if dialog.homes.borrow().len() == 1 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
            b.answers().unwrap();
        }
        assert_eq!(*dialog.homes.borrow(), ["router.lan (192.168.0.1)"]);
        dialog.answer(&mut b, SystemAnswer::Once);
        b.pump(None).unwrap();
        assert_eq!(b.at_home(&front(&b)), Some(ROUTER), "{lang:?}");
        let reason = Label::key_with("web.cert.device", &[("address", "192.168.0.1")]);
        assert!(shows(&mut b, &reason), "{:?}", texts(&mut b));
        nothing_cut(&mut b, &format!("f1-zertifikat-geraet-{}", lang.code()));
        // "Reload" asks the device again, in the same tab
        let reload = b.chrome().reload;
        click(&mut b, reload);
        assert_eq!(b.at_home(&front(&b)), Some(ROUTER));
        assert!(shows(&mut b, &reason), "{:?}", texts(&mut b));

        press(&mut b, Act::OpenAddress);
        let tab = front(&b);
        assert_eq!(tab.url, bad("192.168.0.1:8443", 0b0011));
        assert_eq!(b.at_home(&tab), Some(ROUTER));
        assert_eq!(
            dialog.homes.borrow().len(),
            1,
            "it is the device they allowed"
        );
        let homes = b.engine().recorded().iter();
        let gates = homes.filter_map(|r| match r {
            Recorded::HomeTab(_, gate) => Some(*gate),
            _ => None,
        });
        let gates: Vec<u16> = gates.collect();
        assert!(gates.len() == 2 && gates[0] == gates[1], "{gates:?}");

        // (the engine takes the first one it shows there: this would be another)
        assert!(says(&mut b, "web.cert.changed"));
        assert!(b.chrome().node(Act::OpenAddress).is_none());
        nothing_cut(&mut b, &format!("f1-zertifikat-anderes-{}", lang.code()));
    }
}

/// The card is whole in a narrow window, too, and in one that becomes narrow under it. (The field
/// of the address shows a part of a long one, as everywhere.)
#[test]
fn the_card_fits_a_narrow_window() {
    let narrow = ultar_ui::Size::new(360.0, 640.0);
    for (lang, later) in LANGS.into_iter().flat_map(|l| [(l, false), (l, true)]) {
        let mut b = browser(lang, ThemeKind::Light);
        if !later {
            b.ui_mut().set_size(narrow).unwrap();
        }
        refused(&mut b, "ein-ziemlich-langer-name.example", 0b1000);
        // (as the window does when the compositor gives it another size)
        b.ui_mut().set_size(narrow).unwrap();
        b.refresh().unwrap();
        let mut cut = cut(&mut b, &format!("f1-zertifikat-schmal-{}", lang.code()));
        cut.retain(|c| !c.contains("https://"));
        assert!(cut.is_empty(), "{lang:?} {later}: {cut:?}");
        let back = b.chrome().node(Act::LeaveRefused).unwrap();
        let back = b.ui().rect(back).unwrap();
        assert!(back.x >= 0.0 && back.right() <= 360.0 && back.bottom() <= 640.0);
    }
}

#[test]
fn the_reason_is_the_one_the_engine_gave() {
    let mut b = browser(Lang::De, ThemeKind::Light);
    refused(&mut b, "b.example", 0b1_0011);
    assert_eq!(front(&b).refused, Some(Why::Certificate(Flaw::Revoked)));
}
