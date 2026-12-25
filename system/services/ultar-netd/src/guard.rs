//! The person's rules as the kernel holds them (OFFEN-PLAN 8.2b, N5 and N6): one line per card that
//! is a stranger's network, one per app that may not use every card, and the ports the guests of a
//! hotspot need ([`crate::hotspot`]). They depend on which network is behind which card now, so
//! they are worked out again after every change and compared with what the kernel has; this service
//! is the only one that writes them.

use std::path::PathBuf;
use ultar_bus::messages::net::{AppNetworks, NetworkId};

/// Name of the VPN's interface.
pub const TUNNEL: &str = "ultar-vpn0";
/// Most cards in one line (the kernel's bound).
const MOST: usize = 8;

/// A card and the network behind it.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Card {
    /// Its name.
    pub name: String,
    /// The network (`None`: a wireless card without a connection).
    pub network: Option<NetworkId>,
    /// The network is metered.
    pub metered: bool,
    /// The network is a stranger's.
    pub public: bool,
    /// It carries the internet.
    pub internet: bool,
}

/// Whether an app with `rule` may use `card`. One without a network yet is nobody's: not before it
/// is known which it is.
fn may_use(rule: &AppNetworks, card: &Card) -> bool {
    match (rule, &card.network) {
        (AppNetworks::Any, _) => true,
        (AppNetworks::Blocked, _) | (_, None) => false,
        (AppNetworks::Unmetered, _) => !card.metered,
        (AppNetworks::Only(l), Some(n)) => l.contains(n),
    }
}

/// The cards an app with `rule` may use; `None`: every one. The tunnel counts as the network it goes
/// over, or by itself.
pub fn cards_of(rule: &AppNetworks, cards: &[Card], tunnel: bool) -> Option<Vec<String>> {
    if *rule == AppNetworks::Any {
        return None;
    }
    let mine: Vec<&Card> = cards.iter().filter(|c| may_use(rule, c)).collect();
    let by_itself = matches!(rule, AppNetworks::Only(l) if l.contains(&NetworkId::Vpn));
    let through = tunnel && (by_itself || mine.iter().any(|c| c.internet));
    let tunnel = through.then(|| TUNNEL.to_owned());
    let names = mine.iter().map(|c| c.name.clone());
    Some(tunnel.into_iter().chain(names).take(MOST).collect())
}

/// The lines the kernel is to have.
pub fn lines<'a>(
    cards: &[Card],
    tunnel: bool,
    apps: impl Iterator<Item = (u32, &'a AppNetworks)>,
) -> Vec<String> {
    let closed = cards.iter().filter(|c| c.public);
    let mut v: Vec<String> = closed.map(|c| format!("karte {} zu", c.name)).collect();
    for (uid, rule) in apps {
        match cards_of(rule, cards, tunnel) {
            None => {}
            Some(l) if l.is_empty() => v.push(format!("nutzer {uid} aus")),
            Some(l) => v.push(format!("nutzer {uid} nur {}", l.join(","))),
        }
    }
    v
}

/// `karte <name> nimmt …`: a port that is open on this card alone. A card has as many as it needs.
fn takes(line: &str) -> bool {
    line.starts_with("karte ") && line.split(' ').nth(2) == Some("nimmt")
}

/// The ports open on single cards: a card with one too many gets its list anew.
fn ports(has: &[&str], wanted: &[&str]) -> Vec<String> {
    let card = |l: &str| l.split(' ').nth(1).unwrap_or_default().to_owned();
    let gone = has.iter().filter(|l| !wanted.contains(l));
    let mut spare: Vec<String> = gone.map(|l| card(l)).collect();
    spare.dedup();
    let new = wanted
        .iter()
        .filter(|w| !has.contains(w) || spare.contains(&card(w)));
    let close = spare.iter().map(|c| format!("karte {c} nimmt nichts"));
    close.chain(new.map(|w| (*w).to_owned())).collect()
}

/// What to write so that a kernel that shows `text` has the lines `wanted` and no other of their
/// kind: first what narrows, then what opens.
pub fn difference(text: &str, wanted: &[String]) -> Vec<String> {
    let (had, has): (Vec<&str>, Vec<&str>) = text.lines().map(str::trim).partition(|l| takes(l));
    let (take, wanted): (Vec<&str>, Vec<&str>) =
        wanted.iter().map(String::as_str).partition(|l| takes(l));
    let subject = |l: &str| l.splitn(3, ' ').take(2).collect::<Vec<_>>().join(" ");
    let new = wanted.iter().filter(|w| !has.contains(w));
    let gone = has.iter().filter_map(|l| {
        let end = match l.split(' ').next()? {
            "karte" => "offen",
            "nutzer" => "frei",
            _ => return None,
        };
        let s = subject(l);
        (!wanted.iter().any(|w| subject(w) == s)).then(|| format!("{s} {end}"))
    });
    let new = new.map(|w| (*w).to_owned());
    new.chain(gone).chain(ports(&had, &take)).collect()
}

/// The kernel's rule file.
pub struct Guard {
    file: PathBuf,
    /// A line was refused (an older kernel, more than it has room for).
    refused: bool,
}

impl Guard {
    /// Below `root`.
    pub fn new(root: &std::path::Path) -> Guard {
        Guard {
            file: root.join(crate::firewall::FILE),
            refused: false,
        }
    }

    /// Whether this kernel holds the lines it was given last: it has a barrier and refused none.
    pub fn holds(&self) -> bool {
        !self.refused && self.file.exists()
    }

    /// The kernel gets the lines `wanted`; whether a refused one is news.
    pub fn hold(&mut self, wanted: &[String]) -> bool {
        let before = self.refused;
        let write = |l: &String| std::fs::write(&self.file, l).is_ok();
        self.refused = match std::fs::read_to_string(&self.file) {
            // (every line, also after one it refused)
            Ok(text) => {
                difference(&text, wanted)
                    .iter()
                    .filter(|l| !write(l))
                    .count()
                    > 0
            }
            Err(_) => !wanted.is_empty(),
        };
        self.refused && !before
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(name: &str, network: Option<NetworkId>) -> Card {
        Card {
            name: name.into(),
            network,
            ..Card::default()
        }
    }

    fn wifi(n: &str) -> NetworkId {
        NetworkId::Wifi(n.into())
    }

    fn desk() -> Vec<Card> {
        let mut c = vec![
            card("eth0", Some(NetworkId::Wired("eth0".into()))),
            card("wlan0", Some(wifi("Telefon"))),
            card("wlan1", None),
        ];
        (c[0].internet, c[1].metered) = (true, true);
        c
    }

    #[test]
    fn an_app_is_held_to_its_networks() {
        let cards = desk();
        let only = |l: &[NetworkId]| AppNetworks::Only(l.to_vec());
        let of = |r: &AppNetworks, tunnel| lines(&cards, tunnel, [(7, r)].into_iter());
        assert!(of(&AppNetworks::Any, false).is_empty());
        assert_eq!(of(&AppNetworks::Blocked, true), ["nutzer 7 aus"]);
        assert_eq!(of(&AppNetworks::Unmetered, false), ["nutzer 7 nur eth0"]);
        assert_eq!(of(&only(&[wifi("Telefon")]), false), ["nutzer 7 nur wlan0"]);
        // none of its networks is there: no network, not another one
        assert_eq!(of(&only(&[wifi("Zuhause")]), false), ["nutzer 7 aus"]);
        // the VPN goes over the cable: whoever may use the cable may use it
        assert_eq!(
            of(&AppNetworks::Unmetered, true),
            ["nutzer 7 nur ultar-vpn0,eth0"]
        );
        assert_eq!(of(&only(&[wifi("Telefon")]), true), ["nutzer 7 nur wlan0"]);
        assert_eq!(
            of(&only(&[NetworkId::Vpn]), true),
            ["nutzer 7 nur ultar-vpn0"]
        );
        assert_eq!(of(&only(&[NetworkId::Vpn]), false), ["nutzer 7 aus"]);
    }

    #[test]
    fn the_kernel_gets_only_what_changed_and_loses_what_is_not_wanted() {
        let kernel = "standard: alles zu\noffen tcp 22\nkarte wlan0 zu\nnutzer 7 nur eth0\n\
                      nutzer 8 aus\nping aus\nverworfen 12\n";
        let want = |l: &[&str]| l.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let same = want(&["karte wlan0 zu", "nutzer 7 nur eth0", "nutzer 8 aus"]);
        assert!(difference(kernel, &same).is_empty());
        let other = want(&["karte eth1 zu", "nutzer 7 nur eth0,wlan0"]);
        assert_eq!(
            difference(kernel, &other),
            [
                "karte eth1 zu",
                "nutzer 7 nur eth0,wlan0",
                "karte wlan0 offen",
                "nutzer 8 frei"
            ]
        );
        assert_eq!(
            difference("standard: alles zu\n", &[]),
            Vec::<String>::new()
        );
    }

    #[test]
    fn the_ports_of_a_card_with_guests_come_and_go() {
        let all = [
            "karte eth1 nimmt udp 67 nutzer 826",
            "karte eth1 nimmt tcp 53 nutzer 826",
        ];
        let want = |l: &[&str]| l.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let empty = "standard: alles zu\nkarte eth1 zu\n";
        let both = want(&["karte eth1 zu", all[0], all[1]]);
        assert_eq!(difference(empty, &both), all);
        let has = format!("{empty}{}\n{}\nping aus\n", all[0], all[1]);
        assert!(difference(&has, &both).is_empty());
        // one of another user, or of a card without guests now: the card begins anew
        let old = format!("{empty}karte eth1 nimmt udp 67 nutzer 1\n{}\n", all[1]);
        assert_eq!(
            difference(&old, &both),
            ["karte eth1 nimmt nichts", all[0], all[1]]
        );
        assert_eq!(
            difference(&has, &want(&["karte eth1 zu"])),
            ["karte eth1 nimmt nichts"]
        );
        let moved = want(&["karte eth1 zu", "karte eth2 nimmt udp 67 nutzer 826"]);
        let lines = [
            "karte eth1 nimmt nichts",
            "karte eth2 nimmt udp 67 nutzer 826",
        ];
        assert_eq!(difference(&has, &moved), lines);
    }

    #[test]
    fn a_kernel_without_the_barrier_holds_nothing_and_that_is_news_once() {
        let mut g = Guard::new(std::path::Path::new("/nowhere/at/all"));
        let rule = ["nutzer 7 aus".to_owned()];
        assert!(!g.hold(&[]) && !g.holds());
        assert!(g.hold(&rule) && !g.hold(&rule) && !g.holds());
    }

    #[test]
    fn a_strangers_network_closes_its_card() {
        let mut cards = desk();
        cards[1].public = true;
        assert_eq!(lines(&cards, false, std::iter::empty()), ["karte wlan0 zu"]);
    }
}
