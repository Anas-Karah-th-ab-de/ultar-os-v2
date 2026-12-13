//! A code project (stage W3): a folder below `files://documents/Apps/` with the app's Rust
//! sources (`src/`, `tests/`), the files the service writes itself – `code.json`, `Cargo.toml`,
//! `ultar-app.toml` – and `payload/` with the built program, which the App-Builder packs and
//! signs like any project.
//!
//! The helper writes only sources (see [`crate::rules`]). `Cargo.toml` is written by the
//! service before every build: the dependencies are the app SDK of the toolchain and nothing
//! else, unsafe code is forbidden to the compiler, a build script is switched off.

use crate::place::{free_folder, slug, Place, APPS};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The service's own file of a project.
pub const STATE: &str = "code.json";
/// The manifest the App-Builder checks.
pub const MANIFEST: &str = "ultar-app.toml";
/// The folder the App-Builder packs.
pub const PAYLOAD: &str = "payload";
/// The program's name in the payload.
pub const PROGRAM: &str = "app";
/// The publisher of apps made on the device (the App-Builder signs them with its key).
pub const PUBLISHER: &str = "local";
/// The logic of a new project.
pub const LIB_TEMPLATE: &str = include_str!("../vorlage/lib.rs");
/// The window of a new project.
pub const MAIN_TEMPLATE: &str = include_str!("../vorlage/main.rs");
/// Longest app name.
pub const MAX_NAME: usize = 80;

const ICON: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
  <!-- An app programmed in the Code-Werkstatt: the `code` glyph of the system icon set. -->
  <path d="M9 7l-5 5 5 5"/><path d="M15 7l5 5-5 5"/>
</svg>
"#;

/// What the service keeps about a project.
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Code {
    /// The app's name as the person calls it.
    pub name: String,
    /// Its id, `local.<word>`.
    pub id: String,
    /// Its version, raised by every build that passes.
    pub version: String,
    /// Whether the app may keep files in the person's documents (asked at installation).
    pub documents: bool,
}

/// Lays out a new project for `name` with the template; answers its folder.
pub fn start(place: &Place, name: &str, documents: bool) -> Result<PathBuf, String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > MAX_NAME || name.chars().any(char::is_control) {
        return Err(format!("the name must be 1 to {MAX_NAME} characters"));
    }
    let apps = place.documents().join(APPS);
    std::fs::create_dir_all(&apps).map_err(|_| "the documents cannot be written".to_owned())?;
    let dir = free_folder(&apps, &slug(name, "app")).ok_or("no free folder")?;
    let word = dir.file_name().and_then(|n| n.to_str()).unwrap_or("app");
    let code = Code {
        name: name.to_owned(),
        id: format!("{PUBLISHER}.{word}"),
        version: "1.0.0".to_owned(),
        documents,
    };
    let made = lay_out(&dir, &code);
    if made.is_err() {
        let _ = std::fs::remove_dir_all(&dir);
    }
    made.map_err(|_| "the project could not be written".to_owned())?;
    Ok(dir)
}

fn lay_out(dir: &Path, code: &Code) -> std::io::Result<()> {
    for folder in ["src", "tests", "assets", "payload/assets"] {
        std::fs::create_dir_all(dir.join(folder))?;
    }
    std::fs::write(dir.join("src/lib.rs"), LIB_TEMPLATE)?;
    let title = format!("{:?}", code.name);
    std::fs::write(
        dir.join("src/main.rs"),
        MAIN_TEMPLATE.replace("\"@NAME@\"", &title),
    )?;
    std::fs::write(dir.join("assets/icon.svg"), ICON)?;
    std::fs::write(dir.join("payload/assets/icon.svg"), ICON)?;
    save(dir, code)
}

/// Writes `code.json` and the manifest of `code`.
pub fn save(dir: &Path, code: &Code) -> std::io::Result<()> {
    let json = serde_json::to_vec_pretty(code).map_err(std::io::Error::other)?;
    write_whole(&dir.join(STATE), &json)?;
    write_whole(&dir.join(MANIFEST), manifest(code).as_bytes())
}

/// Writes `path` through a part file, so a reader never sees half of it.
pub fn write_whole(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let part = path.with_extension("part");
    std::fs::write(&part, bytes)?;
    std::fs::rename(&part, path)
}

/// The project's state, when the folder is a code project.
pub fn load(dir: &Path) -> Option<Code> {
    let meta = std::fs::symlink_metadata(dir.join(STATE)).ok()?;
    if !meta.is_file() || meta.len() > 64 * 1024 {
        return None;
    }
    let code: Code = serde_json::from_slice(&std::fs::read(dir.join(STATE)).ok()?).ok()?;
    code.id.starts_with("local.").then_some(code)
}

/// `x.y.z` → `x.y.z+1`.
pub fn next_version(version: &str) -> String {
    let parts: Vec<u64> = version.split('.').filter_map(|p| p.parse().ok()).collect();
    match parts.as_slice() {
        [a, b, c] => format!("{a}.{b}.{}", c.saturating_add(1)),
        _ => "1.0.1".to_owned(),
    }
}

/// The manifest of a programmed app.
pub fn manifest(code: &Code) -> String {
    let word = code.id.rsplit('.').next().unwrap_or("app");
    let files = if code.documents {
        r#"["app:data:rw", "documents:rw"]"#
    } else {
        r#"["app:data:rw"]"#
    };
    format!(
        r#"# An app programmed in the Code-Werkstatt (Rust, WERKSTATT-PLAN W3). Rewritten by the
# Code-Werkstatt; packed and signed by the App-Builder with the developer key of this device.
id          = "{id}"
version     = "{version}"
publisher   = "{PUBLISHER}"
kind        = "native"
min_os      = "2.0"
category    = "productivity"
name        = "app.{word}.name"
description = "app.{word}.desc"
icon        = "assets/icon.svg"
arch        = "{arch}"
exec        = "/app/{PROGRAM}"

[form]
factors     = ["tablet", "laptop", "desktop"]
modes       = ["desktop"]

[needs]
required    = []
optional    = []

[permissions]
# No network and no bus: an app of the workshop keeps its data in its own area, and in the
# documents only when the person allowed it when it was made.
bus         = []
files       = {files}
network     = "none"
background  = false

[limits]
memory_mb   = 160
cpu         = "foreground"
"#,
        id = code.id,
        version = code.version,
        arch = std::env::consts::ARCH,
    )
}

fn toml_string(text: &str) -> String {
    toml::Value::String(text.to_owned()).to_string()
}

/// The `Cargo.toml` of a project: the app SDK below `sdk` and nothing else.
pub fn cargo_toml(code: &Code, sdk: &Path) -> String {
    let at = |rel: &str| toml_string(&sdk.join(rel).to_string_lossy());
    let word = code.id.rsplit('.').next().unwrap_or("app");
    format!(
        r#"# Written by the Code-Werkstatt before every build; changes here are lost.
[package]
name = "{word}"
version = "{version}"
edition = "2021"
publish = false
build = false
autobins = false
autoexamples = false
autobenches = false

[lib]
name = "logik"
path = "src/lib.rs"

[[bin]]
name = "{PROGRAM}"
path = "src/main.rs"
test = false

[dependencies]
serde = {{ version = "1", features = ["derive"] }}
serde_json = "1"
ultar-i18n = {{ path = {i18n} }}
ultar-ui = {{ path = {ui}, default-features = false }}
ultar-surface = {{ path = {surface} }}

[lints.rust]
unsafe_code = "forbid"

[profile.release]
debug = false
strip = true
panic = "abort"
codegen-units = 16
incremental = true

[workspace]
"#,
        version = code.version,
        i18n = at("system/core/ultar-i18n"),
        ui = at("platform/ultar-ui"),
        surface = at("platform/ultar-surface"),
    )
}
