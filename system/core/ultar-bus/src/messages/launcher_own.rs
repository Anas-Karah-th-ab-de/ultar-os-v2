//! Which app of the system opens a file type (part of the launcher's contract, see
//! [`super::launcher::Resolve`]).

/// The app of the system that opens a file of this type (`file`/`files` URIs, by extension):
/// the office apps each open their own formats, although all of them are "documents" – a
/// PDF belongs in the PDF app and a workbook in the sheet app. The launcher resolves to it
/// when the person's default for the kind is not an installed app that opens files
/// ([`super::launcher::Resolve`]). `None`: the system has no app of its own for the type.
pub fn system_app_of_uri(uri: &str) -> Option<&'static str> {
    let app = match extension_of(uri)?.as_str() {
        "pdf" => "pdf",
        "docx" | "docm" | "dotx" => "doc",
        "xlsx" | "csv" => "sheet",
        "txt" | "md" | "log" | "json" | "toml" | "yaml" | "yml" | "xml" | "ini" | "conf" | "sh"
        | "rs" | "py" | "c" | "h" | "cpp" | "js" | "ts" | "css" | "ftl" => "editor",
        _ => return None,
    };
    Some(app)
}

/// The id of the office suite of the desktop (Ultar Office, `external/ibis-office`).
pub const OFFICE_SUITE: &str = "office-suite";

/// [`OFFICE_SUITE`] when it opens a file of this type: documents, workbooks and presentations
/// of Word, Excel, PowerPoint and of the OpenDocument formats. Where the suite is installed
/// (the desktop) the launcher resolves to it before the system's small apps
/// ([`system_app_of_uri`]), which stay the apps of devices without it (the phone). A PDF stays
/// with the PDF app.
pub fn office_suite_of_uri(uri: &str) -> Option<&'static str> {
    matches!(
        extension_of(uri)?.as_str(),
        "docx"
            | "docm"
            | "dotx"
            | "xlsx"
            | "xlsm"
            | "xltx"
            | "csv"
            | "pptx"
            | "pptm"
            | "ppsx"
            | "potx"
            | "odt"
            | "ods"
            | "odp"
    )
    .then_some(OFFICE_SUITE)
}

/// The lower-case extension of a `file`/`files` URI's last name; `None` for another scheme or
/// a name without one.
fn extension_of(uri: &str) -> Option<String> {
    let (scheme, rest) = uri.split_once(':')?;
    if scheme != "file" && scheme != "files" {
        return None;
    }
    let path = rest.split(['?', '#']).next()?;
    let (stem, ext) = path.rsplit_once('.')?;
    if stem.is_empty() || stem.ends_with('/') || ext.contains('/') {
        return None;
    }
    Some(ext.to_ascii_lowercase())
}

#[cfg(test)]
mod office_suite_tests {
    use super::*;

    #[test]
    fn the_suite_opens_office_formats_and_nothing_else() {
        for uri in [
            "files://documents/a.docx",
            "files://documents/b.XLSX",
            "files://downloads/c.pptx",
            "files://documents/d.odt",
            "file:///x/e.csv",
        ] {
            assert_eq!(office_suite_of_uri(uri), Some(OFFICE_SUITE), "{uri}");
        }
        for uri in [
            "files://documents/a.pdf",
            "files://documents/a.txt",
            "files://documents/docx",
            "https://x.example/a.docx",
            "files://documents/a.docx/",
            "files://documents/.docx",
        ] {
            assert_eq!(office_suite_of_uri(uri), None, "{uri}");
        }
        // the small apps of the system keep their types where the suite is not installed
        assert_eq!(system_app_of_uri("files://documents/a.docx"), Some("doc"));
        assert_eq!(system_app_of_uri("files://documents/a.pptx"), None);
    }
}
