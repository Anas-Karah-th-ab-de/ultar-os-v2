use super::*;
use ultar_bus::messages::audio::DeviceKind;

/// What the kernel says of one side: its two ends, whether something is plugged in, what is used.
fn side(name: &str, [fixed, socket]: [&str; 2], plugged: &str, used: &str) -> String {
    let now = if used == "buchse" { socket } else { fixed };
    format!(
        "{name}={now}\n{name}-fest={fixed}\n{name}-buchse={socket}\n\
         {name}-steckt={plugged}\n{name}-nutzt={used}\n"
    )
}

struct Bench(std::path::PathBuf);

impl Bench {
    fn new(tag: &str) -> Bench {
        let dir = std::env::temp_dir().join(format!("audiod-ends-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("pcm"), b"").unwrap();
        Bench(dir)
    }

    fn nodes(&self, sides: &[String]) -> Nodes {
        let said = format!("[pcm]\nspielt=ja\nnimmt_auf=ja\n{}", sides.concat());
        std::fs::write(self.0.join("ton"), said).unwrap();
        Nodes::new(&self.0.join("pcm")).described_in(self.0.join("ton"))
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const OUT: [&str; 2] = ["lautsprecher", "kopfhoerer"];
const IN: [&str; 2] = ["mikrofon", "mikrofon-buchse"];

type Seen = (String, Option<DeviceKind>, Option<DeviceKind>, [bool; 2]);

fn seen(nodes: &Nodes) -> Vec<Seen> {
    let kind = |n: Option<ultar_bus::messages::audio::DeviceName>| n.map(|n| n.kind);
    let cards = nodes.cards().into_iter();
    cards
        .map(|c| (c.id, kind(c.plays), kind(c.records), c.used))
        .collect()
}

#[test]
fn the_socket_is_a_card_of_its_own_while_something_is_in_it() {
    use DeviceKind::{BuiltInMicrophone, Headphones, MicrophoneSocket, Speakers};
    let b = Bench::new("cards");
    let own = |used| {
        (
            "card0".to_owned(),
            Some(Speakers),
            Some(BuiltInMicrophone),
            used,
        )
    };
    let socket = |plays, hears, used| ("card0-buchse".to_owned(), plays, hears, used);
    let empty = b.nodes(&[
        side("ausgang", OUT, "nein", "fest"),
        side("eingang", IN, "nein", "fest"),
    ]);
    assert_eq!(seen(&empty), [own([true, true])]);
    // headphones: they play, the microphone stays; the one that plays comes first
    let phones = b.nodes(&[
        side("ausgang", OUT, "ja", "buchse"),
        side("eingang", IN, "nein", "fest"),
    ]);
    let expected = [
        socket(Some(Headphones), None, [true, false]),
        own([false, true]),
    ];
    assert_eq!(seen(&phones), expected);
    // a headset, and somebody chose the speakers
    let headset = b.nodes(&[
        side("ausgang", OUT, "ja", "fest"),
        side("eingang", IN, "ja", "buchse"),
    ]);
    let both = (Some(Headphones), Some(MicrophoneSocket));
    let expected = [own([true, false]), socket(both.0, both.1, [false, true])];
    assert_eq!(seen(&headset), expected);
    // a socket that cannot tell: both play, until somebody chooses
    let unknown = b.nodes(&[side("ausgang", OUT, "unbekannt", "beide")]);
    let cards = seen(&unknown);
    assert_eq!((cards[0].0.as_str(), cards[0].3), ("card0", [true, true]));
    assert_eq!(cards[1], socket(Some(Headphones), None, [true, false]));
}

#[test]
fn the_card_that_plays_hears_with_the_end_in_use() {
    use crate::inputs::{active, list, mic_node, Choice};
    let b = Bench::new("inputs");
    let c = Choice::default();
    let plug = |plays: &str, hears: &str| {
        let used = |plugged| if plugged == "ja" { "buchse" } else { "fest" };
        b.nodes(&[
            side("ausgang", OUT, plays, used(plays)),
            side("eingang", IN, hears, used(hears)),
        ])
    };
    let ids = |nodes: &Nodes, output| -> Vec<String> {
        let all = list(&nodes.cards(), &c, output).0;
        all.into_iter().map(|o| o.id).collect()
    };
    let phones = plug("ja", "nein");
    for output in [None, Some("card0"), Some("card0-buchse")] {
        assert_eq!(
            active(&phones.cards(), &c, output).as_deref(),
            Some("card0")
        );
        assert_eq!(mic_node(&phones, &c, output), None, "the card that plays");
    }
    assert_eq!(ids(&phones, None), ["card0"]);
    let headset = plug("ja", "ja");
    assert_eq!(
        active(&headset.cards(), &c, None).as_deref(),
        Some("card0-buchse")
    );
    assert_eq!(
        ids(&headset, None),
        ["card0-buchse", "card0"],
        "the one in use first"
    );
    assert_eq!(mic_node(&headset, &c, Some("card0")), None);
    // a microphone alone in the socket is there to be heard, also beside a USB card
    std::fs::write(b.0.join("pcm-usb0"), b"").unwrap();
    let mic = plug("nein", "ja");
    assert_eq!(
        active(&mic.cards(), &c, Some("usb0")).as_deref(),
        Some("card0-buchse")
    );
    assert_eq!(mic_node(&mic, &c, Some("usb0")), Some(b.0.join("pcm")));
    // a headset in the socket is not: the USB card hears itself
    let headset = plug("ja", "ja");
    assert_eq!(
        active(&headset.cards(), &c, Some("usb0")).as_deref(),
        Some("usb0")
    );
}

#[test]
fn a_side_follows_the_end_that_is_wanted() {
    let ends = |plugged, used| Ends {
        fixed: "lautsprecher".into(),
        socket: "kopfhoerer".into(),
        plugged,
        used,
        empty: None,
    };
    let (own, socket) = (
        ends(Some(true), (true, false)),
        ends(Some(true), (false, true)),
    );
    assert!(follows(&own, Some("card0")) && !follows(&own, Some("card0-buchse")));
    assert!(follows(&socket, Some("card0-buchse")) && !follows(&socket, Some("card0")));
    assert!(follows(&own, None) && !follows(&own, Some("")) && follows(&socket, Some("")));
    // both play: somebody who wants one of them wants the other silent
    let both = ends(None, (true, true));
    assert!(!follows(&both, Some("card0")) && follows(&both, Some("")));
    // one way only: there is nothing to choose
    assert!(follows(&Ends::default(), Some("card0")));
}

#[test]
fn a_change_is_noticed_once_and_not_asked_for_all_the_time() {
    let b = Bench::new("follower");
    let at = |plugged: &str, used: &str| b.nodes(&[side("ausgang", OUT, plugged, used)]);
    let mut f = Follower::new(at("nein", "fest"));
    let start = Instant::now() + FOLLOW;
    assert!(!f.moved(start), "the first look");
    at("ja", "buchse");
    assert!(!f.moved(start + FOLLOW / 2), "too early");
    assert!(f.moved(start + FOLLOW));
    assert!(!f.moved(start + FOLLOW * 2), "no news");
}

/// A small computer without speakers: its socket, and a monitor that comes and goes.
#[test]
fn a_monitor_that_comes_or_goes_is_noticed_as_fast() {
    const MONITOR: &str = "[pcm-bild]\nspielt=ja\nausgang=displayport\n";
    let b = Bench::new("follower-monitor");
    let at = |card: &str, monitor: &str| {
        b.nodes(&[format!("ausgang=kopfhoerer\n{card}"), monitor.into()])
    };
    let mut now = Instant::now();
    let mut moved = |f: &mut Follower, after: Duration| {
        now += after;
        f.moved(now)
    };
    let (empty, plugged) = ("ausgang-leer=ja\n", "ausgang-leer=nein\n");
    let mut f = Follower::new(at(empty, ""));
    assert!(!moved(&mut f, FOLLOW), "the first look");
    for (card, monitor, what) in [
        (empty, MONITOR, "it came"),
        (plugged, MONITOR, "headphones"),
        (plugged, "", "it went"),
    ] {
        at(card, monitor);
        assert!(moved(&mut f, FOLLOW), "{what}");
        assert!(!moved(&mut f, FOLLOW), "no news");
    }
    // a card that tells nothing: a monitor is noticed no later than by the service, its end at once
    let mut f = Follower::new(at("", ""));
    assert!(!moved(&mut f, FOLLOW));
    at("", MONITOR);
    assert!(!moved(&mut f, FOLLOW) && moved(&mut f, TICK));
    at("", "");
    assert!(moved(&mut f, FOLLOW));
}
