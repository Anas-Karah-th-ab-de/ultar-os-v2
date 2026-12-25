//! From the wish to the approval: the addresses and ports as the caller wrote them, looked up
//! now, as a grant of the gate. What an administrator confirms is made from it and from nothing
//! else.

use crate::wire::{App, Reach};
use std::net::IpAddr;
use std::ops::RangeInclusive;
use ultar_bus::messages::apptest::{
    AppToTest, StartTest, MAX_APPS, USUAL_MINUTES, USUAL_RATE, USUAL_REQUESTS,
};
use ultar_bus::{Text, TextArg};
use ultar_prueffreigabe::grant::MAX_RANGES;
use ultar_prueffreigabe::place::{never, plain_addr};
use ultar_prueffreigabe::{Bad, Draft, Grant, Net, Place, Target};

/// What is confirmed and what the cell gets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    /// The approval, once the administrator said yes.
    pub grant: Grant,
    /// The applications.
    pub apps: Vec<App>,
}

/// One application as the caller named it, read but not looked up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wish {
    said: String,
    place: Place,
    ports: Vec<RangeInclusive<u16>>,
}

/// Why it cannot be asked for: a text of the contract, with the words it is about.
pub fn refused(why: &str, words: Option<&str>) -> Text {
    let text = Text::key(&format!("apptest.refused.{why}"));
    match words {
        Some(words) => text.with(TextArg::Verbatim(crate::words::clean(words, 80))),
        None => text,
    }
}

/// How far an address can be reached from.
pub fn reach_of(addr: IpAddr) -> Reach {
    match plain_addr(addr) {
        a if a.is_loopback() => Reach::Own,
        IpAddr::V4(a) => {
            // 100.64/10: the addresses of a provider's or a VPN's own network
            let shared = a.octets()[0] == 100 && a.octets()[1] & 0xc0 == 64;
            if a.is_private() || shared {
                Reach::Private
            } else {
                Reach::Internet
            }
        }
        IpAddr::V6(a) if a.segments()[0] & 0xfe00 == 0xfc00 => Reach::Private,
        IpAddr::V6(_) => Reach::Internet,
    }
}

/// The place of an address as people write it: without a scheme it is `https`, on this device
/// and in the own network `http`.
fn place_of(address: &str) -> Option<Place> {
    let address = address.trim();
    if address.contains("://") {
        return Place::of_url(address);
    }
    let near = |p: &Place| {
        let addr = p.host.parse::<IpAddr>().ok();
        p.host == "localhost" || addr.is_some_and(|a| reach_of(a) != Reach::Internet)
    };
    let plain = Place::of_url(&format!("http://{address}"))?;
    if near(&plain) {
        Some(plain)
    } else {
        Place::of_url(&format!("https://{address}"))
    }
}

/// `22,8000-8009`
fn ports_of(said: &str) -> Option<Vec<RangeInclusive<u16>>> {
    let number = |s: &str| {
        let s = s.trim();
        let digits = !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
        digits
            .then(|| s.parse::<u16>().ok())
            .flatten()
            .filter(|p| *p != 0)
    };
    let parts = said.split(',').map(str::trim).filter(|p| !p.is_empty());
    let range = |part: &str| match part.split_once('-') {
        Some((from, to)) => Some(number(from)?..=number(to)?).filter(|r| !r.is_empty()),
        None => number(part).map(|p| p..=p),
    };
    parts.map(range).collect()
}

/// Reads what the caller wrote, without the network.
pub fn read(start: &StartTest) -> Result<Vec<Wish>, Text> {
    let named = |app: &&AppToTest| !app.address.trim().is_empty();
    let apps: Vec<&AppToTest> = start.apps.iter().filter(named).collect();
    if apps.is_empty() {
        return Err(refused("none", None));
    }
    if apps.len() > MAX_APPS {
        return Err(refused("limits", None));
    }
    let mut wishes: Vec<Wish> = Vec::new();
    for app in apps {
        let place = place_of(&app.address).ok_or_else(|| refused("address", Some(&app.address)))?;
        let more = ports_of(&app.ports).ok_or_else(|| refused("ports", Some(&app.ports)))?;
        let mut ports = vec![place.port..=place.port];
        ports.extend(more);
        // the same host a second time: more ports of one application
        match wishes.iter_mut().find(|w| w.place.host == place.host) {
            Some(known) => known.ports.extend(ports),
            None => wishes.push(Wish {
                said: app.address.trim().to_owned(),
                place,
                ports,
            }),
        }
    }
    Ok(wishes)
}

/// Every port once, the first one first.
fn each(ports: &[RangeInclusive<u16>]) -> Vec<u16> {
    let mut all: Vec<u16> = Vec::new();
    let mut seen = vec![false; 1 << 16];
    for port in ports.iter().cloned().flatten() {
        if !std::mem::replace(&mut seen[usize::from(port)], true) {
            all.push(port);
        }
    }
    all
}

/// Where the application's name leads now, as a target of the grant.
fn target(wish: &Wish, addrs: &[IpAddr]) -> Result<(Target, Reach), Text> {
    let mut nets: Vec<Net> = Vec::new();
    let mut reach = Reach::Own;
    for addr in addrs.iter().map(|a| plain_addr(*a)) {
        if never(addr) {
            return Err(refused("never", Some(&wish.said)));
        }
        let net =
            Net::parse(&addr.to_string()).ok_or_else(|| refused("never", Some(&wish.said)))?;
        if !nets.contains(&net) {
            nets.push(net);
        }
        reach = reach.max(reach_of(addr));
    }
    if nets.is_empty() {
        return Err(refused("unknown", Some(&wish.said)));
    }
    if nets.len() > MAX_RANGES || wish.ports.len() > MAX_RANGES {
        return Err(refused("limits", None));
    }
    let target = Target {
        host: wish.place.host.clone(),
        nets,
        ports: wish.ports.clone(),
    };
    Ok((target, reach))
}

/// The approval to ask for: each name looked up now (`look_up`), the usual limits where the
/// caller named none. `code` is what an application on the internet has to show.
pub fn settle(
    start: &StartTest,
    wishes: &[Wish],
    look_up: &dyn Fn(&str) -> Vec<IpAddr>,
    code: &dyn Fn(&str) -> String,
) -> Result<Plan, Text> {
    let or = |said: u32, usual: u32| if said == 0 { usual } else { said };
    let mut draft = Draft {
        targets: Vec::new(),
        rate: or(start.rate, USUAL_RATE),
        requests: or(start.requests, USUAL_REQUESTS),
        minutes: or(start.minutes, USUAL_MINUTES),
    };
    let mut apps = Vec::new();
    for wish in wishes {
        let (target, reach) = target(wish, &look_up(&wish.place.host))?;
        draft.targets.push(target);
        apps.push(App {
            host: wish.place.host.clone(),
            port: wish.place.port,
            secure: wish.place.secure,
            ports: each(&wish.ports),
            reach,
            code: code(&wish.place.host),
        });
    }
    match draft.check() {
        Ok(grant) => Ok(Plan { grant, apps }),
        Err(Bad::Host(host)) => Err(refused("address", Some(&host))),
        Err(Bad::Ports(host)) => Err(refused("ports", Some(&host))),
        Err(Bad::Targets | Bad::Addresses(_) | Bad::Limits) => Err(refused("limits", None)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn start(apps: &[(&str, &str)]) -> StartTest {
        let app = |(address, ports): &(&str, &str)| AppToTest {
            address: (*address).into(),
            ports: (*ports).into(),
        };
        StartTest {
            apps: apps.iter().map(app).collect(),
            ..StartTest::default()
        }
    }

    fn plan(start: &StartTest, leads: &[&str]) -> Result<Plan, String> {
        let addrs: Vec<IpAddr> = leads.iter().map(|a| a.parse().unwrap()).collect();
        let look_up = |host: &str| host.parse().map_or_else(|_| addrs.clone(), |a| vec![a]);
        let wishes = read(start).map_err(|t| t.key)?;
        settle(start, &wishes, &look_up, &|h| format!("code of {h}")).map_err(|t| t.key)
    }

    #[test]
    fn what_is_confirmed_names_every_address_and_port() {
        let wish = start(&[
            ("https://Shop.example/login?x", "22, 8000-8002"),
            ("127.0.0.1:81", ""),
        ]);
        let plan = plan(&wish, &["203.0.113.7", "203.0.113.7", "2001:db8::7"]).unwrap();
        assert_eq!(
            plan.grant.lines(),
            [
                "shop.example (203.0.113.7, 2001:db8::7) :443,22,8000-8002",
                "127.0.0.1 (127.0.0.1) :81"
            ]
        );
        let limits = plan.grant.draft();
        assert_eq!(
            (limits.rate, limits.requests, limits.minutes),
            (10, 2_000, 15)
        );
        let [shop, own] = plan.apps.as_slice() else {
            panic!("{:?}", plan.apps)
        };
        assert_eq!(shop.ports, [443, 22, 8000, 8001, 8002]);
        assert_eq!((shop.secure, shop.reach), (true, Reach::Internet));
        assert_eq!(shop.code, "code of shop.example");
        assert_eq!((own.secure, own.reach, own.port), (false, Reach::Own, 81));
    }

    #[test]
    fn one_host_named_twice_is_one_application() {
        let wish = start(&[("http://10.0.0.7", ""), ("http://10.0.0.7:8080", "80,9000")]);
        let plan = plan(&wish, &[]).unwrap();
        assert_eq!(plan.apps.len(), 1);
        assert_eq!(plan.apps[0].ports, [80, 8080, 9000]);
        assert_eq!(plan.apps[0].reach, Reach::Private);
    }

    #[test]
    fn what_cannot_be_asked_for_says_why() {
        let why = |apps: &[(&str, &str)], leads: &[&str]| plan(&start(apps), leads).unwrap_err();
        assert_eq!(why(&[], &[]), "apptest.refused.none");
        assert_eq!(why(&[("  ", "")], &[]), "apptest.refused.none");
        for bad in [
            "ftp://a.example",
            "https://a@b.example",
            "http://0x7f.1",
            "a b",
        ] {
            assert_eq!(
                why(&[(bad, "")], &["10.0.0.1"]),
                "apptest.refused.address",
                "{bad}"
            );
        }
        for bad in ["0", "80-22", "http", "1,,x", "70000", "+80"] {
            let ports = why(&[("shop.example", bad)], &["10.0.0.1"]);
            assert_eq!(ports, "apptest.refused.ports", "{bad}");
        }
        assert_eq!(why(&[("shop.example", "")], &[]), "apptest.refused.unknown");
        // the address where clouds hand out the keys of the machine
        let cloud = why(&[("shop.example", "")], &["10.0.0.1", "169.254.169.254"]);
        assert_eq!(cloud, "apptest.refused.never");
        let many: Vec<(&str, &str)> = vec![("10.0.0.1", ""); MAX_APPS + 1];
        assert_eq!(why(&many, &[]), "apptest.refused.limits");
        assert_eq!(
            why(&[("a.example", "1,2,3,4,5,6,7,8")], &["10.0.0.1"]),
            "apptest.refused.limits"
        );
        let mut fast = start(&[("10.0.0.1", "")]);
        fast.rate = 51;
        assert_eq!(plan(&fast, &[]).unwrap_err(), "apptest.refused.limits");
    }

    #[test]
    fn an_address_without_a_scheme_is_read_as_people_mean_it() {
        let place = |said: &str| place_of(said).map(|p| (p.host, p.port, p.secure));
        assert_eq!(
            place(" shop.example "),
            Some(("shop.example".into(), 443, true))
        );
        assert_eq!(
            place("localhost:3000"),
            Some(("localhost".into(), 3000, false))
        );
        assert_eq!(
            place("192.168.1.9"),
            Some(("192.168.1.9".into(), 80, false))
        );
        assert_eq!(place("8.8.8.8"), Some(("8.8.8.8".into(), 443, true)));
        assert_eq!(reach_of("::ffff:10.1.1.1".parse().unwrap()), Reach::Private);
        assert_eq!(reach_of("100.100.1.1".parse().unwrap()), Reach::Private);
        assert_eq!(reach_of("fd00::1".parse().unwrap()), Reach::Private);
        assert_eq!(reach_of("2001:db8::1".parse().unwrap()), Reach::Internet);
        assert_eq!(reach_of("::1".parse().unwrap()), Reach::Own);
    }
}
