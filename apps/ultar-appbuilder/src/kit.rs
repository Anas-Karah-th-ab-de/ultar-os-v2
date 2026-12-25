//! Apps from the kit (`ultar-appkit`, WERKSTATT-PLAN stage W2): the App-Builder lays out an
//! app project from a template or a sheet, changes its plan in checked steps, and shows it.
//! The project is a normal App-Builder project ([`crate::project`]) – checked, packed,
//! signed and installed like any other – whose program is the kit's runtime
//! (`ultar-appkit-run`, shipped in the App-Builder's own package) and whose payload holds the
//! plan (`app.uapp`) and the starting rows.
//!
//! What such an app may do is fixed here, not by the plan: its own data area; the system's file
//! picker only when the plan reads sheets or writes documents (the app gets the one file the person
//! chose, open, and no area of theirs); the camera only when it scans codes; no network, nothing
//! else on the bus, no background. The person sees and grants these like for any app.

use crate::error::AppError;
use crate::project::{MANIFEST, PAYLOAD};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use ultar_appkit::change::{self, Step};
use ultar_appkit::data::Row;
use ultar_appkit::plan::{self, Plan};

/// The folder of the documents where new app projects go.
pub const APPS: &str = "Apps";
/// The plan's file in the payload.
pub const PLAN: &str = "app.uapp";
/// The plan before the last change (beside the payload, never packed).
pub const PREVIOUS: &str = "app.uapp.prev";
/// The id the launcher refused because it is somebody else's here (beside the payload, never
/// packed): the next name of the app brings an id of its own.
pub const TAKEN: &str = "name.taken";
/// The runtime's name in the payload.
pub const RUNTIME: &str = "ultar-appkit-run";
/// The publisher of apps made on this device (signed with the developer key).
pub const PUBLISHER: &str = "local";
/// Largest plan or sheet read.
const MAX_FILE: u64 = 32 * 1024 * 1024;
/// Most projects looked at for their ids.
const MAX_PROJECTS: usize = 10_000;

const ICON: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
  <!-- An app made with the App-Builder from the kit: the `apps` glyph of the system icon set. -->
  <rect x="4" y="4" width="6" height="6" rx="1"/><rect x="14" y="4" width="6" height="6" rx="1"/><rect x="4" y="14" width="6" height="6" rx="1"/><rect x="14" y="14" width="6" height="6" rx="1"/>
</svg>
"#;

/// The app word of an id from the app's name: lower-case latin letters and digits joined by
/// `-`; `fallback` when the name has none (a name in Arabic script).
pub fn slug(name: &str, fallback: &str) -> String {
    let mut out = String::new();
    for c in name.trim().to_lowercase().chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            out.push(c);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let mut out: String = out.trim_matches('-').chars().take(40).collect();
    out = out.trim_end_matches('-').to_owned();
    if out.is_empty() {
        out = fallback.to_owned();
    }
    if !out.starts_with(|c: char| c.is_ascii_lowercase()) {
        out = format!("app-{out}");
    }
    out
}

/// What an app calls to write into the new file the person chose, whole or not at all.
const SAVE: [&str; 5] = [
    "launcher.save_begin",
    "launcher.save_end",
    "launcher.file_discard",
    "fd:launcher.save_begin",
    "fd:launcher.file_discard",
];

/// Whether the plan writes documents.
fn writes_documents(p: &Plan) -> bool {
    !p.documents.is_empty()
        || p.screens
            .iter()
            .flat_map(|s| &s.parts)
            .any(|u| u.part == "export_sheet")
}

/// Whether a screen of the plan holds the part `part`.
fn uses(p: &Plan, part: &str) -> bool {
    let mut parts = p.screens.iter().flat_map(|s| &s.parts);
    parts.any(|u| u.part == part)
}

/// What the plan's parts need of others: the entries of `bus` and of the devices.
fn ways(p: &Plan) -> (String, &'static str) {
    let scans = uses(p, "scan");
    let writes = writes_documents(p);
    let mut bus = Vec::new();
    if writes || uses(p, "import_sheet") {
        bus.push("launcher.pick");
    }
    if writes {
        bus.extend(SAVE);
    }
    if scans {
        bus.push("camera.prepare");
    }
    let bus: Vec<String> = bus.iter().map(|b| format!("\"{b}\"")).collect();
    let camera = if scans { r#"["camera"]"# } else { "[]" };
    (format!("[{}]", bus.join(", ")), camera)
}

/// The manifest of a kit app.
pub fn manifest(id: &str, version: &str, p: &Plan) -> String {
    let word = id.rsplit('.').next().unwrap_or(id);
    let (bus, camera) = ways(p);
    // the person's own word, the same in every language: the launcher's questions name the app so
    let shown: String = p.name.chars().filter(|c| !c.is_control()).collect();
    let shown = toml::Value::String(shown);
    format!(
        r#"# An app made with the App-Builder from the kit (ultar-appkit): its plan is payload/app.uapp,
# its program the kit's runtime. Rewritten by the App-Builder on every change of the plan.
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
exec        = "/app/{RUNTIME}"

[form]
factors     = ["tablet", "laptop", "desktop"]
modes       = ["desktop"]
names       = {{ en = {shown} }}

[needs]
required    = []
optional    = {camera}

[permissions]
# The rows stay in the app's own data area; it has no area of the person.
# launcher.pick: a sheet to read or a place to write to, chosen in the Files window; save_begin,
# save_end, file_discard: what the app does with the file it writes (fd: its open descriptor is the
# proof). camera: the camera service's pictures while a code is scanned; the service asks the person
# first (camera.prepare wakes it).
bus         = {bus}
devices     = {camera}
files       = ["app:data:rw"]
network     = "none"
background  = false

[limits]
memory_mb   = 120
cpu         = "foreground"
"#,
        arch = std::env::consts::ARCH,
    )
}

fn read_capped(path: &Path) -> Result<Vec<u8>, AppError> {
    use std::io::Read;
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(MAX_FILE + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_FILE {
        return Err(AppError::Io);
    }
    Ok(bytes)
}

/// The plan of the project `dir`.
pub fn load(dir: &Path) -> Result<Plan, AppError> {
    let bytes = read_capped(&dir.join(PAYLOAD).join(PLAN))?;
    serde_json::from_slice(&bytes).map_err(|_| AppError::Io)
}

fn write_new(path: &Path, bytes: &[u8]) -> Result<(), AppError> {
    let part = path.with_extension("part");
    std::fs::write(&part, bytes)?;
    std::fs::rename(&part, path)?;
    Ok(())
}

fn plan_bytes(p: &Plan) -> Result<Vec<u8>, AppError> {
    serde_json::to_vec_pretty(p).map_err(|_| AppError::Io)
}

/// An app made from a sheet (`.xlsx` or `.csv`): its plan and rows (`None`: no table in it).
pub fn from_sheet(path: &Path, name: &str) -> Result<Option<(Plan, Vec<Row>)>, AppError> {
    let bytes = read_capped(path)?;
    let csv = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("csv"));
    let book = if csv {
        let mut book = ultar_office::sheet::Workbook::new();
        book.sheets = vec![ultar_office::sheet::read_csv(&String::from_utf8_lossy(
            &bytes,
        ))];
        book
    } else {
        match ultar_office::xlsx::read(&bytes) {
            Ok(book) => book,
            Err(_) => return Ok(None),
        }
    };
    Ok(ultar_appkit::import::from_workbook(name, &book))
}

/// The ids of the projects beside each other in the folder `apps`.
fn ids(apps: &Path) -> HashSet<String> {
    let entries = std::fs::read_dir(apps).into_iter().flatten().flatten();
    let projects = entries.take(MAX_PROJECTS);
    projects
        .filter_map(|e| id_and_version(&e.path()).ok())
        .map(|(id, _)| id)
        .collect()
}

/// The first of `word`, `word-2`, `word-3` … that `free` takes.
fn free_word(word: &str, free: impl Fn(&str) -> bool) -> Option<String> {
    let nth = |n: u32| match n {
        1 => word.to_owned(),
        _ => format!("{word}-{n}"),
    };
    (1..1000).map(nth).find(|w| free(w))
}

/// Lays out a new project for `p` below `documents/Apps` (a free folder named after the
/// app) with the runtime, the plan and the starting rows. Answers the project folder.
pub fn start(
    documents: &Path,
    runtime: &Path,
    p: &Plan,
    rows: &[(String, Vec<Row>)],
    fallback: &str,
) -> Result<PathBuf, AppError> {
    use std::os::unix::fs::PermissionsExt;
    if plan::fault(p).is_some() {
        return Err(AppError::Io);
    }
    let word = slug(&p.name, fallback);
    let apps = documents.join(APPS);
    std::fs::create_dir_all(&apps)?;
    // (a project that was given another name has an id its folder does not tell)
    let theirs = ids(&apps);
    let word = free_word(&word, |w| {
        std::fs::symlink_metadata(apps.join(w)).is_err()
            && !theirs.contains(&format!("{PUBLISHER}.{w}"))
    });
    let word = word.ok_or(AppError::Io)?;
    let (dir, id) = (apps.join(&word), format!("{PUBLISHER}.{word}"));
    let made = (|| {
        let payload = dir.join(PAYLOAD);
        std::fs::create_dir_all(payload.join("assets"))?;
        std::fs::create_dir_all(dir.join("assets"))?;
        std::fs::write(dir.join("assets/icon.svg"), ICON)?;
        std::fs::write(payload.join("assets/icon.svg"), ICON)?;
        let program = payload.join(RUNTIME);
        std::fs::copy(runtime, &program).map_err(|_| AppError::NoRuntime)?;
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755))?;
        for (table, kept) in rows {
            let file = payload.join(format!("rows-{table}.json"));
            let bytes = serde_json::to_vec_pretty(kept).map_err(|_| AppError::Io)?;
            std::fs::write(file, bytes)?;
        }
        std::fs::write(payload.join(PLAN), plan_bytes(p)?)?;
        std::fs::write(dir.join(MANIFEST), manifest(&id, "1.0.0", p))?;
        Ok(())
    })();
    if let Err(e) = made {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(e);
    }
    Ok(dir)
}

/// The id and the version in the manifest of the project `dir`.
fn id_and_version(dir: &Path) -> Result<(String, String), AppError> {
    let body = String::from_utf8(read_capped(&dir.join(MANIFEST))?).map_err(|_| AppError::Io)?;
    let t: toml::Table = body.parse().map_err(|_| AppError::Io)?;
    let get = |k: &str| t.get(k).and_then(toml::Value::as_str).unwrap_or("");
    Ok((get("id").to_owned(), get("version").to_owned()))
}

/// The manifest's id and the next version (`x.y.z+1`).
fn next_version(dir: &Path) -> Result<(String, String), AppError> {
    let (id, version) = id_and_version(dir)?;
    let parts: Vec<u64> = version.split('.').filter_map(|p| p.parse().ok()).collect();
    let [a, b, c] = parts.as_slice() else {
        return Err(AppError::Io);
    };
    if !crate::project::valid_id(&id, PUBLISHER) {
        return Err(AppError::Io);
    }
    Ok((id, format!("{a}.{b}.{}", c.saturating_add(1))))
}

/// What a change did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Changed {
    /// The plan was changed and kept; the new plan in words.
    Kept(String),
    /// Nothing changed; why, in words.
    Refused(String),
}

/// The id the project `dir` has from now on: its own, unless that is somebody else's on this
/// device ([`TAKEN`]) and the app was just given another `name`.
fn id_for(dir: &Path, id: String, name: Option<&str>) -> Result<String, AppError> {
    let taken = read_capped(&dir.join(TAKEN)).is_ok_and(|t| t == id.as_bytes());
    let Some(name) = name.filter(|_| taken) else {
        return Ok(id);
    };
    let fallback = id.rsplit('.').next().unwrap_or("app");
    let theirs = dir.parent().map(ids).unwrap_or_default();
    let of = |word: &str| format!("{PUBLISHER}.{word}");
    let word = free_word(&slug(name, fallback), |w| !theirs.contains(&of(w)));
    word.map(|w| of(&w)).ok_or(AppError::Io)
}

fn keep(dir: &Path, old: &Plan, new: &Plan) -> Result<(), AppError> {
    let (id, version) = next_version(dir)?;
    let id = id_for(dir, id, (old.name != new.name).then_some(&new.name))?;
    write_new(&dir.join(PREVIOUS), &plan_bytes(old)?)?;
    write_new(&dir.join(PAYLOAD).join(PLAN), &plan_bytes(new)?)?;
    write_new(&dir.join(MANIFEST), manifest(&id, &version, new).as_bytes())
}

/// What to call an app instead of `name`, which somebody else has: `Lager 2`, then `Lager 3`.
pub fn another_name(name: &str) -> String {
    let (word, last) = name.trim().rsplit_once(' ').unwrap_or((name.trim(), ""));
    match last.parse::<u32>() {
        Ok(n) if (2..999).contains(&n) => format!("{word} {}", n + 1),
        _ => format!("{} 2", name.trim()),
    }
}

/// The launcher refused `package` because its id is somebody else's here: that is noted for the
/// next name. Answers what the app is called and what to call it instead (nothing for a project
/// that is not from the kit).
pub fn name_taken(package: &Path) -> (String, String) {
    let project = package.parent().and_then(Path::parent);
    let known = project.and_then(|dir| Some((dir, id_and_version(dir).ok()?.0)));
    let Some((dir, id)) = known else {
        return Default::default();
    };
    let Ok(plan) = load(dir) else {
        return (id, String::new());
    };
    let offer = match write_new(&dir.join(TAKEN), id.as_bytes()) {
        Ok(()) => another_name(&plan.name),
        Err(_) => String::new(),
    };
    (plan.name, offer)
}

/// Calls the app of the project `dir` `name` from now on.
pub fn rename(dir: &Path, name: &str) -> Result<(), AppError> {
    let old = load(dir)?;
    let step = Step::Rename { name: name.into() };
    let new = change::change(&old, vec![step]).map_err(|_| AppError::Io)?;
    keep(dir, &old, &new)
}

/// Applies `steps` (JSON) to the plan of the project `dir`; kept only when every step
/// applies and the plan stays sound. The plan before is kept for [`undo`].
pub fn change(dir: &Path, steps: &str) -> Result<Changed, AppError> {
    let old = load(dir)?;
    let steps: Vec<Step> = match change::read(steps) {
        Ok(steps) => steps,
        Err(why) => return Ok(Changed::Refused(why)),
    };
    match change::change(&old, steps) {
        Ok(new) => {
            keep(dir, &old, &new)?;
            Ok(Changed::Kept(change::summary(&new)))
        }
        Err(why) => Ok(Changed::Refused(why)),
    }
}

/// Takes back the last change (the plan before it becomes the plan again).
pub fn undo(dir: &Path) -> Result<Changed, AppError> {
    let Ok(bytes) = read_capped(&dir.join(PREVIOUS)) else {
        return Ok(Changed::Refused(
            "there is no change to take back".to_owned(),
        ));
    };
    let before: Plan = serde_json::from_slice(&bytes).map_err(|_| AppError::Io)?;
    if plan::fault(&before).is_some() {
        return Err(AppError::Io);
    }
    let now = load(dir)?;
    keep(dir, &now, &before)?;
    Ok(Changed::Kept(change::summary(&before)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugs_are_words_of_an_id() {
        assert_eq!(slug("Kunden-Termine 2027", "x"), "kunden-termine-2027");
        assert_eq!(slug("مواعيد العملاء", "appointments"), "appointments");
        assert_eq!(slug("2027 Plan", "x"), "app-2027-plan");
        assert_eq!(slug("  ", "tasks"), "tasks");
        assert!(crate::project::valid_id(
            &format!("local.{}", slug("Ölfass & Co!", "x")),
            "local"
        ));
    }

    #[test]
    fn another_name_counts_on() {
        for (name, next) in [
            ("Lager", "Lager 2"),
            ("Lager 2", "Lager 3"),
            ("Lager 1", "Lager 1 2"),
            ("Plan 2027", "Plan 2027 2"),
            (" مخزن ", "مخزن 2"),
            ("مخزن 9", "مخزن 10"),
        ] {
            assert_eq!(another_name(name), next);
        }
    }

    /// `[permissions]` of the manifest: bus, devices, files; and `needs.optional`.
    fn rights(p: &Plan) -> [Vec<String>; 4] {
        let table: toml::Table = manifest("local.x", "1.0.0", p).parse().unwrap();
        let list = |section: &str, key: &str| {
            let list = table[section][key].as_array().unwrap();
            list.iter()
                .map(|v| v.as_str().unwrap().to_owned())
                .collect()
        };
        [
            list("permissions", "bus"),
            list("permissions", "devices"),
            list("permissions", "files"),
            list("needs", "optional"),
        ]
    }

    /// The VM of the device run, 25 December 2026: the question before installing called the app
    /// "Mein Lager" by the word of its id, "Mein-lager".
    #[test]
    fn the_manifest_says_the_persons_name_and_nothing_a_name_brings_with_it() {
        let tr = ultar_appkit::i18n::translator(ultar_i18n::Lang::De);
        for name in [
            "Mein Lager",
            "مخزني",
            "x\" }\n[permissions]\nnetwork = \"full\"",
            "it's 'so' \\ \"\"\"",
        ] {
            let p = ultar_appkit::templates::make("stock", name, &tr).unwrap();
            let table: toml::Table = manifest("local.x", "1.0.0", &p).parse().unwrap();
            let said = table["form"]["names"]["en"].as_str().unwrap();
            let plain: String = name.chars().filter(|c| !c.is_control()).collect();
            assert_eq!(said, plain);
            assert_eq!(table["permissions"]["network"].as_str(), Some("none"));
            assert_eq!(rights(&p)[2], ["app:data:rw"]);
        }
    }

    #[test]
    fn an_app_asks_only_for_what_its_parts_need() {
        let tr = ultar_appkit::i18n::translator(ultar_i18n::Lang::De);
        let mut p = ultar_appkit::templates::make("stock", "Lager", &tr).unwrap();
        let [bus, devices, files, optional] = rights(&p);
        assert!(bus.contains(&"launcher.pick".to_owned()), "{bus:?}");
        assert!(bus.contains(&"camera.prepare".to_owned()), "{bus:?}");
        assert!(SAVE.iter().all(|s| bus.contains(&(*s).to_owned())));
        assert_eq!(
            (&devices, &optional),
            (&vec!["camera".to_owned()], &devices)
        );
        assert_eq!(files, ["app:data:rw"], "never an area of the person");
        // no scan: no camera; no document: nothing is written
        p.documents.clear();
        for s in &mut p.screens {
            s.parts.retain(|u| u.part != "scan");
        }
        assert_eq!(rights(&p)[0], ["launcher.pick"], "it still reads sheets");
        assert!(rights(&p)[1].is_empty() && rights(&p)[3].is_empty());
        for s in &mut p.screens {
            s.parts.retain(|u| u.part != "import_sheet");
        }
        assert!(rights(&p)[0].is_empty(), "no bus at all");
    }
}
