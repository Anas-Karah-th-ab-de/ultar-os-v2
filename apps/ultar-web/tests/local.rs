//! Addresses in the home network (OFFEN-PLAN 2.10b): the card in place of the page offers to open
//! them, the system dialog asks once per address, and what is opened has an engine tab and a gate
//! of its own. What a page or another app names is never opened by itself. The gates' rules:
//! `src/privacy/gate_home_tests.rs`.

mod common;

use common::*;
use std::cell::RefCell;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, TcpStream};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use ultar_i18n::Arg;
use ultar_ui::event::{Action, ActionKind};
use ultar_ui::tokens::ThemeKind;
use ultar_ui::Lang;
use ultar_web::app::activity::{Page, Reporter};
use ultar_web::app::{Browser, Overlay, SystemAnswer};
use ultar_web::chrome::Act;
use ultar_web::engine::test_engine::{Recorded, TestEngine};
use ultar_web::engine::{EngineEvent, TabId};
use ultar_web::model::tabs::Tab;
use ultar_web::privacy::gate::home::Net;
use ultar_web::privacy::gate::pages::Pages;
use ultar_web::privacy::gate::sites::{Sites, Why};
use ultar_web::privacy::gate::Gate;

const LANGS: [Lang; 3] = [Lang::Ar, Lang::De, Lang::En];
const ROUTER: Ipv4Addr = Ipv4Addr::new(192, 168, 0, 1);
const STORE: Ipv4Addr = Ipv4Addr::new(192, 168, 0, 2);
const SELF: Ipv4Addr = Ipv4Addr::new(192, 168, 0, 9);
/// The router's public address; its first half is that of the whole house, and of this device.
const ROUTER6: Ipv6Addr = Ipv6Addr::new(0x2001, 0xdb8, 0x77, 0, 0, 0, 0, 1);

/// A home network: one listener stands for every device in it, `router.example` leads where the
/// test says.
struct House {
    name: Mutex<IpAddr>,
    device: SocketAddr,
    silent: AtomicBool,
}

impl House {
    fn new() -> Arc<House> {
        let device = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let at = device.local_addr().unwrap();
        std::thread::spawn(move || {
            for mut client in device.incoming().flatten() {
                let _ = client.read(&mut [0u8; 1024]);
                let _ = client.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n");
            }
        });
        Arc::new(House {
            name: Mutex::new(ROUTER.into()),
            device: at,
            silent: AtomicBool::new(false),
        })
    }
}

impl Net for House {
    fn look_up(&self, host: &str) -> Vec<IpAddr> {
        let ip = *self.name.lock().unwrap();
        let known = host == "router.example";
        known.then_some(ip).into_iter().collect()
    }

    fn is_own(&self, ip: IpAddr) -> bool {
        ip.is_loopback() || ip == SELF
    }

    fn is_near(&self, ip: IpAddr) -> bool {
        let house = &ROUTER6.segments()[..4];
        matches!(ip, IpAddr::V6(ip) if &ip.segments()[..4] == house)
    }

    fn connect(&self, _to: SocketAddr) -> std::io::Result<TcpStream> {
        match self.silent.load(Ordering::SeqCst) {
            true => Err(std::io::Error::other("no answer")),
            false => TcpStream::connect(self.device),
        }
    }
}

type Window = Browser<TestEngine>;

fn window(lang: Lang, house: &Arc<House>) -> (Window, Dialog) {
    let (engine, dialog) = (TestEngine::with_homes(), Dialog::default());
    let files = Box::new(Files::default());
    let b = Browser::new(engine, ui(lang, ThemeKind::Light), None, files).unwrap();
    let b = b.with_home(house.clone(), true);
    (b.with_asker(Box::new(dialog.clone())), dialog)
}

fn front(b: &Window) -> Tab {
    b.state().tabs.active().unwrap().clone()
}

/// The engine's tabs for the home network, with the port of their gate.
fn homes(b: &Window) -> Vec<(TabId, u16)> {
    let made = b.engine().recorded().iter();
    let made = made.filter_map(|r| match r {
        Recorded::HomeTab(tab, gate) => Some((*tab, *gate)),
        _ => None,
    });
    made.collect()
}

/// Clicks on the card's button.
fn press(b: &mut Window, act: Act) {
    let node = b.chrome().node(act).expect("the card has a button");
    assert_eq!(b.chrome().act(node), Some(act));
    click(b, node);
}

/// Asks at a gate as WebKit does, and gives the status.
fn through(gate: u16, line: &str) -> String {
    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, gate)).unwrap();
    let wait = Some(Duration::from_secs(20));
    stream.set_read_timeout(wait).unwrap();
    write!(stream, "{line} HTTP/1.1\r\n\r\n").unwrap();
    let mut answer = [0u8; 12];
    stream.read_exact(&mut answer).unwrap();
    String::from_utf8_lossy(&answer[9..]).into_owned()
}

/// What the engine reports of the tab in front: it is on its way to `url` (or back at it), or
/// done.
fn moved(b: &mut Window, url: &str, loading: bool) {
    let tab = front(b).engine;
    let progress = if loading { 0.1 } else { 1.0 };
    let moved = EngineEvent::Navigated {
        tab,
        url: url.into(),
        can_back: true,
        can_forward: false,
    };
    b.engine_event(moved).unwrap();
    let state = EngineEvent::Progress {
        tab,
        loading,
        progress,
    };
    b.engine_event(state).unwrap();
    b.pump(None).unwrap();
    b.refresh().unwrap();
}

/// The router is typed, asked about and allowed.
fn allow_router(b: &mut Window, dialog: &Dialog, answer: SystemAnswer) {
    open(b, "192.168.0.1");
    press(b, Act::OpenHome);
    dialog.answer(b, answer);
    b.pump(None).unwrap();
    assert_eq!(b.at_home(&front(b)), Some(ROUTER.into()));
}

#[test]
fn the_card_offers_it_the_person_is_asked_and_the_page_has_a_way_of_its_own() {
    for lang in LANGS {
        let house = House::new();
        let (mut b, dialog) = window(lang, &house);
        open(&mut b, "https://a.example/");
        open(&mut b, "192.168.0.1/status");
        assert!(says(&mut b, "web.refused.home"), "{lang:?}");
        assert!(says(&mut b, "web.refused.home.open"));
        let internet = front(&b).engine;
        assert_eq!(b.engine().url(internet), Some("about:blank"));
        assert!(dialog.homes.borrow().is_empty(), "nobody is asked yet");

        press(&mut b, Act::OpenHome);
        assert_eq!(*dialog.homes.borrow(), ["192.168.0.1"]);
        assert!(b.waits() && homes(&b).is_empty(), "not before the answer");
        press(&mut b, Act::OpenHome);
        assert_eq!(dialog.homes.borrow().len(), 1, "one question at a time");
        dialog.answer(&mut b, SystemAnswer::Once);
        b.pump(None).unwrap();

        let tab = front(&b);
        assert_eq!(tab.url, "http://192.168.0.1/status");
        assert_eq!((tab.refused, tab.engine), (None, homes(&b)[0].0));
        assert!(b.chrome().page.is_some() && !b.waits());
        assert_eq!(b.engine().is_visible(tab.engine), Some(true));
        assert_eq!(b.engine().is_visible(internet), Some(false));
        // the tab of the internet never saw the address, and the way out leads to it alone
        assert_eq!(b.engine().url(internet), Some("about:blank"));
        let gate = homes(&b)[0].1;
        assert_eq!(through(gate, "GET http://192.168.0.1/status"), "200");
        assert_eq!(through(gate, "GET http://192.168.0.2/"), "403");
        assert_eq!(through(gate, "CONNECT a.example:443"), "403");

        // another page of the device stays in its tab; "Back" leads through both to the page of
        // the internet before
        open(&mut b, "192.168.0.1/more");
        assert_eq!((homes(&b).len(), front(&b).engine), (1, tab.engine));
        for before in ["http://192.168.0.1/status", "https://a.example/"] {
            let back = b.chrome().back;
            click(&mut b, back);
            assert_eq!(front(&b).url, before);
        }
        assert_eq!(front(&b).engine, internet);
        assert_eq!(b.at_home(&front(&b)), None);
        assert_eq!(b.engine().tab_count(), 1, "nothing of the device is left");
        assert_eq!(b.engine().is_visible(internet), Some(true));
    }
}

/// The way out of the pages of the internet, as it is in the program, after a device was opened
/// for good: it leads neither into the home network, nor to this device, nor to the other gate.
#[test]
fn a_page_of_the_internet_gets_in_nowhere_after_a_device_was_opened() {
    let house = House::new();
    let (mut b, dialog) = window(Lang::En, &house);
    allow_router(&mut b, &dialog, SystemAnswer::Always);
    let home = homes(&b)[0].1;
    assert_eq!(b.home_gates(), [home]);
    assert_eq!(through(home, "GET http://192.168.0.1/"), "200");
    let internet = Gate::start().unwrap();
    for way in [
        "GET http://192.168.0.1/",
        "CONNECT 192.168.0.1:80",
        "CONNECT 192.168.0.1:443",
        "GET http://127.0.0.1/",
        "GET http://localhost/",
        "GET http://[::1]/",
        &format!("GET http://127.0.0.1:{home}/"),
        &format!("CONNECT 127.0.0.1:{home}"),
        &format!("CONNECT localhost:{home}"),
    ] {
        assert_eq!(through(internet.addr().port(), way), "403", "{way}");
    }
}

#[test]
fn no_means_no_and_can_be_asked_again() {
    let house = House::new();
    let (mut b, dialog) = window(Lang::De, &house);
    open(&mut b, "http://192.168.0.1/");
    for asked in 1..3 {
        press(&mut b, Act::OpenHome);
        dialog.answer(&mut b, SystemAnswer::Deny);
        assert_eq!(dialog.homes.borrow().len(), asked);
        assert_eq!(front(&b).refused, Some(Why::Local));
        assert!(homes(&b).is_empty() && !b.waits());
    }
    // without the system dialog nothing is opened unasked
    let files = Box::new(Files::default());
    let ui = ui(Lang::De, ThemeKind::Light);
    let b = Browser::new(TestEngine::with_homes(), ui, None, files).unwrap();
    let mut b = b.with_home(house, true);
    open(&mut b, "http://192.168.0.1/");
    press(&mut b, Act::OpenHome);
    assert_eq!(front(&b).refused, Some(Why::Local));
    assert!(homes(&b).is_empty());
}

/// What a page or another app names is not opened by itself, however long it is allowed, and
/// what stands behind the device in the address could be a command to it.
#[test]
fn a_page_or_an_app_opens_nothing_and_leads_to_the_first_page_only() {
    let reboot = "http://192.168.0.1/reboot?now=1";
    let house = House::new();
    let (mut b, dialog) = window(Lang::En, &house);
    allow_router(&mut b, &dialog, SystemAnswer::Always);
    // typed, it opens without a question from now on
    open(&mut b, "https://a.example/");
    open(&mut b, reboot);
    assert_eq!((dialog.homes.borrow().len(), homes(&b).len()), (1, 2));
    assert_eq!(front(&b).url, reboot);

    // a link of a page, or a site that sends the browser on
    open(&mut b, "https://a.example/");
    moved(&mut b, reboot, true);
    let closed = |b: &mut Window, how: &str| {
        assert_eq!(front(b).refused, Some(Why::Local), "{how}");
        assert!(says(b, "web.refused.home.page"), "{how}");
        assert_eq!(homes(b).len(), 2, "{how}");
    };
    closed(&mut b, "a link");
    // a page that opens another tab, and another app
    let opener = front(&b).engine;
    let url = reboot.to_owned();
    b.engine_event(EngineEvent::NewTab { opener, url }).unwrap();
    closed(&mut b, "a new tab");
    b.arrived(reboot).unwrap();
    closed(&mut b, "another app");
    // it can be opened from there: the first page
    press(&mut b, Act::OpenHome);
    assert_eq!(dialog.homes.borrow().len(), 1, "it is allowed already");
    assert_eq!(front(&b).url, "http://192.168.0.1/");

    // the device's own link into another tab is one of the same device
    let opener = front(&b).engine;
    let url = "http://192.168.0.1/help".to_owned();
    b.engine_event(EngineEvent::NewTab { opener, url }).unwrap();
    assert_eq!(front(&b).url, "http://192.168.0.1/help");
    assert_eq!((front(&b).refused, homes(&b).len()), (None, 4));
    assert_eq!(homes(&b)[3].1, homes(&b)[2].1, "through the same gate");
}

#[test]
fn the_answer_counts_until_the_browser_ends_or_from_now_on() {
    let house = House::new();
    let base = std::env::temp_dir().join(format!("ultar-web-home-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let paths = ultar_web::app::Paths {
        profile: base.join("profile"),
        downloads: base.join("Downloads"),
    };
    let start = |dialog: &Dialog| {
        let ui = ui(Lang::En, ThemeKind::Light);
        let files = Box::new(Files::default());
        let engine = TestEngine::with_homes();
        let b = Browser::new(engine, ui, Some(paths.clone()), files).unwrap();
        let b = b.with_home(house.clone(), true);
        b.with_asker(Box::new(dialog.clone()))
    };
    let asked = |dialog: &Dialog| dialog.homes.borrow().len();
    let again = |b: &mut Window| {
        open(b, "https://a.example/");
        open(b, "192.168.0.1");
        b.at_home(&front(b)).is_some()
    };

    let dialog = Dialog::default();
    let mut b = start(&dialog);
    allow_router(&mut b, &dialog, SystemAnswer::Once);
    assert!(again(&mut b) && asked(&dialog) == 1, "this time");
    let mut b = start(&dialog);
    assert!(!again(&mut b), "it is over with the browser");
    // of a private tab nothing is kept
    b.new_tab(true).unwrap();
    allow_router(&mut b, &dialog, SystemAnswer::Always);
    let mut b = start(&dialog);
    assert!(!again(&mut b));

    allow_router(&mut b, &dialog, SystemAnswer::Always);
    let mut b = start(&dialog);
    let before = asked(&dialog);
    assert!(again(&mut b) && asked(&dialog) == before, "from now on");
    // the page panel takes it back
    b.open_shield().unwrap();
    let Overlay::Shield(panel) = b.overlay().clone() else {
        panic!("no page panel");
    };
    assert!(panel.rights.is_empty(), "none it could use without TLS");
    let node = panel.home.expect("a switch for the device");
    let kind = ActionKind::Toggled(false);
    b.handle_actions(&[Action { node, kind }]).unwrap();
    let mut b = start(&dialog);
    assert!(!again(&mut b), "taken back");
    std::fs::remove_dir_all(&base).unwrap();
}

#[test]
fn this_device_is_never_opened() {
    let house = House::new();
    let (mut b, dialog) = window(Lang::De, &house);
    for here in ["127.0.0.1", "localhost", "http://[::1]/", "http://127.1/"] {
        open(&mut b, here);
        assert_eq!(front(&b).refused, Some(Why::Device), "{here}");
        assert!(says(&mut b, "web.refused.device"), "{here}");
        assert!(b.chrome().node(Act::OpenHome).is_none(), "no button");
    }
    // an address of its own card looks like any other: the click says what it is
    open(&mut b, "192.168.0.9");
    press(&mut b, Act::OpenHome);
    assert_eq!(front(&b).refused, Some(Why::Device));
    assert!(dialog.homes.borrow().is_empty() && homes(&b).is_empty());
}

/// Goes on until something that comes from another thread is there.
fn until(b: &mut Window, what: &str, there: impl Fn(&Window) -> bool) {
    for _ in 0..500 {
        b.answers().unwrap();
        if there(b) {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("{what}");
}

/// A name leads somewhere only when somebody asks for it: the gate of the internet found an
/// address of the home network. The person sees both, and a name that leads to another device
/// later is asked about again.
#[test]
fn a_name_is_asked_about_together_with_its_address() {
    let (house, sites) = (House::new(), Sites::default());
    let (b, dialog) = window(Lang::Ar, &house);
    let mut b = b.with_sites(sites.clone());
    let types = |b: &mut Window| {
        let field = b.chrome().address;
        b.open_typed("router.example", field).unwrap();
        sites.refused("router.example", Why::Local);
        moved(b, "", true);
    };
    types(&mut b);
    assert!(says(&mut b, "web.refused.home"));
    press(&mut b, Act::OpenHome);
    until(&mut b, "no question", |_| !dialog.homes.borrow().is_empty());
    let shown = "router.example (192.168.0.1)";
    assert_eq!(*dialog.homes.borrow(), [shown]);
    dialog.answer(&mut b, SystemAnswer::Always);
    b.pump(None).unwrap();
    // (typed without `https`: hardly a device at home has a certificate)
    assert_eq!(front(&b).url, "http://router.example/");
    assert_eq!(through(homes(&b)[0].1, "GET http://router.example/"), "200");

    b.new_tab(false).unwrap();
    types(&mut b);
    until(&mut b, "not opened", |b| homes(b).len() == 2);
    assert_eq!(dialog.homes.borrow().len(), 1);

    *house.name.lock().unwrap() = STORE.into();
    assert_eq!(through(homes(&b)[0].1, "GET http://router.example/"), "403");
    b.new_tab(false).unwrap();
    types(&mut b);
    until(&mut b, "still looked up", |b| !b.waits());
    assert_eq!((front(&b).refused, homes(&b).len()), (Some(Why::Local), 2));
    press(&mut b, Act::OpenHome);
    until(&mut b, "no question", |_| dialog.homes.borrow().len() == 2);
    assert_eq!(dialog.homes.borrow()[1], "router.example (192.168.0.2)");
}

/// In IPv6 the router has a public address, and nothing in it says that it is next door
/// (N-140): the gate of the internet knows, by the address and by the name, and the card
/// offers the same way in. The gate of the internet stays closed after it.
#[test]
fn a_public_address_at_home_is_opened_like_a_private_one() {
    let house = House::new();
    *house.name.lock().unwrap() = ROUTER6.into();
    let internet = Gate::start_in(house.clone(), None, Pages::default()).unwrap();
    let (b, dialog) = window(Lang::De, &house);
    let mut b = b.with_sites(internet.sites());
    let port = internet.addr().port();
    let (url, name) = ("http://[2001:db8:77::1]:8080/", "http://router.example/");
    open(&mut b, url);
    assert_eq!(through(port, &format!("GET {url}")), "403");
    moved(&mut b, url, false);
    assert_eq!(front(&b).refused, Some(Why::Local));
    assert!(says(&mut b, "web.refused.home"));
    press(&mut b, Act::OpenHome);
    assert_eq!(*dialog.homes.borrow(), ["2001:db8:77::1"]);
    dialog.answer(&mut b, SystemAnswer::Always);
    b.pump(None).unwrap();
    let (tab, gate) = homes(&b)[0];
    assert_eq!((front(&b).engine, front(&b).url.as_str()), (tab, url));
    assert_eq!(b.at_home(&front(&b)), Some(ROUTER6.into()));
    assert_eq!(through(gate, &format!("GET {url}")), "200");
    assert_eq!(through(gate, "GET http://[2001:db8:77::2]/"), "403");
    for line in [&format!("GET {url}"), &format!("GET {name}")] {
        assert_eq!(through(port, line), "403", "{line}");
    }
    // allowed for good: typed again it opens without a question
    b.new_tab(false).unwrap();
    open(&mut b, url);
    assert_eq!(through(port, &format!("GET {url}")), "403");
    moved(&mut b, url, false);
    assert_eq!((homes(&b).len(), dialog.homes.borrow().len()), (2, 1));
}

/// The way of a device's page ends at the device. The window says so, and opens what lies
/// outside in a tab of its own.
#[test]
fn a_page_at_home_that_leads_out_of_it_is_stopped_and_can_go_on_apart() {
    let house = House::new();
    let (mut b, dialog) = window(Lang::De, &house);
    allow_router(&mut b, &dialog, SystemAnswer::Once);
    let (home, gate) = homes(&b)[0];
    // over TLS the engine gives up and is back at the page before
    moved(&mut b, "https://b.example/x", true);
    assert_eq!(through(gate, "CONNECT b.example:443"), "403");
    moved(&mut b, "http://192.168.0.1/", true);
    assert_eq!(front(&b).refused, Some(Why::Outside));
    assert!(says(&mut b, "web.refused.outside"));
    press(&mut b, Act::OpenOutside);
    assert_eq!(b.state().tabs.len(), 2);
    assert_eq!(front(&b).url, "https://b.example/x");
    assert!(front(&b).refused.is_none() && front(&b).engine != home);
    assert_eq!(homes(&b).len(), 1, "a tab of the internet");

    // to another device: the gate's own page ends, and it is a question of its own
    b.select_tab(0).unwrap();
    let back = b.chrome().back;
    click(&mut b, back);
    moved(&mut b, "http://192.168.0.2/", true);
    assert_eq!(through(gate, "GET http://192.168.0.2/"), "403");
    moved(&mut b, "http://192.168.0.2/", false);
    assert!(says(&mut b, "web.refused.home.page"));
    press(&mut b, Act::OpenHome);
    assert_eq!(dialog.homes.borrow().last().unwrap(), "192.168.0.2");
    dialog.answer(&mut b, SystemAnswer::Once);
    b.pump(None).unwrap();
    assert_eq!(b.at_home(&front(&b)), Some(STORE.into()));
    assert_eq!(homes(&b).len(), 2);
    assert_eq!(b.engine().url(home), None, "the other one's tab is gone");
    let count = b.engine().tab_count();
    b.close_tab(0).unwrap();
    assert_eq!(b.engine().tab_count(), count - 2, "with what waited behind");
}

#[test]
fn a_device_that_does_not_answer_is_said_and_reload_tries_again() {
    let house = House::new();
    let (mut b, dialog) = window(Lang::En, &house);
    allow_router(&mut b, &dialog, SystemAnswer::Once);
    house.silent.store(true, Ordering::SeqCst);
    let reload = b.chrome().reload;
    let kind = ActionKind::Activated;
    let node = reload;
    b.handle_actions(&[Action { node, kind }]).unwrap();
    assert_eq!(through(homes(&b)[0].1, "GET http://192.168.0.1/"), "502");
    b.pump(None).unwrap();
    assert_eq!(front(&b).refused, Some(Why::Unreachable));
    assert!(says(&mut b, "web.refused.unreachable"));
    house.silent.store(false, Ordering::SeqCst);
    let reload = b.chrome().reload;
    click(&mut b, reload);
    assert_eq!((front(&b).refused, dialog.homes.borrow().len()), (None, 1));
    assert_eq!(b.at_home(&front(&b)), Some(ROUTER.into()));
    assert_eq!(homes(&b).len(), 1, "in the same tab: signed in as before");
}

/// Through Tor no name is looked up past it; an address needs no looking up. An engine that has
/// no such tabs offers nothing (`tests/refused.rs`).
#[test]
fn through_tor_only_an_address_is_offered() {
    let sites = Sites::default();
    let files = Box::new(Files::default());
    let ui = ui(Lang::En, ThemeKind::Light);
    let b = Browser::new(TestEngine::with_homes(), ui, None, files).unwrap();
    let mut b = b.with_home(House::new(), false).with_sites(sites);
    open(&mut b, "http://drucker.local/");
    assert!(says(&mut b, "web.refused.local"));
    assert!(b.chrome().node(Act::OpenHome).is_none());
    open(&mut b, "http://192.168.0.1/");
    assert!(b.chrome().node(Act::OpenHome).is_some());
}

#[derive(Clone, Default)]
struct Mesh(Rc<RefCell<Vec<Option<Page>>>>);

impl Reporter for Mesh {
    fn tell(&mut self, page: Option<Page>) {
        self.0.borrow_mut().push(page);
    }
}

#[test]
fn the_other_devices_hear_nothing_of_it() {
    let (house, mesh) = (House::new(), Mesh::default());
    let (b, dialog) = window(Lang::En, &house);
    let mut b = b.with_reporter(Box::new(mesh.clone()));
    open(&mut b, "https://a.example/");
    assert!(mesh.0.borrow().last().unwrap().is_some());
    allow_router(&mut b, &dialog, SystemAnswer::Once);
    assert_eq!(mesh.0.borrow().last(), Some(&None));
    let told = mesh.0.borrow();
    let mut told = told.iter().flatten();
    assert!(told.all(|page| !page.url.contains("192.168")));
}

/// Nothing of it is cut in any language (with `ULTAR_TAFELN` also as pictures).
#[test]
fn what_it_says_is_whole_in_every_language() {
    for lang in LANGS {
        let house = House::new();
        let (mut b, dialog) = window(lang, &house);
        let code = lang.code();
        open(&mut b, "192.168.0.1");
        nothing_cut(&mut b, &format!("f1-heimnetz-karte-{code}"));
        b.arrived("http://192.168.0.1/reboot").unwrap();
        nothing_cut(&mut b, &format!("f1-heimnetz-karte-seite-{code}"));
        open(&mut b, "localhost");
        nothing_cut(&mut b, &format!("f1-heimnetz-dieses-geraet-{code}"));
        allow_router(&mut b, &dialog, SystemAnswer::Always);
        b.open_shield().unwrap();
        assert!(says(&mut b, "web.panel.home"));
        // nothing of it can go out, so nothing is counted as kept back (board BrowserLocalPage)
        let none = [("count", Arg::Str(""))];
        let count = b.ui().translator().t_args("web.panel.blocked", &none);
        let count = count.replace(['\u{2068}', '\u{2069}'], "");
        let texts = texts(&mut b).into_iter();
        let plain = texts.map(|t| t.replace(['\u{2068}', '\u{2069}'], ""));
        assert_eq!(plain.filter(|t| t.starts_with(count.trim())).count(), 0);
        nothing_cut(&mut b, &format!("f1-heimnetz-seite-{code}"));
        b.close_overlay().unwrap();
        moved(&mut b, "https://b.example/", true);
        through(homes(&b)[0].1, "CONNECT b.example:443");
        moved(&mut b, "http://192.168.0.1/", true);
        assert!(says(&mut b, "web.refused.outside"));
        nothing_cut(&mut b, &format!("f1-heimnetz-hinaus-{code}"));
    }
}
