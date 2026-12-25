//! A web address in a code. Nobody sees where a printed code leads, so the camera shows it and
//! asks before the browser opens it: the name of the site alone and large, the whole address
//! below it, and a word of warning where a name is easily mistaken for another.

/// Longest address the launcher takes.
const MAX: usize = ultar_bus::messages::launcher::MAX_URI;

/// What makes an address worth a second look.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Beware {
    /// The connection is not encrypted.
    Plain,
    /// Something that looks like a name stands before the real one
    /// (`https://bank.example@other.example/`).
    Masked,
    /// The name has letters that can look like others (Cyrillic, `xn--…`).
    Letters,
}

/// Where a code leads.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct WebAddress {
    /// The whole address, as the code says it.
    pub whole: String,
    /// The name of the site, as the browser will understand it.
    pub host: String,
}

/// `text` without the scheme when it is a web address, and whether it is encrypted.
fn rest(text: &str) -> Option<(&str, bool)> {
    let (scheme, rest) = text.split_once("://")?;
    if scheme.eq_ignore_ascii_case("https") {
        return Some((rest, true));
    }
    scheme.eq_ignore_ascii_case("http").then_some((rest, false))
}

/// The part before the path. A backslash ends it as a slash does: browsers read it so.
fn authority(rest: &str) -> &str {
    rest.split(['/', '?', '#', '\\']).next().unwrap_or_default()
}

impl WebAddress {
    /// The web address `text` is; `None` for anything else.
    pub fn parse(text: &str) -> Option<WebAddress> {
        let whole = text.trim();
        let odd = |c: char| c.is_whitespace() || c.is_control();
        if whole.len() > MAX || whole.contains(odd) {
            return None;
        }
        let (rest, _) = rest(whole)?;
        let name = authority(rest).rsplit('@').next().unwrap_or_default();
        // the port; an IPv6 address stands in brackets and has colons of its own
        let host = match name.rsplit_once(':') {
            Some((host, port)) if port.bytes().all(|b| b.is_ascii_digit()) => host,
            _ => name,
        };
        let host = host.to_lowercase();
        let named = host.chars().any(char::is_alphanumeric);
        named.then(|| WebAddress {
            whole: whole.to_owned(),
            host,
        })
    }

    /// What the person is warned of, the gravest first.
    pub fn beware(&self) -> Option<Beware> {
        let (rest, encrypted) = rest(&self.whole)?;
        if authority(rest).contains('@') {
            return Some(Beware::Masked);
        }
        let foreign = |part: &str| part.starts_with("xn--") || !part.is_ascii();
        if self.host.split('.').any(foreign) {
            return Some(Beware::Letters);
        }
        (!encrypted).then_some(Beware::Plain)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn the_name_is_the_one_the_browser_goes_to() {
        for (text, host, beware) in [
            (
                "https://ultar.code-craft.tech/hilfe?x=1",
                "ultar.code-craft.tech",
                None,
            ),
            (" HTTPS://Example.ORG ", "example.org", None),
            ("https://example.org:8443/a", "example.org", None),
            ("https://[2001:db8::1]:443/", "[2001:db8::1]", None),
            ("https://[2001:db8::1]/", "[2001:db8::1]", None),
            ("http://example.org", "example.org", Some(Beware::Plain)),
            // another name before the "@", a path that looks like a name, a backslash
            (
                "https://bank.example@evil.example/",
                "evil.example",
                Some(Beware::Masked),
            ),
            (
                "https://bank.example:x@evil.example",
                "evil.example",
                Some(Beware::Masked),
            ),
            ("https://evil.example/@bank.example", "evil.example", None),
            ("https://evil.example\\@bank.example/", "evil.example", None),
            ("https://evil.example#@bank.example", "evil.example", None),
            (
                "https://xn--pypal-4ve.com/",
                "xn--pypal-4ve.com",
                Some(Beware::Letters),
            ),
            (
                "https://p\u{430}ypal.com/",
                "p\u{430}ypal.com",
                Some(Beware::Letters),
            ),
        ] {
            let address = WebAddress::parse(text).unwrap_or_else(|| panic!("{text}"));
            assert_eq!(address.host, host, "{text}");
            assert_eq!(address.beware(), beware, "{text}");
            assert_eq!(address.whole, text.trim());
        }
    }

    #[test]
    fn nothing_else_is_a_web_address() {
        for text in [
            "",
            "example.org",
            "https://",
            "https:///path",
            "https://@/",
            "https://a b",
            "https://a\nb",
            "javascript:alert(1)",
            "file:///etc/passwd",
            "settings://users",
            "WIFI:S:net;;",
        ] {
            assert_eq!(WebAddress::parse(text), None, "{text}");
        }
        let long = format!("https://example.org/{}", "a".repeat(MAX));
        assert_eq!(WebAddress::parse(&long), None);
    }
}
