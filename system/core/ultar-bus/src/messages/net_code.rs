//! A Wi-Fi network as its QR code says it (`WIFI:T:WPA;S:name;P:password;;`, on routers, in
//! hotels, on other phones), and the address Settings is opened with to join it.
//!
//! The camera reads the code and hands [`NetCode::link`] to Settings; there the person sees the
//! name of the network and says yes, before anything is joined. What a code says is foreign
//! input: it is read strictly, every length is bounded, and what this device cannot join (WEP,
//! a sign-in with a user name) is named as such instead of being tried.

use super::{Secret, WifiSecurity};

/// How the text of the code begins (written in any case).
const CODE: &str = "WIFI:";
/// The address for Settings.
const LINK: &str = "settings://wifi/join?";
/// Longest text that is looked at.
const MAX_CODE: usize = 1024;
/// Longest name of a network in bytes (IEEE 802.11).
pub const MAX_SSID: usize = 32;
/// Longest password in bytes (64 hexadecimal digits).
pub const MAX_PASSWORD: usize = 64;

/// A network to join, as a code says it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct NetCode {
    /// Its name.
    pub ssid: String,
    /// Its security.
    pub security: WifiSecurity,
    /// Its password; empty where there is none, or where the code leaves it out.
    pub password: Secret,
    /// It does not send its name.
    pub hidden: bool,
}

/// The parts `X:value;` of a code; a backslash takes the next character as it is.
fn parts(text: &str) -> Vec<(String, String)> {
    let (mut out, mut name, mut value) = (Vec::new(), None, String::new());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match (c, &name) {
            ('\\', _) => value.extend(chars.next()),
            (':', None) => name = Some(std::mem::take(&mut value)),
            // an empty part ends the code
            (';', None) => break,
            (';', Some(_)) => {
                out.extend(name.take().map(|n| (n, std::mem::take(&mut value))));
            }
            _ => value.push(c),
        }
    }
    out.extend(name.map(|n| (n, value)));
    out
}

/// A name or password of hexadecimal digits only stands in quotes, so that nobody reads it as
/// the bytes it could stand for.
fn unquoted(value: String) -> String {
    let inner = value.strip_prefix('"').and_then(|v| v.strip_suffix('"'));
    match inner {
        Some(hex) if !hex.is_empty() && hex.bytes().all(|b| b.is_ascii_hexdigit()) => {
            hex.to_owned()
        }
        _ => value,
    }
}

/// The security the part `T` names; a code without it is of an open network, unless it names a
/// password.
fn security(kind: Option<&str>, password: bool, account: bool) -> Option<WifiSecurity> {
    let kind = kind.unwrap_or_default().to_ascii_uppercase();
    Some(match kind.as_str() {
        _ if account || kind.contains("EAP") => WifiSecurity::Enterprise,
        "" if password => WifiSecurity::Wpa2Personal,
        "" | "NOPASS" => WifiSecurity::Open,
        "WEP" => WifiSecurity::Legacy,
        "SAE" | "WPA3" => WifiSecurity::Wpa3Personal,
        k if k.starts_with("WPA") => WifiSecurity::Wpa2Personal,
        _ => return None,
    })
}

/// The word of the address for a security that can be joined.
const WORDS: [(WifiSecurity, &str); 3] = [
    (WifiSecurity::Open, "open"),
    (WifiSecurity::Wpa2Personal, "wpa2"),
    (WifiSecurity::Wpa3Personal, "wpa3"),
];

fn encode(text: &str) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(char::from(b));
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

fn decode(text: &str) -> Option<String> {
    let (mut out, mut bytes) = (Vec::new(), text.bytes());
    while let Some(b) = bytes.next() {
        out.push(if b == b'%' {
            let mut digit = || char::from(bytes.next()?).to_digit(16);
            u8::try_from(digit()? * 16 + digit()?).ok()?
        } else {
            b
        });
    }
    String::from_utf8(out).ok()
}

impl NetCode {
    /// The network a code's text names; `None` when it is no such code, or none that can be
    /// told to a person (no name, a control character, too long, a part twice).
    pub fn from_code(text: &str) -> Option<NetCode> {
        let text = text.trim();
        let head = text.get(..CODE.len())?;
        if text.len() > MAX_CODE || !head.eq_ignore_ascii_case(CODE) {
            return None;
        }
        let (mut kind, mut ssid, mut password, mut hidden) = (None, None, None, None);
        let mut account = false;
        for (name, value) in parts(&text[CODE.len()..]) {
            let slot = match name.to_ascii_uppercase().as_str() {
                "T" => &mut kind,
                "S" => &mut ssid,
                "P" => &mut password,
                "H" => &mut hidden,
                // a sign-in with a user name
                "E" | "A" | "I" => {
                    account |= !value.is_empty();
                    continue;
                }
                _ => continue,
            };
            if slot.replace(value).is_some() {
                return None;
            }
        }
        let password = unquoted(password.unwrap_or_default());
        let code = NetCode {
            ssid: unquoted(ssid?),
            security: security(kind.as_deref(), !password.is_empty(), account)?,
            password: Secret::new(password),
            hidden: hidden.is_some_and(|h| h.eq_ignore_ascii_case("true") || h == "1"),
        };
        code.fits().then_some(code)
    }

    /// Whether name and password can be those of a network.
    fn fits(&self) -> bool {
        let plain = |t: &str| !t.chars().any(char::is_control);
        (1..=MAX_SSID).contains(&self.ssid.len())
            && self.password.len() <= MAX_PASSWORD
            && plain(&self.ssid)
            && plain(self.password.expose())
    }

    /// Whether this device can join it.
    pub fn joinable(&self) -> bool {
        WORDS.iter().any(|(s, _)| *s == self.security)
    }

    /// The address that opens Settings at the question about this network; `None` for one that
    /// cannot be joined. It carries the password: it goes to Settings and nowhere else, never
    /// into a log or onto the clipboard.
    pub fn link(&self) -> Option<String> {
        let (_, word) = WORDS.iter().find(|(s, _)| *s == self.security)?;
        let (ssid, password) = (encode(&self.ssid), encode(self.password.expose()));
        let hidden = u8::from(self.hidden);
        Some(format!(
            "{LINK}ssid={ssid}&security={word}&password={password}&hidden={hidden}"
        ))
    }

    /// Reads [`NetCode::link`]; `None` for everything else.
    pub fn from_link(link: &str) -> Option<NetCode> {
        let query = link.trim().strip_prefix(LINK)?;
        let mut parts = query.split('&');
        let mut part = |name: &str| parts.next()?.strip_prefix(name)?.strip_prefix('=');
        let (ssid, word) = (part("ssid")?, part("security")?);
        let (password, hidden) = (part("password")?, part("hidden")?);
        let (security, _) = *WORDS.iter().find(|(_, w)| *w == word)?;
        let code = NetCode {
            ssid: decode(ssid)?,
            security,
            password: Secret::new(decode(password)?),
            hidden: match hidden {
                "0" => false,
                "1" => true,
                _ => return None,
            },
        };
        (parts.next().is_none() && code.fits()).then_some(code)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Option<(String, WifiSecurity, String, bool)> {
        let c = NetCode::from_code(text)?;
        let password = c.password.expose().to_owned();
        Some((c.ssid.clone(), c.security, password, c.hidden))
    }

    #[test]
    fn a_code_names_its_network() {
        use WifiSecurity::{Enterprise, Legacy, Open, Wpa2Personal, Wpa3Personal};
        let net = |s: &str, w, p: &str, h| Some((s.to_owned(), w, p.to_owned(), h));
        for (text, wanted) in [
            (
                "WIFI:T:WPA;S:Home;P:correct horse;;",
                net("Home", Wpa2Personal, "correct horse", false),
            ),
            // in any order, hidden, with the characters that are written behind a backslash
            (
                r#"wifi:S:caf\;e\:\\\,\";P:a\;b;H:true;T:WPA2;;"#,
                net("caf;e:\\,\"", Wpa2Personal, "a;b", true),
            ),
            ("WIFI:T:nopass;S:Gast;;", net("Gast", Open, "", false)),
            ("WIFI:S:شبكة البيت;;", net("شبكة البيت", Open, "", false)),
            (
                "WIFI:S:x;P:12345678",
                net("x", Wpa2Personal, "12345678", false),
            ),
            (
                "WIFI:T:SAE;S:x;P:12345678;;",
                net("x", Wpa3Personal, "12345678", false),
            ),
            // a name of hexadecimal digits in quotes; other quotes belong to the name
            (
                "WIFI:T:WPA;S:\"ABCD\";P:\"0011\";;",
                net("ABCD", Wpa2Personal, "0011", false),
            ),
            ("WIFI:S:\"mine\";;", net("\"mine\"", Open, "", false)),
            // the password is asked for
            ("WIFI:T:WPA;S:x;;", net("x", Wpa2Personal, "", false)),
            (
                "WIFI:T:WEP;S:old;P:abcde;;",
                net("old", Legacy, "abcde", false),
            ),
            (
                "WIFI:T:WPA2-EAP;S:uni;E:PEAP;I:me;P:pw;;",
                net("uni", Enterprise, "pw", false),
            ),
            (
                "WIFI:T:WPA;S:uni;I:me;P:pw;;",
                net("uni", Enterprise, "pw", false),
            ),
        ] {
            assert_eq!(read(text), wanted, "{text}");
        }
    }

    #[test]
    fn nothing_else_is_taken_for_a_network() {
        let long = "x".repeat(33);
        for wrong in [
            String::new(),
            "WIFI:".into(),
            "WIFI:;;".into(),
            "WIFI:T:WPA;P:12345678;;".into(),
            "WIFI:S:;;".into(),
            "WIFI:S:a;S:b;;".into(),
            "WIFI:T:WPA;S:a;P:1;P:2;;".into(),
            "WIFI:T:other;S:a;;".into(),
            "WIFI:S:a\u{7}b;;".into(),
            "https://example.org/WIFI:S:a;;".into(),
            "WIFİ:S:a;;".into(),
            format!("WIFI:S:{long};;"),
            format!("WIFI:T:WPA;S:a;P:{};;", "x".repeat(65)),
            format!("WIFI:S:a;X:{};;", "x".repeat(MAX_CODE)),
        ] {
            assert_eq!(read(&wrong), None, "{wrong}");
        }
    }

    #[test]
    fn the_address_for_settings_is_read_back_and_nothing_else_is_taken() {
        let code = NetCode {
            ssid: "Café & Bar شبكة".into(),
            security: WifiSecurity::Wpa2Personal,
            password: Secret::new("a%b&c=d e".into()),
            hidden: true,
        };
        let link = code.link().unwrap();
        assert!(link.is_ascii() && !link.contains(' '), "{link}");
        assert_eq!(NetCode::from_link(&link), Some(code.clone()));
        let open = NetCode::from_code("WIFI:S:Gast;;").unwrap();
        let short = "settings://wifi/join?ssid=Gast&security=open&password=&hidden=0";
        assert_eq!(open.link().as_deref(), Some(short));
        assert_eq!(NetCode::from_link(short), Some(open));
        for wrong in [
            "",
            "settings://wifi",
            "settings://mesh/pair?device=abcdefghij234567klmn&code=042917",
            "settings://wifi/join?ssid=a&security=open&password=",
            "settings://wifi/join?security=open&ssid=a&password=&hidden=0",
            "settings://wifi/join?ssid=&security=open&password=&hidden=0",
            "settings://wifi/join?ssid=a&security=wep&password=&hidden=0",
            "settings://wifi/join?ssid=a&security=open&password=&hidden=2",
            "settings://wifi/join?ssid=a&security=open&password=&hidden=0&x=1",
            "settings://wifi/join?ssid=%&security=open&password=&hidden=0",
            "settings://wifi/join?ssid=%0A&security=open&password=&hidden=0",
            "settings://wifi/join?ssid=%FF&security=open&password=&hidden=0",
        ] {
            assert_eq!(NetCode::from_link(wrong), None, "{wrong}");
        }
        // what cannot be joined has no address
        let old = NetCode::from_code("WIFI:T:WEP;S:old;P:abcde;;").unwrap();
        assert!(!old.joinable() && old.link().is_none());
        assert!(!format!("{old:?}").contains("abcde"), "never in a log");
    }
}
