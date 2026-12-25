//! Codes in the camera's picture: QR codes and the bar codes on goods (`ultar-codes`), where the
//! code is, what it says and what it leads to. What a code says is foreign text: it is shown and
//! asked about, and nothing happens without the person.

use crate::frame::Frame;
use crate::web::WebAddress;
use ultar_bus::messages::mesh::PairJoin;
use ultar_bus::messages::net::NetCode;
pub use ultar_codes::Kind;

/// Width above which the picture is shrunk before the search (a code fills much of the picture
/// when someone holds it up; the search is quick on a small picture).
const WIDE: u32 = 960;
/// Most characters of a code that are shown.
const SHOWN: usize = 160;

/// A code that was read.
#[derive(Clone, PartialEq, Debug)]
pub struct Code {
    /// What kind of code it is.
    pub kind: Kind,
    /// What it says.
    pub text: String,
    /// Its four corners in the picture's pixels.
    pub corners: [(f32, f32); 4],
}

/// What a code leads to.
#[derive(Clone, PartialEq, Debug)]
pub enum Leads {
    /// A web address.
    Web(WebAddress),
    /// A Wi-Fi network.
    Net(NetCode),
    /// A device of the mesh that waits to be paired.
    Pair(PairJoin),
    /// Nowhere: a number or a text.
    Nowhere,
}

impl Code {
    /// What the code leads to. The pairing a device of the mesh shows (a TV box, a desktop) and
    /// a Wi-Fi network are read strictly; the camera only hands them to Settings, where the
    /// person says yes before anything is paired or joined.
    pub fn leads(&self) -> Leads {
        if let Some(join) = PairJoin::from_link(&self.text) {
            return Leads::Pair(join);
        }
        if let Some(net) = NetCode::from_code(&self.text) {
            return Leads::Net(net);
        }
        WebAddress::parse(&self.text).map_or(Leads::Nowhere, Leads::Web)
    }

    /// What the code says, for the line below the picture: on one line, and not all of a long
    /// one.
    pub fn shown(&self) -> String {
        let plain = |c: char| if c.is_control() { ' ' } else { c };
        let mut text: String = self.text.trim().chars().map(plain).take(SHOWN).collect();
        if self.text.trim().chars().nth(SHOWN).is_some() {
            text.push('…');
        }
        text
    }

    /// What the clipboard gets: the text without characters a terminal takes for orders.
    pub fn copied(&self) -> String {
        let kept = |c: &char| !c.is_control() || matches!(c, '\n' | '\t');
        self.text.chars().filter(kept).collect()
    }
}

/// The name of a kind of bar code as it is printed on scanners (`None`: a QR code).
pub const fn bar_name(kind: Kind) -> Option<&'static str> {
    Some(match kind {
        Kind::Qr => return None,
        Kind::Ean13 => "EAN-13",
        Kind::Ean8 => "EAN-8",
        Kind::UpcA => "UPC-A",
        Kind::Code128 => "Code 128",
        Kind::Code39 => "Code 39",
    })
}

/// The first code of the picture that can be read.
pub fn read(frame: &Frame) -> Option<Code> {
    let step = frame.w.div_ceil(WIDE).max(1);
    let (w, h) = ((frame.w / step) as usize, (frame.h / step) as usize);
    let row = frame.w as usize * step as usize;
    let grey = |i: usize| {
        let at = (i / w * row + i % w * step as usize) * 3;
        frame.rgb.get(at..at + 3).map_or(0, crate::frame::luma)
    };
    let gray: Vec<u8> = (0..w * h).map(grey).collect();
    let found = ultar_codes::read(&gray, w, h)?;
    let back = |(x, y): (f32, f32)| (x * step as f32, y * step as f32);
    Some(Code {
        kind: found.kind,
        text: found.text,
        corners: found.corners.map(back),
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn code(text: &str) -> Code {
        Code {
            kind: Kind::Qr,
            text: text.to_owned(),
            corners: [(0.0, 0.0); 4],
        }
    }

    #[test]
    fn a_code_leads_to_one_thing_only() {
        let web = code(" https://ultar.code-craft.tech/x ").leads();
        let Leads::Web(address) = web else {
            panic!("{web:?}");
        };
        assert_eq!(address.host, "ultar.code-craft.tech");
        let net = code("WIFI:S:net;T:WPA;P:secret-word;;").leads();
        assert!(matches!(net, Leads::Net(n) if n.ssid == "net" && n.joinable()));
        let join = PairJoin {
            device: "abcdefghij234567klmn".into(),
            code: "042917".into(),
        };
        assert_eq!(code(&join.link()).leads(), Leads::Pair(join));
        for nowhere in [
            "4006381333931",
            "https://a b",
            "javascript:alert(1)",
            "settings://users",
            "settings://mesh/pair?device=x&code=1",
            "settings://wifi/join?ssid=a&security=open&password=&hidden=0",
        ] {
            assert_eq!(code(nowhere).leads(), Leads::Nowhere, "{nowhere}");
        }
    }

    #[test]
    fn what_a_code_says_is_shown_on_one_line_and_copied_without_orders() {
        assert_eq!(code("a\u{1b}[31m\nb").shown(), "a [31m b");
        assert_eq!(code("a\u{1b}[31m\nb\tc").copied(), "a[31m\nb\tc");
        let long = "x".repeat(200);
        assert_eq!(code(&long).shown().chars().count(), SHOWN + 1);
        assert_eq!(code(&long).copied(), long);
    }

    #[test]
    fn a_picture_without_a_code_has_none() {
        let gray = Frame::new(64, 64, vec![128; 64 * 64 * 3]);
        assert_eq!(gray.and_then(|f| read(&f)), None);
        let tiny = Frame::new(8, 8, vec![0; 8 * 8 * 3]);
        assert_eq!(tiny.and_then(|f| read(&f)), None);
        // wider than the search: shrunk, not refused
        let wide = Frame::new(1921, 40, vec![200; 1921 * 40 * 3]);
        assert_eq!(wide.and_then(|f| read(&f)), None);
    }
}
