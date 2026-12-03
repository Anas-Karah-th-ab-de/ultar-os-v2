//! Which app of the system opens a file type (part of the launcher's contract, see
//! [`super::launcher::Resolve`]).

/// The app of the system that opens a file of this type (`file`/`files` URIs, by extension):
/// the office apps each open their own formats, although all of them are "documents" – a
/// PDF belongs in the PDF app and a workbook in the sheet app. The launcher resolves to it
/// when the person's default for the kind is not an installed app that opens files
/// ([`super::launcher::Resolve`]). `None`: the system has no app of its own for the type.
pub fn system_app_of_uri(uri: &str) -> Option<&'static str> {
    let (scheme, rest) = uri.split_once(':')?;
    if scheme != "file" && scheme != "files" {
        return None;
    }
    let path = rest.split(['?', '#']).next()?;
    let (stem, ext) = path.rsplit_once('.')?;
    if stem.is_empty() || stem.ends_with('/') || ext.contains('/') {
        return None;
    }
    let app = match ext.to_ascii_lowercase().as_str() {
        "pdf" => "pdf",
        "docx" | "docm" | "dotx" => "doc",
        "xlsx" | "csv" => "sheet",
        "txt" | "md" | "log" | "json" | "toml" | "yaml" | "yml" | "xml" | "ini" | "conf" | "sh"
        | "rs" | "py" | "c" | "h" | "cpp" | "js" | "ts" | "css" | "ftl" => "editor",
        _ => return None,
    };
    Some(app)
}
