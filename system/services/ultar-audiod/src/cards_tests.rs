use super::*;
use ultar_i18n::{Lang, Translator};

/// Nodes in a directory of their own and what the kernel says of them.
struct Bench(PathBuf);

impl Bench {
    fn new(tag: &str) -> Bench {
        let dir = std::env::temp_dir().join(format!("audiod-cards-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("dev")).unwrap();
        Bench(dir)
    }

    /// The cards when exactly the nodes of `report` are there.
    fn cards(&self, report: &str) -> Vec<NodeCard> {
        let dev = self.0.join("dev");
        std::fs::remove_dir_all(&dev).unwrap();
        std::fs::create_dir_all(&dev).unwrap();
        for node in report.lines().filter_map(|l| l.strip_prefix('[')) {
            std::fs::write(dev.join(node.trim_end_matches(']')), b"").unwrap();
        }
        std::fs::write(self.0.join("ton"), report).unwrap();
        self.nodes().cards()
    }

    fn nodes(&self) -> Nodes {
        Nodes::new(&self.0.join("dev/pcm")).described_in(self.0.join("ton"))
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A USB card's section: node, can do, place and what else the kernel says.
fn usb(node: &str, (plays, records): (bool, bool), place: &str, more: &str) -> String {
    let word = |yes| if yes { "ja" } else { "nein" };
    let (plays, records) = (word(plays), word(records));
    format!("[{node}]\nspielt={plays}\nnimmt_auf={records}\nkennung=046d:0a8f\nort={place}\n{more}")
}

const BOTH: (bool, bool) = (true, true);
const LAPTOP: &str = "[pcm]\nspielt=ja\nnimmt_auf=ja\nausgang=lautsprecher\neingang=mikrofon\n";

fn read(names: impl Iterator<Item = Option<DeviceName>>) -> Vec<String> {
    let german = Translator::new(Lang::De);
    names.flatten().map(|n| n.text(&german)).collect()
}

fn outputs(cards: &[NodeCard]) -> Vec<String> {
    read(cards.iter().map(|c| c.plays.clone()))
}

fn inputs(cards: &[NodeCard]) -> Vec<String> {
    read(cards.iter().map(|c| c.records.clone()))
}

#[test]
fn every_device_is_called_by_its_name() {
    let b = Bench::new("names");
    let tv = "[pcm-bild]\nspielt=ja\nnimmt_auf=nein\nausgang=hdmi\nname=LG TV\n";
    let headset = usb(
        "pcm-usb0",
        BOTH,
        "1-2",
        "hersteller=Logitech\nname=Logi H340\n",
    );
    let camera = usb("mic-usb1", (false, true), "1-3", "hersteller=Logitech\n");
    let dac = usb("pcm-usb2", (true, false), "1-4", "");
    let cards = b.cards(&[LAPTOP, tv, &headset, &camera, &dac].concat());
    let play = [
        "Lautsprecher",
        "HDMI: LG TV",
        "Logi H340",
        "Lautsprecher (USB)",
    ];
    assert_eq!(outputs(&cards), play);
    // a converter without a microphone is none
    let hear = ["Eingebautes Mikrofon", "Logi H340", "Logitech USB-Mikrofon"];
    assert_eq!(inputs(&cards), hear);
    // a PC with a socket, a screen that does not say its name
    let pc = "[pcm]\nspielt=ja\nnimmt_auf=nein\nausgang=kopfhoerer\n";
    let screen = "[pcm-bild]\nspielt=ja\nnimmt_auf=nein\nausgang=displayport\nname=\n";
    let cards = b.cards(&[pc, screen].concat());
    assert_eq!(outputs(&cards), ["Kopfhöreranschluss", "DisplayPort"]);
    assert!(inputs(&cards).is_empty());
}

#[test]
fn two_of_the_same_are_told_apart_in_both_lists() {
    let b = Bench::new("two");
    let headset = |node, place| usb(node, BOTH, place, "name=H340\nserie=1\n");
    let mic = usb("mic-usb2", (false, true), "1-4", "name=H340\n");
    let two = [headset("pcm-usb0", "1-2"), headset("pcm-usb1", "1-3"), mic];
    let cards = b.cards(&two.concat());
    assert_eq!(outputs(&cards), ["H340", "H340 2"]);
    assert_eq!(inputs(&cards), ["H340", "H340 2", "H340 3"]);
    let ids: std::collections::BTreeSet<_> = cards.iter().map(|c| &c.id).collect();
    assert_eq!(ids.len(), 3, "{ids:?}");
}

#[test]
fn the_id_stays_with_the_device_and_keeps_its_serial_number() {
    let b = Bench::new("id");
    let one = |node, place, serial| b.cards(&usb(node, BOTH, place, &format!("serie={serial}\n")));
    let at = one("pcm-usb0", "1-2", "S-0815");
    assert_eq!(
        at[0].id,
        format!("usb-046d-0a8f-{:08x}@1-2", short("S-0815"))
    );
    assert_eq!(short("S-0815"), 0x7c2f_e183, "the same in every version");
    // another number of the node, the same id
    assert_eq!(one("pcm-usb3", "1-2", "S-0815")[0].id, at[0].id);
    // somewhere else: found by what names the device
    let moved = one("pcm-usb0", "2-1.4", "S-0815");
    assert_ne!(moved[0].id, at[0].id);
    assert_eq!(again(&at[0].id, &moved), Some(&moved[0]));
    assert_eq!(
        again(&at[0].id, &one("pcm-usb0", "1-2", "S-4711")),
        None,
        "another one"
    );
    // saved before there was a report: the number of the node
    assert_eq!(again("usb0", &moved), Some(&moved[0]));
    assert_eq!(again("usb1", &moved), None);
    assert_eq!(again("mic0", &moved), None);
    assert_eq!(again(BUILT_IN, &moved), None);
}

#[test]
fn without_the_kernels_word_the_nodes_are_the_cards() {
    let b = Bench::new("bare");
    b.cards("[pcm]\n[pcm-usb1]\n[pcm-usb0]\n[mic-usb2]\n[pcm-bild]\n[pcm-mono]\n[pcm-usb]\n[pcm-usbx]\n[hci0]\n");
    std::fs::remove_file(b.0.join("ton")).unwrap();
    let cards = b.nodes().cards();
    let ids: Vec<&str> = cards.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids, [BUILT_IN, DISPLAY, "usb0", "usb1", "mic2"]);
    let play = ["Lautsprecher", "HDMI", "USB-Headset", "USB-Headset 2"];
    assert_eq!(outputs(&cards), play);
    let hear = ["Mikrofon", "USB-Headset", "USB-Headset 2", "USB-Mikrofon"];
    assert_eq!(inputs(&cards), hear);
    assert_eq!(b.nodes().output("usb1"), Some(b.0.join("dev/pcm-usb1")));
    assert_eq!(b.nodes().input("mic2"), Some(b.0.join("dev/mic-usb2")));
    assert_eq!(b.nodes().output("mic2"), None, "it plays nothing");
    assert_eq!(b.nodes().input(DISPLAY), None, "it hears nothing");
    assert_eq!(b.nodes().output(BUILT_IN), Some(b.0.join("dev/pcm")));
}

/// Which card plays where nobody chose any is the first one (OFFEN-PLAN 4.12).
#[test]
fn a_monitor_goes_first_while_nobody_hears_the_computer() {
    let b = Bench::new("monitor");
    let monitor = "[pcm-bild]\nspielt=ja\nnimmt_auf=nein\nausgang=displayport\nname=VX\n";
    let headset = usb("pcm-usb0", BOTH, "1-2", "name=H340\n");
    let ids = |card: &str, others: &[&str]| -> Vec<String> {
        let report = [&["[pcm]\nspielt=ja\nnimmt_auf=ja\n", card], others].concat();
        let cards = b.cards(&report.concat()).into_iter();
        cards.map(|c| c.id[..4].to_owned()).collect()
    };
    let (own, screen, usb) = ("card".to_owned(), "bild".to_owned(), "usb-".to_owned());
    // no speakers, nothing plugged in; then headphones
    let (empty, plugged) = ("ausgang-leer=ja\n", "ausgang-leer=nein\n");
    let first = [screen.clone(), own.clone(), usb.clone()];
    assert_eq!(ids(empty, &[monitor, &headset]), first);
    let behind = [own.clone(), screen, usb.clone()];
    assert_eq!(ids(plugged, &[monitor, &headset]), behind);
    // speakers of its own, or a socket that cannot tell
    assert_eq!(ids("ausgang=lautsprecher\n", &[monitor, &headset]), behind);
    assert_eq!(ids("ausgang=kopfhoerer\n", &[monitor, &headset]), behind);
    // no monitor that plays: a headset waits for somebody to choose it, as ever
    assert_eq!(ids(empty, &[&headset]), [own, usb]);
}
