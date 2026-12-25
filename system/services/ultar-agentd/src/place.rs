//! The address of a file the way a model writes it. The tools take `files://<area>/<path>`; a
//! small model also writes `documents/report.docx`, `/areas/documents/report.docx` or
//! `~/report.docx`. Where such a form can mean only one address it is taken as that address –
//! a refusal would cost the person another turn of the model (Gerätelauf 24.12.2026: 10 s).
//!
//! Nothing is opened here and nothing is let through: the result goes through the same check
//! as every address (`office::place_ok`), and the service looks at it again.

use crate::tools::Call;

/// The areas by the names people and models give them.
const AREAS: [(&str, &str); 12] = [
    ("documents", "documents"),
    ("downloads", "downloads"),
    ("desktop", "desktop"),
    ("home", "home"),
    ("~", "home"),
    ("removable", "removable"),
    ("media-pictures", "media-pictures"),
    ("pictures", "media-pictures"),
    ("media-music", "media-music"),
    ("music", "media-music"),
    ("media-videos", "media-videos"),
    ("videos", "media-videos"),
];

/// The arguments of the tools that name a file by its address.
const PLACES: [&str; 6] = ["place", "file", "project", "sheet", "original", "rebuild"];

/// Writes the places in `call` as addresses, where they are spelled in another way.
pub fn settle(call: &mut Call) {
    // (the `file` of the workshop's tools is one inside a project: src/lib.rs)
    let inside = call.tool.starts_with("code_");
    for name in PLACES.iter().filter(|name| !(inside && **name == "file")) {
        if let Some(value) = call.args.get_mut(*name) {
            if let Some(address) = address(value) {
                *value = address;
            }
        }
    }
}

/// `text` as an address, when it is a path below one of the person's areas in another form;
/// `None`: it is an address already, or nothing that can only mean one.
pub fn address(text: &str) -> Option<String> {
    let text = text.trim().trim_matches(['"', '\'', '`']).trim();
    if text.starts_with("files://") {
        return None;
    }
    let mut path = text;
    for before in ["file://", "files:", "/areas/", "./"] {
        path = path.strip_prefix(before).unwrap_or(path);
    }
    let path = path.trim_start_matches('/');
    let (first, rest) = path.split_once('/')?;
    let first = first.to_lowercase();
    let (_, area) = AREAS.iter().find(|(name, _)| *name == first)?;
    let rest = rest.trim_start_matches('/');
    (!rest.is_empty()).then(|| format!("files://{area}/{}", escaped(rest)))
}

/// `path` with the characters that would end an address, or start an escape that is none,
/// written as escapes; one that is an escape already stays.
fn escaped(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for (at, c) in path.char_indices() {
        let hex = path.get(at + 1..at + 3);
        let escape = hex.is_some_and(|h| h.bytes().all(|b| b.is_ascii_hexdigit()));
        match c {
            '%' if !escape => out.push_str("%25"),
            '#' => out.push_str("%23"),
            '?' => out.push_str("%3F"),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_bus::messages::office::place_ok;

    #[test]
    fn every_spelling_of_a_path_is_the_one_address() {
        for spelled in [
            "documents/libreoffice.docx",
            "/documents/libreoffice.docx",
            "./documents/libreoffice.docx",
            "/areas/documents/libreoffice.docx",
            "file:///areas/documents/libreoffice.docx",
            "files:documents/libreoffice.docx",
            "files:/documents/libreoffice.docx",
            "Documents/libreoffice.docx",
            " \"documents/libreoffice.docx\" ",
            "`documents//libreoffice.docx`",
        ] {
            let found = address(spelled);
            assert_eq!(
                found.as_deref(),
                Some("files://documents/libreoffice.docx"),
                "{spelled}"
            );
        }
        let other = |text: &str| address(text).unwrap();
        assert_eq!(other("~/a b.txt"), "files://home/a b.txt");
        assert_eq!(other("pictures/a.png"), "files://media-pictures/a.png");
        assert_eq!(
            other("removable/STICK/a.pdf"),
            "files://removable/STICK/a.pdf"
        );
        assert_eq!(
            other("documents/50% #1?.txt"),
            "files://documents/50%25 %231%3F.txt"
        );
        assert_eq!(other("documents/a%20b.txt"), "files://documents/a%20b.txt");
    }

    #[test]
    fn only_the_arguments_that_name_a_file_are_settled() {
        let settled = |tool: &str, args: &[(&str, &str)]| {
            let mut call = Call::new(tool, args);
            settle(&mut call);
            call
        };
        let read = settled(
            "file_read",
            &[("place", "documents/a.pdf"), ("part", "home/2")],
        );
        assert_eq!(read.arg("place"), "files://documents/a.pdf");
        assert_eq!(read.arg("part"), "home/2");
        let code = [("project", "documents/Apps/x"), ("file", "home/lib.rs")];
        let code = settled("code_read", &code);
        assert_eq!(code.arg("project"), "files://documents/Apps/x");
        assert_eq!(code.arg("file"), "home/lib.rs");
    }

    #[test]
    fn what_can_mean_several_things_stays_as_it_is() {
        for text in [
            "files://documents/a.docx",
            "report.docx",
            "etc/passwd",
            "/etc/passwd",
            "/home/amal/a.docx",
            "documents",
            "documents/",
            "https://example.org/documents/a.pdf",
            "",
        ] {
            let found = address(text);
            // (/home/<person>/… is the person's folder only by chance: it stays an address the
            // service does not find, never one outside the areas)
            assert!(
                found.is_none() || found.as_deref().is_some_and(place_ok),
                "{text}"
            );
        }
        assert_eq!(address("report.docx"), None);
        assert_eq!(address("/etc/passwd"), None);
        // a way out of the areas is still refused by the check every address goes through
        let out = address("documents/../../etc/passwd").unwrap();
        assert!(!place_ok(&out), "{out}");
    }
}
