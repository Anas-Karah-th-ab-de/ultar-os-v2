//! Starter of Ultar Office: the program a signed store package names as `exec = "/app/ultar-office-suite"`.
//!
//! The office suite itself is ibisOffice (AGPL-3.0, ibis inc.; `external/ibis-office/README.md`), a Linux
//! program linked against the bundle's own C library. This starter runs in the app's cell and only prepares
//! the start: it turns the `files://<area>/<path>` addresses of the launcher into paths below the cell's
//! areas, points the program at its data area and starts it. The program shows its windows itself through the
//! Ultar compositor (the client in `patches/forks/gpui-pre-linux`) and draws with the Vulkan drivers of the
//! system's own graphics packages, shipped in the package ([`RUNTIME`]). The starter reads no file;
//! it opens the documents of the start only to offer them for handing over to another device of
//! the person ([`document`]).
//!
//! The same package holds `ultar-office-agent`, the bus service `office` through which the local helper reads
//! and changes documents ([`agent`], [`run`]).
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod agent;
pub mod describe;
pub mod run;

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Longest address taken.
pub const MAX_URI: usize = 4096;
/// Most files opened by one start.
pub const MAX_FILES: usize = 16;
/// The program's own runtime below the bundle: loader, C library, Vulkan loader and Mesa's Vulkan drivers, taken
/// from the system's packages when the store package is built (`prepare-payload.sh`; built by
/// `tools/ultar-paketbau/pakete/{grafik,buero}-laufzeit`). Nothing outside `/app` is needed to start.
pub const RUNTIME: &str = "runtime";
/// The loader in the runtime's `lib`.
pub const LOADER: &str = "ld-linux-x86-64.so.2";
/// The Vulkan driver's description file in the runtime's `icd`: Mesa's software driver. An app's cell holds no
/// graphics device, so the program draws on the processor and hands the finished picture to the compositor.
pub const DRIVERS: [&str; 1] = ["lvp.json"];
/// Where the package keeps ibisOffice, its loader and its libraries below `/app` (the store's packer ships a crate's `assets`).
pub const BUNDLE: &str = "assets";

/// Why the start was refused; the number is the exit code when nobody could tell the person.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// An argument is not a `files://` address below the areas (exit 64).
    Address,
    /// More than [`MAX_FILES`] files (exit 64).
    TooMany,
    /// The package has no program (exit 66).
    Bundle,
}

impl Refusal {
    pub const fn exit_code(self) -> u8 {
        match self {
            Self::Address | Self::TooMany => 64,
            Self::Bundle => 66,
        }
    }

    /// The i18n key of the message (texts: the desktop shell's catalogue, `desk.office-suite.*`).
    pub const fn key(self) -> &'static str {
        match self {
            Self::Address => "desk.office-suite.error.address",
            Self::TooMany => "desk.office-suite.error.too-many",
            Self::Bundle => "desk.office-suite.error.bundle",
        }
    }

    /// The i18n key of what the person can do about it (the same catalogue).
    pub const fn body_key(self) -> &'static str {
        match self {
            Self::Address => "desk.office-suite.error.address.body",
            Self::TooMany => "desk.office-suite.error.too-many.body",
            Self::Bundle => "desk.office-suite.error.bundle.body",
        }
    }
}

/// The notification that tells the person why the start was refused: the shell shows it with
/// the texts of its catalogue ([`Refusal::key`], [`Refusal::body_key`]).
pub fn refusal_notice(refusal: Refusal) -> ultar_bus::messages::notify::Post {
    use ultar_bus::messages::notify::{Body, Category, Post, Urgency};
    Post {
        urgency: Urgency::Normal,
        category: Category::App,
        app_id: "office-suite".to_owned(),
        title: ultar_bus::Text::key(refusal.key()),
        body: Body::Localized(ultar_bus::Text::key(refusal.body_key())),
        actions: Vec::new(),
    }
}

/// The launcher's variable with the address a fresh start shall open (not the command line).
pub const OPEN_ENV: &str = "ULTAR_OPEN_URI";

/// What a start asks to open: the launcher's address first, then the arguments, each once.
pub fn requests(open: Option<String>, args: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    for uri in open.into_iter().chain(args) {
        if !uri.is_empty() && !all.contains(&uri) {
            all.push(uri);
        }
    }
    all
}

/// The path of the file a `files://` address names below `areas`; `None` for anything else
/// (no `.`/`..`, no empty area, no control characters). The same rule as the system's own apps.
pub fn path_of(uri: &str, areas: &Path) -> Option<PathBuf> {
    if uri.len() > MAX_URI || uri.chars().any(char::is_control) {
        return None;
    }
    // a place inside the document (`#…`, as the system's own apps take it) is not part of the file
    let uri = uri.split_once('#').map_or(uri, |(file, _)| file);
    let rest = uri.strip_prefix("files://")?;
    let mut path = areas.to_path_buf();
    let mut parts = 0;
    for raw in rest.split('/').filter(|p| !p.is_empty()) {
        let part = decode(raw)?;
        if part == "." || part == ".." || part.contains('/') || part.contains('\0') {
            return None;
        }
        path.push(part);
        parts += 1;
    }
    (parts >= 2).then_some(path)
}

/// The document the office shows after a start with `uri`: its address without a place in it, its
/// name (the window's title has it) and its path below `areas`. The starter tells the device mesh
/// so, for "continue on another device" (`ultar_pick::opened`): the office itself says nothing.
pub fn document(uri: &str, areas: &Path) -> Option<(String, String, PathBuf)> {
    let path = path_of(uri, areas)?;
    let address = uri.split_once('#').map_or(uri, |(file, _)| file);
    let name = path.file_name()?.to_str()?.to_owned();
    Some((address.to_owned(), name, path))
}

/// `%XX` decoded; `None` when the result is not UTF-8 or an escape is cut short.
fn decode(raw: &str) -> Option<String> {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = raw.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// What the cell gives the starter.
#[derive(Debug, Clone)]
pub struct Place {
    /// The package's programs, read-only (`/app`).
    pub app: PathBuf,
    /// The app's own data, writable (`/data`).
    pub data: PathBuf,
    /// The granted areas (`ULTAR_AREAS`).
    pub areas: PathBuf,
    /// The app id (`ULTAR_APP_ID`).
    pub app_id: String,
    /// The language of the session (`ULTAR_LANG`: `ar`, `en`, `de`).
    pub language: String,
}

/// The program to start, its arguments and the variables it gets on top of the cell's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Start {
    pub program: PathBuf,
    /// The loader's own arguments and the office program (`args[..lead]`), then the files.
    pub args: Vec<OsString>,
    pub lead: usize,
    pub env: Vec<(&'static str, OsString)>,
}

/// The start for `uris` (the launcher's arguments): the graphics package's loader runs ibisOffice with the files as paths.
pub fn plan(place: &Place, uris: &[String]) -> Result<Start, Refusal> {
    if uris.len() > MAX_FILES {
        return Err(Refusal::TooMany);
    }
    let mut files = Vec::with_capacity(uris.len());
    for uri in uris {
        files.push(path_of(uri, &place.areas).ok_or(Refusal::Address)?);
    }
    let bundle = place.app.join(BUNDLE);
    // The program is linked for the C library of the system's graphics package and is started by that
    // library's loader, both shipped in the package: no library of the device is used.
    let runtime = bundle.join(RUNTIME);
    let lib = runtime.join("lib");
    let mut args: Vec<OsString> = vec![
        "--library-path".into(),
        lib.clone().into(),
        bundle.join("libexec/ibisOffice").into(),
    ];
    let lead = args.len();
    args.extend(files.into_iter().map(OsString::from));
    let program = lib.join(LOADER);
    let drivers = DRIVERS
        .map(|d| runtime.join("icd").join(d).to_string_lossy().into_owned())
        .join(":");
    let data = |sub: &str| OsString::from(place.data.join(sub));
    let env = vec![
        ("HOME", place.data.clone().into()),
        ("XDG_CONFIG_HOME", data("config")),
        ("XDG_DATA_HOME", data("share")),
        ("XDG_CACHE_HOME", data("cache")),
        // The package's own Vulkan drivers and no others.
        ("VK_DRIVER_FILES", drivers.into()),
        // The package's own fonts (Arabic and Latin; the program finds no others on a device without system fonts)
        // and the system's, when it has some.
        ("FONTCONFIG_FILE", bundle.join("fonts/fonts.conf").into()),
        // The package's own file window ("Open", "Save as").
        (
            "ULTAR_OFFICE_PICK",
            place.app.join("ultar-office-pick").into(),
        ),
        // The program that tells the person a link's address was copied (the window's client starts it).
        (
            "ULTAR_OFFICE_AGENT",
            place.app.join("ultar-office-agent").into(),
        ),
        // The program shows the Arabic words when the session's language is Arabic.
        ("LANG", locale_of(&place.language).into()),
    ];
    Ok(Start {
        program,
        args,
        lead,
        env,
    })
}

/// The C locale name of a session language (the bundle ships UTF-8 only).
pub fn locale_of(language: &str) -> &'static str {
    match language {
        "ar" => "ar_SY.UTF-8",
        "de" => "de_DE.UTF-8",
        _ => "en_US.UTF-8",
    }
}

/// Whether the package holds the program and its loader.
pub fn bundle_ok(app: &Path) -> bool {
    let bundle = app.join(BUNDLE);
    bundle.join("libexec/ibisOffice").is_file()
        && bundle.join(RUNTIME).join("lib").join(LOADER).is_file()
}

/// The title of the notice that a link's address was copied (the desktop shell's catalogue).
pub const LINK_COPIED_KEY: &str = "desk.note.office.link-copied";

/// The notification for a link of a document whose address was put on the clipboard: `None` for anything that is
/// not a web or mail address. The address itself is data and shown as it is.
pub fn link_notice(address: &str) -> Option<ultar_bus::messages::notify::Post> {
    use ultar_bus::messages::notify::{Body, Category, Post, Urgency};
    let address = address.trim();
    let lower = address.get(..8).unwrap_or(address).to_ascii_lowercase();
    let known = ["https://", "http://", "mailto:"]
        .iter()
        .any(|scheme| lower.starts_with(scheme));
    if !known || address.len() > 2048 || address.chars().any(char::is_control) {
        return None;
    }
    Some(Post {
        urgency: Urgency::Normal,
        category: Category::App,
        app_id: "office-suite".to_owned(),
        title: ultar_bus::Text::key(LINK_COPIED_KEY),
        body: Body::Verbatim(address.to_owned()),
        actions: Vec::new(),
    })
}
