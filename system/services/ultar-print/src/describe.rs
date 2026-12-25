//! What a printer says about itself (`Get-Printer-Attributes`), made into what the apps see.

use crate::address::{self, Target};
use crate::ipp::{Attr, Response};
use ultar_bus::messages::print::{Format, Printer, SheetBack};

/// Longest printer name kept.
const MAX_NAME: usize = 64;

/// Text from outside (a document's or printer's name) as the question shows it: no control
/// characters, no direction overrides, cut to `most` characters.
pub fn shown(text: &str, most: usize) -> String {
    let clean: String = text
        .chars()
        .filter(|c| !matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    clean.trim().chars().take(most).collect()
}

/// The printer as its answer to `Get-Printer-Attributes` describes it; `None` when it takes
/// neither PDF nor PWG raster.
pub fn describe(target: &Target, answer: &Response) -> Option<Printer> {
    let strings = |name: &str| strings(answer, name);
    let offered = strings("document-format-supported");
    let mut formats = Vec::new();
    if offered
        .iter()
        .any(|f| f.eq_ignore_ascii_case("application/pdf"))
    {
        formats.push(Format::Pdf);
    }
    if offered
        .iter()
        .any(|f| f.eq_ignore_ascii_case("image/pwg-raster"))
    {
        formats.push(Format::PwgRaster);
    }
    if formats.is_empty() {
        return None;
    }
    let name = ["printer-info", "printer-make-and-model", "printer-name"]
        .iter()
        .flat_map(|n| strings(n))
        .map(|n| shown(&n, MAX_NAME))
        .find(|n| !n.is_empty())
        .unwrap_or_else(|| target.host.clone());
    let mut resolutions: Vec<u32> = answer
        .get("pwg-raster-document-resolution-supported")
        .map(|a| a.resolutions())
        .unwrap_or_default()
        .into_iter()
        .filter(|r| (72..=1200).contains(r))
        .collect();
    resolutions.sort_unstable();
    resolutions.dedup();
    resolutions.truncate(8);
    let sides = strings("sides-supported");
    let sides = |wanted: &str| sides.iter().any(|s| s == wanted);
    Some(Printer {
        id: 0,
        name,
        address: target.uri(),
        formats,
        color: answer.get("color-supported").and_then(|a| a.boolean()) == Some(true),
        duplex: sides("two-sided-long-edge"),
        resolutions,
        short_edge: sides("two-sided-short-edge"),
        sheet_back: sheet_back(&strings("pwg-raster-document-sheet-back")),
        page_ranges: answer.get("page-ranges-supported").and_then(Attr::boolean) == Some(true),
        secure: target.secure,
    })
}

fn strings(answer: &Response, name: &str) -> Vec<String> {
    let attr = answer.get(name);
    attr.map(|a| a.strings().map(str::to_owned).collect())
        .unwrap_or_default()
}

/// How it wants the back of a sheet drawn; "as the front" when it does not say.
fn sheet_back(said: &[String]) -> SheetBack {
    match said.first().map(String::as_str) {
        Some("flipped") => SheetBack::Flipped,
        Some("rotated") => SheetBack::Rotated,
        Some("manual-tumble") => SheetBack::ManualTumble,
        _ => SheetBack::Normal,
    }
}

/// Where the printer at `target` says it can be reached encrypted (`printer-uri-supported`
/// beside `uri-security-supported`, RFC 8011 §5.4.1): only its ports and paths are taken, the
/// host stays the one the person added.
pub fn encrypted_ways(target: &Target, answer: &Response) -> Vec<Target> {
    let uris = strings(answer, "printer-uri-supported");
    let security = strings(answer, "uri-security-supported");
    let mut ways: Vec<Target> = Vec::new();
    for (uri, security) in uris.iter().zip(&security) {
        if security != "tls" {
            continue;
        }
        let Some(named) = address::parse(uri) else {
            continue;
        };
        let way = target.secured(named.port, &named.path);
        if !ways.contains(&way) {
            ways.push(way);
        }
    }
    ways
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipp::tag;

    fn attr(name: &str, t: u8, values: &[&[u8]]) -> Attr {
        Attr {
            group: 4,
            name: name.into(),
            values: values.iter().map(|v| (t, v.to_vec())).collect(),
        }
    }

    #[test]
    fn a_printer_is_described_by_what_it_answers() {
        let target = address::parse("192.168.1.20").unwrap();
        let answer = Response {
            status: 0,
            id: 1,
            attrs: vec![
                attr("printer-info", tag::NAME, &[b" B\xc3\xbcro\n\xe2\x80\xae "]),
                attr(
                    "document-format-supported",
                    tag::MIME,
                    &[b"image/urf", b"image/pwg-raster", b"application/PDF"],
                ),
                attr("color-supported", tag::BOOLEAN, &[&[1]]),
                attr(
                    "sides-supported",
                    tag::KEYWORD,
                    &[b"one-sided", b"two-sided-long-edge"],
                ),
                attr(
                    "pwg-raster-document-resolution-supported",
                    tag::RESOLUTION,
                    &[
                        &[0, 0, 2, 88, 0, 0, 2, 88, 3],
                        &[0, 0, 1, 44, 0, 0, 1, 44, 3],
                        &[0, 0, 0, 1, 0, 0, 0, 1, 3],
                    ],
                ),
            ],
        };
        let p = describe(&target, &answer).unwrap();
        assert_eq!(p.name, "Büro");
        assert_eq!(p.address, "ipp://192.168.1.20:631/ipp/print");
        assert_eq!(p.formats, [Format::Pdf, Format::PwgRaster]);
        assert!(p.color && p.duplex);
        assert_eq!(p.resolutions, [300, 600]);
        let only_urf = Response {
            attrs: vec![attr(
                "document-format-supported",
                tag::MIME,
                &[b"image/urf"],
            )],
            ..answer
        };
        assert!(describe(&target, &only_urf).is_none());
    }
}
