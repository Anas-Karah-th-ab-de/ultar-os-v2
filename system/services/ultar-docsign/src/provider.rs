//! The provider of time stamps the owner of the device has entered
//! (`/etc/ultar/timestamp.toml`): its address, for the service that asks it, and the
//! authority its certificates have to lead to, for the service that judges the answer. Both
//! are empty as Ultar OS is delivered: signatures then carry no time stamp and nothing is
//! asked anywhere.

use crate::tsp::Trust;
use std::path::Path;

/// Longest file read: the settings, a certificate.
const MAX_FILE: u64 = 64 * 1024;
/// Longest address.
const MAX_URL: usize = 2048;

/// A provider.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Provider {
    /// Where it takes requests (`http://…` or `https://…`).
    pub url: String,
    /// The file with the authority's certificate (DER).
    pub authority: std::path::PathBuf,
}

fn read(path: &Path) -> Option<Vec<u8>> {
    let small = std::fs::metadata(path).ok()?.len() <= MAX_FILE;
    small.then(|| std::fs::read(path).ok()).flatten()
}

impl Provider {
    /// The provider in the file at `path`; `None` when none is entered or the file is not in
    /// order (then there are no time stamps, never unchecked ones).
    pub fn read(path: &Path) -> Option<Provider> {
        let text = String::from_utf8(read(path)?).ok()?;
        Provider::parse(&text)
    }

    /// The provider in the text of such a file.
    pub fn parse(text: &str) -> Option<Provider> {
        let table: toml::Table = text.parse().ok()?;
        let entry = |key: &str| table.get(key).and_then(|v| v.as_str()).unwrap_or_default();
        let (url, authority) = (entry("url").trim(), entry("authority").trim());
        let web = url.starts_with("https://") || url.starts_with("http://");
        let plain = url.len() <= MAX_URL && url.bytes().all(|b| b.is_ascii_graphic());
        (web && plain && !authority.is_empty()).then(|| Provider {
            url: url.to_owned(),
            authority: authority.into(),
        })
    }

    /// The authority, when its certificate can be read.
    pub fn trust(&self) -> Option<Trust> {
        Trust::new(read(&self.authority)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_provider_needs_an_address_and_an_authority() {
        let of = |url: &str, authority: &str| {
            Provider::parse(&format!("url = \"{url}\"\nauthority = \"{authority}\"\n"))
        };
        let good = of("https://stamp.example/tsr", "/etc/ultar/stamp.der").unwrap();
        assert_eq!(good.url, "https://stamp.example/tsr");
        assert!(
            of("http://stamp.example", "/a").is_some(),
            "the answer is signed"
        );
        for (url, authority) in [
            ("", ""),
            ("", "/a"),
            ("https://stamp.example", ""),
            ("ftp://stamp.example", "/a"),
            ("https://stamp.example/a b", "/a"),
        ] {
            assert_eq!(of(url, authority), None, "{url} {authority}");
        }
        assert_eq!(Provider::parse("url = 5"), None);
        assert_eq!(Provider::parse("not a table"), None);
    }

    #[test]
    fn the_delivered_file_names_nobody() {
        let file = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../rootfs/etc/ultar/timestamp.toml"
        );
        let text = std::fs::read_to_string(file).unwrap();
        let table: toml::Table = text.parse().unwrap();
        assert_eq!(table.len(), 2);
        assert_eq!(Provider::read(Path::new(file)), None);
    }
}
