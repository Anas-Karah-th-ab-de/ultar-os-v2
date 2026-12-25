//! The sharing against a played kernel with two cables: `eth0` carries the internet, the guests are
//! behind `eth1`, or at the Wi-Fi card `wlan0`.

use super::*;
use crate::wifi::host::{NoHost, Plan as Network};
use crate::wifi::Hosting;
use std::cell::{Cell, RefCell};
use ultar_bus::messages::net::HotspotBand;
use ultar_bus::messages::settings::SettingValue;

/// A kernel that does what it is told and remembers it.
struct Kernel {
    cards: RefCell<Vec<Interface>>,
    said: RefCell<Vec<String>>,
    tunnel: Cell<Option<&'static str>>,
    refuses: Cell<bool>,
}

fn cable(name: &str, address: Option<&str>) -> Interface {
    let gateway = address.map(|a| a.split_once('.').unwrap().0.to_owned() + ".0.0.1");
    Interface {
        name: name.into(),
        wireless: false,
        up: true,
        speed_mbit: Some(1000),
        mac: None,
        driver: None,
        ipv4: Some(Ipv4State {
            state: if address.is_some() {
                "bound"
            } else {
                "selecting"
            }
            .into(),
            address: address.map(str::to_owned),
            gateway,
            share: Some(Share::No),
            ..Ipv4State::default()
        }),
        ipv6: None,
    }
}

impl Kernel {
    fn new() -> Kernel {
        Kernel {
            cards: RefCell::new(vec![
                cable("eth0", Some("192.168.1.5/24")),
                cable("eth1", None),
            ]),
            said: RefCell::default(),
            tunnel: Cell::new(None),
            refuses: Cell::new(false),
        }
    }

    fn change(&self, card: &str, f: impl FnOnce(&mut Interface)) {
        f(self
            .cards
            .borrow_mut()
            .iter_mut()
            .find(|i| i.name == card)
            .unwrap());
    }

    fn told(
        &self,
        card: &str,
        what: String,
        f: impl FnOnce(&mut Ipv4State),
    ) -> Result<(), HalError> {
        if self.refuses.get() {
            return Err(HalError::InvalidArgument);
        }
        self.said.borrow_mut().push(format!("{card}: {what}"));
        self.change(card, |i| f(i.ipv4.as_mut().unwrap()));
        Ok(())
    }

    fn said(&self) -> Vec<String> {
        std::mem::take(&mut self.said.borrow_mut())
    }
}

impl Cards for Kernel {
    fn give(&self, card: &str, request: &Ipv4Request) -> Result<(), HalError> {
        self.told(card, request.command(), |v| match request {
            Ipv4Request::Static(s) => {
                v.fixed = true;
                v.state = "static".into();
                v.address = Some(format!("{}/{}", s.address, s.prefix));
            }
            _ => {
                v.fixed = false;
                v.state = "selecting".into();
                (v.address, v.gateway) = (None, None);
            }
        })
    }

    fn share(&self, card: &str, share: Share) -> Result<(), HalError> {
        self.told(card, format!("{share:?}"), |v| v.share = Some(share))
    }

    fn tunnel(&self) -> Option<Ipv4State> {
        self.tunnel.get().map(|a| Ipv4State {
            address: Some(a.into()),
            ..Ipv4State::default()
        })
    }
}

/// The Wi-Fi side: what it was told.
struct Tower {
    on: Cell<bool>,
    orders: RefCell<Vec<(u64, Option<Network>)>>,
}

impl air::Radio for Tower {
    fn on(&self) -> bool {
        self.on.get()
    }

    fn host(&self, number: u64, plan: Option<Network>) {
        self.orders.borrow_mut().push((number, plan));
    }
}

/// The service's side and the kernel's.
struct Home {
    kernel: Kernel,
    tower: Tower,
    sharing: Sharing,
    state: PathBuf,
    start: Instant,
    seconds: u64,
}

impl Home {
    fn new(tag: &str) -> Home {
        let state = std::env::temp_dir().join(format!("netd-hotspot-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&state);
        std::fs::create_dir_all(&state).unwrap();
        Home {
            kernel: Kernel::new(),
            tower: Tower {
                on: Cell::new(true),
                orders: RefCell::default(),
            },
            sharing: sharing(&state),
            state,
            start: Instant::now(),
            seconds: 0,
        }
    }

    fn set(&mut self, on: bool, change: impl FnOnce(&mut HotspotSettings)) -> NetOutcome {
        let mut settings = HotspotSettings {
            interface: Some("eth1".into()),
            ..HotspotSettings::default()
        };
        change(&mut settings);
        let c = SetHotspot {
            on,
            settings: Some(settings),
            password: None,
        };
        self.sharing.set(c, &self.kernel.cards.borrow())
    }

    /// One look of the service, `seconds` later; where it stands now.
    fn look(&mut self, seconds: u64) -> Hotspot {
        self.seconds += seconds;
        let list = self.kernel.cards.borrow().clone();
        let scene = |list| Scene {
            kernel: &self.kernel,
            radio: &self.tower,
            list,
            internet: Some("eth0"),
            names: Upstream::default(),
            now: self.start + Duration::from_secs(self.seconds),
        };
        self.sharing.step(&scene(&list));
        self.sharing.state(&scene(&list), true)
    }

    /// A Wi-Fi card that may be an access point, and the person wants one.
    fn wireless(tag: &str) -> Home {
        let mut h = Home::new(tag);
        let mut card = cable("wlan0", None);
        (card.wireless, card.up, card.mac) = (true, false, Some("02:00:00:00:ab:cd".into()));
        h.kernel.cards.borrow_mut().push(card);
        assert!(h.sharing.on_setting(air::KEY, &SettingValue::Flag(true)) && h.sharing.known());
        assert_eq!(h.set(true, |s| s.interface = None), NetOutcome::Done);
        h
    }

    /// What became of order `order`.
    fn heard(&mut self, order: u64, channel: Result<u8, NoHost>, guests: &[[u8; 6]]) {
        let guests = guests.to_vec();
        self.sharing.heard(Some(Hosting {
            order,
            channel,
            guests,
        }));
    }

    /// The orders since the last time: their numbers, and the network's name.
    fn orders(&self) -> Vec<(u64, Option<String>)> {
        let orders = std::mem::take(&mut *self.tower.orders.borrow_mut());
        orders
            .into_iter()
            .map(|(n, p)| (n, p.map(|p| p.ssid)))
            .collect()
    }

    /// On, with the first address.
    fn on(&mut self) {
        assert_eq!(self.set(true, |_| {}), NetOutcome::Done);
        assert_eq!(self.look(0).phase, HotspotPhase::Starting);
        assert_eq!(self.look(8).phase, HotspotPhase::On);
        self.kernel.said();
    }
}

/// The desks at some port of the loopback: the addresses of the guests are not this computer's.
fn sharing(state: &Path) -> Sharing {
    let mut s = Sharing::load(state);
    s.opens = Box::new(|address, news| {
        let place = Place {
            socket: "127.0.0.1:0".parse().unwrap(),
            ..Place::of(address)
        };
        Ok(Desks {
            addresses: Desk::open(place, news)?,
            names: NameService::for_guests("127.0.0.1:0".parse().unwrap()),
        })
    });
    s
}

#[test]
fn nobody_at_the_cable_and_it_is_shared_until_it_is_not() {
    let mut h = Home::new("on");
    assert_eq!(
        h.look(0),
        Hotspot {
            internet: true,
            cards: vec![HotspotCard {
                interface: "eth1".into(),
                wireless: false,
            }],
            ..Hotspot::default()
        }
    );
    assert_eq!(h.set(true, |_| {}), NetOutcome::Done);
    assert_eq!(h.look(3).phase, HotspotPhase::Starting);
    assert_eq!(h.kernel.said(), ["eth1: dhcp"], "whether there is a router");
    assert!(h.sharing.holds("eth1") && h.sharing.lines(826).is_empty());
    assert_eq!(h.look(3).phase, HotspotPhase::Starting);
    assert!(h.kernel.said().is_empty(), "asked once");
    let now = h.look(6);
    assert_eq!(
        (now.phase, now.address.as_deref()),
        (HotspotPhase::On, Some("10.42.0.1/24"))
    );
    assert_eq!(
        h.kernel.said(),
        ["eth1: Internet", "eth1: static 10.42.0.1/24 -"]
    );
    let lines = ["udp 67", "udp 53", "tcp 53"].map(|p| format!("karte eth1 nimmt {p} nutzer 826"));
    assert_eq!(h.sharing.lines(826), lines);
    assert_eq!(h.look(3).phase, HotspotPhase::On);
    assert!(h.kernel.said().is_empty() && !h.sharing.holds("eth0"));
    // the printer at home for the guests, too
    h.set(true, |s| s.lan = true);
    h.look(3);
    assert_eq!(h.kernel.said(), ["eth1: Lan"]);
    h.set(false, |s| s.lan = true);
    assert_eq!(h.look(0).phase, HotspotPhase::Off);
    assert_eq!(h.kernel.said(), ["eth1: dhcp", "eth1: No"]);
    assert!(!h.sharing.holds("eth1") && h.sharing.lines(826).is_empty());
    let _ = std::fs::remove_dir_all(&h.state);
}

#[test]
fn a_cable_with_a_router_is_left_alone() {
    let mut h = Home::new("router");
    h.kernel
        .change("eth1", |i| *i = cable("eth1", Some("10.0.7.5/24")));
    h.set(true, |_| {});
    let now = h.look(0);
    assert_eq!(now.phase, HotspotPhase::Waiting);
    assert_eq!(now.problem, Some(HotspotProblem::OtherRouter));
    assert!(h.kernel.said().is_empty() && !h.sharing.holds("eth1"));
    // one that answers while the service still asks, or whose offer is just being looked at
    h.kernel.change("eth1", |i| *i = cable("eth1", None));
    assert_eq!(h.look(3).phase, HotspotPhase::Starting);
    h.kernel.change("eth1", |i| {
        i.ipv4.as_mut().unwrap().state = "checking".into()
    });
    assert_eq!(h.look(20).phase, HotspotPhase::Starting);
    h.kernel
        .change("eth1", |i| *i = cable("eth1", Some("10.0.7.5/24")));
    assert_eq!(h.look(3).problem, Some(HotspotProblem::OtherRouter));
    assert_eq!(h.kernel.said(), ["eth1: dhcp"]);
    // the card that carries the internet itself, one without a cable, one that is not there
    h.set(true, |s| s.interface = Some("eth0".into()));
    assert_eq!(h.look(0).problem, Some(HotspotProblem::InUse));
    h.set(true, |_| {});
    h.kernel.change("eth1", |i| i.up = false);
    assert_eq!(h.look(0).problem, Some(HotspotProblem::NoCable));
    h.kernel.cards.borrow_mut().pop();
    assert_eq!(h.look(0).problem, Some(HotspotProblem::NoCard));
    assert_eq!(h.set(true, |_| {}), NetOutcome::NoDevice);
    let _ = std::fs::remove_dir_all(&h.state);
}

#[test]
fn a_cable_that_was_pulled_is_asked_anew() {
    let mut h = Home::new("pulled");
    h.on();
    h.kernel.change("eth1", |i| i.up = false);
    assert_eq!(h.look(3).problem, Some(HotspotProblem::NoCable));
    assert_eq!(h.kernel.said(), ["eth1: dhcp", "eth1: No"]);
    h.kernel.change("eth1", |i| i.up = true);
    assert_eq!(h.look(3).phase, HotspotPhase::Starting);
    assert_eq!(h.look(8).phase, HotspotPhase::On);
    let _ = std::fs::remove_dir_all(&h.state);
}

#[test]
fn the_guests_move_when_a_network_with_their_addresses_comes() {
    let mut h = Home::new("clash");
    h.on();
    h.kernel
        .change("eth0", |i| *i = cable("eth0", Some("10.42.0.77/16")));
    h.kernel.tunnel.set(Some("172.22.0.9/24"));
    let now = h.look(3);
    assert_eq!(
        (now.phase, now.address.as_deref()),
        (HotspotPhase::On, Some("172.22.1.1/24"))
    );
    // back again, the guests keep what they have
    h.kernel
        .change("eth0", |i| *i = cable("eth0", Some("192.168.1.5/24")));
    assert_eq!(h.look(3).address.as_deref(), Some("172.22.1.1/24"));
    let _ = std::fs::remove_dir_all(&h.state);
}

#[test]
fn a_service_that_starts_anew_goes_on_a_device_that_starts_does_not() {
    let mut h = Home::new("anew");
    h.on();
    h.sharing = sharing(&h.state);
    let now = h.look(0);
    assert_eq!(
        (now.phase, now.address.as_deref()),
        (HotspotPhase::On, Some("10.42.0.1/24"))
    );
    assert!(h.kernel.said().is_empty(), "nothing changed for the guests");
    // the device was off: the kernel shares nothing
    h.kernel.change("eth1", |i| *i = cable("eth1", None));
    h.sharing = sharing(&h.state);
    assert_eq!(h.look(0).phase, HotspotPhase::Off);
    h.set(false, |s| s.at_start = true);
    h.sharing = sharing(&h.state);
    assert_eq!(
        h.look(0).phase,
        HotspotPhase::Starting,
        "unless the person said so"
    );
    let _ = std::fs::remove_dir_all(&h.state);
}

#[test]
fn a_kernel_that_refuses_shares_nothing() {
    let mut h = Home::new("refuses");
    h.set(true, |_| {});
    h.look(0);
    h.kernel.refuses.set(true);
    assert_eq!(h.look(8).problem, Some(HotspotProblem::Refused));
    h.kernel
        .change("eth1", |i| i.ipv4.as_mut().unwrap().share = None);
    assert_eq!(h.look(0).problem, Some(HotspotProblem::Refused));
    assert!(h.sharing.lines(826).is_empty());
    let _ = std::fs::remove_dir_all(&h.state);
}

#[test]
fn a_wifi_card_is_shared_before_its_network_is_in_the_air() {
    let mut h = Home::wireless("air");
    assert_eq!(h.look(0).phase, HotspotPhase::Starting);
    // guests from the first moment on, and nobody is asked for an address there
    assert_eq!(
        h.kernel.said(),
        ["wlan0: Internet", "wlan0: static 10.42.0.1/24 -"]
    );
    let first = h.tower.orders.borrow()[0].1.clone().unwrap();
    assert_eq!(
        (first.interface.as_str(), first.band),
        ("wlan0", HotspotBand::Auto)
    );
    assert_eq!(Some(first.password), h.sharing.password());
    assert_eq!(h.orders(), [(1, Some("Ultar ABCD".into()))]);
    assert!(h.sharing.holds("wlan0") && h.sharing.lines(826).is_empty());
    assert_eq!(h.look(3).phase, HotspotPhase::Starting);
    // (what became of another order is none of this one's)
    h.heard(0, Ok(1), &[]);
    assert_eq!(h.look(0).phase, HotspotPhase::Starting);
    h.heard(1, Ok(6), &[]);
    assert_eq!(
        h.look(0).phase,
        HotspotPhase::Starting,
        "the card is not up yet"
    );
    h.kernel.change("wlan0", |i| i.up = true);
    let now = h.look(0);
    assert_eq!(
        (now.phase, now.network.as_deref()),
        (HotspotPhase::On, Some("Ultar ABCD"))
    );
    assert!(now
        .cards
        .iter()
        .any(|c| c.wireless && c.interface == "wlan0"));
    assert_eq!(
        (h.sharing.lines(826).len(), h.orders(), h.kernel.said()),
        (3, vec![], vec![])
    );
    // another name is another network, at the same address
    let named = |s: &mut HotspotSettings| (s.interface, s.ssid) = (None, "Zuhause".into());
    h.set(true, named);
    assert_eq!(h.look(3).phase, HotspotPhase::Starting);
    assert_eq!(
        (h.orders(), h.kernel.said()),
        (vec![(2, Some("Zuhause".into()))], vec![])
    );
    h.heard(2, Ok(11), &[]);
    assert_eq!(h.look(0).network.as_deref(), Some("Zuhause"));
    h.set(false, named);
    assert_eq!(h.look(0).phase, HotspotPhase::Off);
    assert_eq!(h.orders(), [(3, None)]);
    assert_eq!(h.kernel.said(), ["wlan0: dhcp", "wlan0: No"]);
    h.look(3);
    assert!(h.orders().is_empty(), "told once");
    let _ = std::fs::remove_dir_all(&h.state);
}

#[test]
fn a_wifi_card_that_cannot_says_why() {
    let mut h = Home::wireless("cannot");
    h.look(0);
    for why in [NoHost::Busy, NoHost::Ended] {
        let order = h.orders()[0].0;
        h.heard(order, Err(why), &[]);
        assert_eq!(
            h.look(3).phase,
            HotspotPhase::Starting,
            "{why:?}: once more"
        );
    }
    let said = |h: &mut Home, why, problem| {
        let order = h.orders()[0].0;
        h.heard(order, Err(why), &[]);
        assert_eq!(h.look(3).problem, Some(problem));
        assert_eq!(
            h.kernel.said().last().map(String::as_str),
            Some("wlan0: No")
        );
        h.look(30);
        assert!(
            h.orders().is_empty() && !h.sharing.holds("wlan0"),
            "the card is asked once"
        );
        // the person tries it again
        h.set(true, |s| s.interface = None);
        assert_eq!(h.look(0).phase, HotspotPhase::Starting);
    };
    said(&mut h, NoHost::NoChannel, HotspotProblem::NoAccessPoint);
    said(&mut h, NoHost::Unable, HotspotProblem::NoAccessPoint);
    said(&mut h, NoHost::Refused, HotspotProblem::Refused);
    // airplane mode ends it, and it comes back afterwards
    let order = h.orders()[0].0;
    h.heard(order, Ok(6), &[]);
    h.tower.on.set(false);
    assert_eq!(h.look(3).problem, Some(HotspotProblem::RadioOff));
    assert_eq!(h.orders(), [(order + 1, None)]);
    h.tower.on.set(true);
    assert_eq!(h.look(3).phase, HotspotPhase::Starting);
    assert_eq!(h.orders()[0].0, order + 2);
    // the switch: off as it comes, the card is none for guests
    h.sharing.on_setting(air::KEY, &SettingValue::Flag(false));
    let now = h.look(3);
    assert_eq!(now.problem, Some(HotspotProblem::NoCard));
    assert!(now.cards.iter().all(|c| !c.wireless) && h.orders() == [(order + 3, None)]);
    h.set(true, |s| s.interface = Some("wlan0".into()));
    assert_eq!(h.look(3).problem, Some(HotspotProblem::NoAccessPoint));
    let _ = std::fs::remove_dir_all(&h.state);
}

#[test]
fn what_is_kept_can_be_a_name_and_a_password_and_is_nobody_elses() {
    use std::os::unix::fs::PermissionsExt;
    let mut h = Home::new("kept");
    let list = h.kernel.cards.borrow().clone();
    let with = |ssid: &str, password: &str| SetHotspot {
        on: false,
        settings: Some(HotspotSettings {
            ssid: ssid.into(),
            ..HotspotSettings::default()
        }),
        password: Some(Secret::new(password.into())),
    };
    let long = "x".repeat(33);
    let good = "lang genug";
    let bad = [
        ("Ultar", "kurz"),
        ("Ultar", "mit Ümlaut"),
        ("a\nb", good),
        (&long, good),
    ];
    for (ssid, password) in bad {
        let said = h.sharing.set(with(ssid, password), &list);
        assert_eq!(said, NetOutcome::Failed, "{ssid} {password}");
    }
    assert_eq!(h.sharing.kept, Kept::default());
    let made = h.sharing.password().unwrap();
    assert!(printable(made.expose()) && made.len() == 14 && made.expose().split('-').count() == 3);
    assert_eq!(
        h.sharing.password(),
        Some(made.clone()),
        "the same one from then on"
    );
    assert_ne!(made_up(), made_up());
    assert_eq!(
        h.sharing.set(with("Ultar", "lang genug"), &list),
        NetOutcome::Done
    );
    let again = sharing(&h.state);
    assert_eq!(
        again.kept.password.as_ref().map(Secret::expose),
        Some("lang genug")
    );
    let mode = std::fs::metadata(h.state.join(KEPT))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
    let _ = std::fs::remove_dir_all(&h.state);
}
