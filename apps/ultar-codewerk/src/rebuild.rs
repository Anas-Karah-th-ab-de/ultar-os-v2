//! A rebuild order (stage W5, WERKSTATT-PLAN §12): the helper studies a Windows program the
//! person gave and rebuilds its function – with the kit (W2) where its parts suffice, in Rust
//! (W3) where not. The order is a folder below `files://documents/Werkstatt/<word>/`:
//!
//! * `karte.json` – what [`crate::pe`] read (imports, dialogs, menus, strings, version), the
//!   file's name, size and SHA-256;
//! * `beschreibung.md` – the description: screens with their controls, menu functions, what
//!   the imports say it does; the helper adds to it (`rebuild_note`);
//! * `bauplan.json` – steps for `app_change` derived from the dialogs (a form and a list per
//!   screen with input fields), to start the rebuild from;
//! * `tests.md` – the comparisons (`rebuild_compare`), each with its result;
//! * `stand.json` – the phase and the counts.
//!
//! Nothing of the original's code or pictures goes into the rebuild; the description keeps the
//! texts of its surface (field names, menu entries) as what the program shows. A packed or
//! protected program is described as such and the order stops there (§12.7/§12.8).

use crate::pe::{self, Program};
use crate::pe_res::{Control, Dialog};
use crate::place::{free_folder, slug, Place, ORDERS};
use crate::project::write_whole;
use serde_json::{json, Value};
use sha2::Digest;
use std::path::Path;

/// Longest note added at once.
pub const MAX_NOTE: usize = 16 * 1024;
/// Largest description file.
const MAX_DOC: u64 = 512 * 1024;

/// The functions of the imports, by library and function name.
const MEANINGS: &[(&str, &str)] = &[
    ("ws2_32", "network (sockets)"),
    ("wininet", "network (HTTP/FTP)"),
    ("winhttp", "network (HTTP)"),
    ("odbc32", "database (ODBC)"),
    ("msado", "database (ADO)"),
    ("sqlite", "database (SQLite)"),
    ("libmysql", "database (MySQL)"),
    ("winspool", "printing"),
    ("comdlg32", "open/save/print dialogs"),
    ("advapi32", "registry or services"),
    ("crypt32", "certificates or encryption"),
    ("bcrypt", "encryption"),
    ("mscoree", ".NET runtime"),
    ("msvbvm60", "Visual Basic 6 runtime"),
    ("gdiplus", "pictures and drawing"),
    ("shell32", "files and folders of the shell"),
    ("ole32", "COM components"),
    ("oleaut32", "COM automation"),
];

/// Functions that say most about what a program does.
const TELLING: &[(&str, &str)] = &[
    ("CreateFile", "opens or writes files"),
    ("RegOpenKey", "reads the registry"),
    ("RegSetValue", "writes the registry"),
    ("connect", "connects over the network"),
    ("InternetOpen", "uses the internet"),
    ("SQLConnect", "connects to a database"),
    ("SQLExecDirect", "runs database queries"),
    ("StartDoc", "prints"),
    ("PrintDlg", "shows the print dialog"),
    ("GetSaveFileName", "saves files the person names"),
    ("GetOpenFileName", "opens files the person names"),
    ("CreateProcess", "starts other programs"),
    ("ShellExecute", "starts other programs or documents"),
    ("CryptEncrypt", "encrypts data"),
    ("SetTimer", "does something on a timer"),
];

/// What the imports say the program does, one line each.
pub fn meanings(p: &Program) -> Vec<String> {
    let mut out = Vec::new();
    for import in &p.imports {
        let lib = import.library.to_ascii_lowercase();
        if let Some((_, m)) = MEANINGS.iter().find(|(l, _)| lib.starts_with(l)) {
            out.push(format!("{}: {m}", import.library));
        }
    }
    for (name, m) in TELLING {
        let hit = p
            .imports
            .iter()
            .flat_map(|i| &i.functions)
            .any(|f| f.starts_with(name));
        if hit {
            out.push(format!("{name}: {m}"));
        }
    }
    out.dedup();
    out
}

/// The label of an input: the text before it on its line, else its own text.
fn label(controls: &[Control], input: &Control) -> String {
    let [x, y, _, h] = input.at;
    let before = controls
        .iter()
        .filter(|c| c.kind == "text" && !c.text.trim().is_empty())
        .filter(|c| c.at[0] < x && (c.at[1] - y).abs() <= h.max(8))
        .max_by_key(|c| c.at[0]);
    let text = before.map_or(input.text.as_str(), |c| c.text.as_str());
    text.trim().trim_end_matches(':').trim().to_owned()
}

/// Fields for a form from the inputs of `d` (kit kinds), radio groups as one choice.
pub fn fields(d: &Dialog) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    let mut radios: Vec<String> = Vec::new();
    let flush = |radios: &mut Vec<String>, out: &mut Vec<Value>| {
        if radios.len() >= 2 {
            let name = format!("Choice {}", out.len() + 1);
            out.push(json!({"name": name, "kind": "choice", "choices": radios.clone()}));
        }
        radios.clear();
    };
    for c in &d.controls {
        if c.kind == "radio" {
            radios.push(c.text.trim().to_owned());
            continue;
        }
        flush(&mut radios, &mut out);
        let kind = match c.kind.as_str() {
            "edit" | "combo" => "text",
            "number" => "number",
            "checkbox" => "flag",
            "date" => "date",
            _ => continue,
        };
        let mut name = label(&d.controls, c);
        if name.is_empty() {
            name = format!("Field {}", c.id);
        }
        if !out.iter().any(|f| f["name"] == name.as_str()) {
            out.push(json!({"name": name, "kind": kind}));
        }
    }
    flush(&mut radios, &mut out);
    out
}

/// Steps for `app_change`: per dialog with inputs a table and a screen with a form and a list.
pub fn plan_steps(p: &Program) -> Vec<Value> {
    let mut steps = Vec::new();
    for (n, d) in p.dialogs.iter().enumerate().take(12) {
        let fields = fields(d);
        if fields.is_empty() {
            continue;
        }
        let title = if d.title.trim().is_empty() {
            format!("Screen {}", n + 1)
        } else {
            d.title.trim().to_owned()
        };
        let table = crate::place::slug(&title, &format!("t{}", n + 1)).replace('-', "_");
        steps.push(json!({"op": "add_table", "name": title, "id": table, "fields": fields}));
        steps.push(json!({"op": "add_screen", "title": title, "parts": [
            {"part": "form", "table": table},
            {"part": "list", "table": table}
        ]}));
    }
    steps
}

fn describe(name: &str, p: &Program, file: &str) -> String {
    let mut d = format!(
        "# Rebuild: {name}\n\nOriginal: {file} · {} · {} · {}\n",
        p.machine,
        p.subsystem,
        if p.dotnet { ".NET" } else { "native" }
    );
    for (k, v) in &p.version {
        d.push_str(&format!("- {k}: {v}\n"));
    }
    if !p.packed.is_empty() {
        d.push_str(&format!("\n**Packed or protected:** {} – the workshop does not rebuild it (WERKSTATT-PLAN §12.7).\n", p.packed.join(", ")));
    }
    d.push_str("\n## What it does (from its imports)\n\n");
    for m in meanings(p) {
        d.push_str(&format!("- {m}\n"));
    }
    d.push_str("\n## Screens\n");
    for dlg in &p.dialogs {
        d.push_str(&format!("\n### {} (dialog {})\n\n", dlg.title, dlg.id));
        for c in dlg
            .controls
            .iter()
            .filter(|c| c.kind != "text" || !c.text.is_empty())
        {
            d.push_str(&format!("- {} `{}` ({})\n", c.kind, c.text, c.id));
        }
    }
    d.push_str("\n## Functions (menus)\n\n");
    for m in &p.menus {
        for (path, id) in &m.items {
            d.push_str(&format!("- {path} ({id})\n"));
        }
    }
    d.push_str("\n## Rules and formats (added by the helper)\n");
    d
}

/// The short text the model gets about a program.
pub fn summary(p: &Program) -> String {
    let mut t = format!(
        "{} {} program, {}",
        p.machine,
        p.subsystem,
        if p.dotnet { ".NET" } else { "native" }
    );
    if let Some((_, v)) = p.version.iter().find(|(k, _)| k == "ProductName") {
        t.push_str(&format!(", product {v}"));
    }
    if !p.packed.is_empty() {
        t.push_str(&format!(
            "\npacked or protected ({}): it cannot be studied; the workshop stops here",
            p.packed.join(", ")
        ));
    }
    t.push_str(&format!("\ndoes: {}", meanings(p).join("; ")));
    for d in p.dialogs.iter().take(16) {
        let inputs: Vec<String> = d
            .controls
            .iter()
            .filter(|c| c.kind != "text" && c.kind != "group")
            .map(|c| format!("{} {}", c.kind, c.text))
            .take(12)
            .collect();
        t.push_str(&format!("\nscreen \"{}\": {}", d.title, inputs.join(", ")));
    }
    let menu: Vec<&str> = p
        .menus
        .iter()
        .flat_map(|m| &m.items)
        .map(|(s, _)| s.as_str())
        .take(40)
        .collect();
    if !menu.is_empty() {
        t.push_str(&format!("\nmenus: {}", menu.join(" | ")));
    }
    t
}

/// Reads a program the person named (`files://documents/…`).
pub fn read_program(place: &Place, file: &str) -> Result<(Program, Vec<u8>), String> {
    let path = place
        .path_of(file)
        .filter(|p| p.is_file())
        .ok_or("file must be a program of the documents as files://documents/<path>.exe")?;
    let size = std::fs::metadata(&path)
        .map(|m| m.len())
        .unwrap_or(u64::MAX);
    if size > pe::MAX_FILE {
        return Err(format!(
            "the program is larger than {} MiB",
            pe::MAX_FILE >> 20
        ));
    }
    let bytes = std::fs::read(&path).map_err(|_| "the program cannot be read")?;
    let program = pe::read(&bytes).ok_or("this is not a Windows program (no PE header)")?;
    Ok((program, bytes))
}

/// `rebuild_start`: a new order for the program `file`; answers its place and the summary.
pub fn start(place: &Place, file: &str, name: &str) -> Result<String, String> {
    let (program, bytes) = read_program(place, file)?;
    let name = if name.trim().is_empty() {
        "Rebuild"
    } else {
        name.trim()
    };
    let orders = place.documents().join(ORDERS);
    std::fs::create_dir_all(&orders).map_err(|_| "the documents cannot be written")?;
    let dir = free_folder(&orders, &slug(name, "rebuild")).ok_or("no free folder")?;
    std::fs::create_dir_all(&dir).map_err(|_| "the order cannot be made")?;
    let sha = hex::encode(sha2::Sha256::digest(&bytes));
    let map = json!({"file": file, "size": bytes.len(), "sha256": sha, "program": program});
    let steps = plan_steps(&program);
    let stand = json!({"phase": if program.packed.is_empty() { "described" } else { "stopped-packed" },
        "compared": 0, "equal": 0});
    let write = |n: &str, b: &[u8]| {
        write_whole(&dir.join(n), b).map_err(|_| format!("{n} could not be written"))
    };
    write(
        "karte.json",
        &serde_json::to_vec_pretty(&map).unwrap_or_default(),
    )?;
    write("beschreibung.md", describe(name, &program, file).as_bytes())?;
    write(
        "bauplan.json",
        &serde_json::to_vec_pretty(&steps).unwrap_or_default(),
    )?;
    write("tests.md", format!("# Comparisons: {name}\n").as_bytes())?;
    write(
        "stand.json",
        &serde_json::to_vec_pretty(&stand).unwrap_or_default(),
    )?;
    let order = place.place_of(&dir).unwrap_or_default();
    Ok(format!(
        "order {order}\n{}\nbauplan.json holds {} steps for app_change (a form and a list per screen); start with app_start (closest template, name {name:?}) then app_change with those steps, or code_start where the kit lacks the logic",
        summary(&program),
        steps.len()
    ))
}

fn order_dir(place: &Place, order: &str) -> Result<std::path::PathBuf, String> {
    let dir = place
        .path_of(order)
        .filter(|d| d.join("stand.json").is_file());
    dir.ok_or_else(|| {
        "order must be the place rebuild_start told, files://documents/Werkstatt/<folder>"
            .to_owned()
    })
}

/// `rebuild_note`: adds `text` to the description (`part` = beschreibung) or the tests
/// (`part` = tests); without text, shows that part.
pub fn note(place: &Place, order: &str, part: &str, text: &str) -> Result<String, String> {
    let dir = order_dir(place, order)?;
    let file = match part.trim() {
        "" | "beschreibung" | "description" => "beschreibung.md",
        "tests" => "tests.md",
        "bauplan" | "plan" => "bauplan.json",
        _ => return Err("part is beschreibung, tests or bauplan".to_owned()),
    };
    let path = dir.join(file);
    let len = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    let now = std::fs::read_to_string(&path).map_err(|_| format!("{file} cannot be read"))?;
    if text.trim().is_empty() {
        return Ok(now.chars().take(crate::agent::MAX_TEXT_CHARS).collect());
    }
    if file == "bauplan.json" {
        return Err("the build plan is changed with app_change, not here".to_owned());
    }
    if text.len() > MAX_NOTE || len + text.len() as u64 > MAX_DOC {
        return Err(format!(
            "a note has at most {MAX_NOTE} bytes and {file} at most {MAX_DOC}"
        ));
    }
    write_whole(
        &path,
        format!("{}\n{}\n", now.trim_end(), text.trim()).as_bytes(),
    )
    .map_err(|_| format!("{file} could not be written"))?;
    Ok(format!("added to {file}"))
}

/// Notes a comparison in the order (`tests.md`, `stand.json`).
pub fn record(dir: &Path, what: &str, equal: bool) {
    let tests = dir.join("tests.md");
    let now = std::fs::read_to_string(&tests).unwrap_or_default();
    if now.len() as u64 + what.len() as u64 <= MAX_DOC {
        let mark = if equal { "EQUAL" } else { "DIFFERENT" };
        let _ = write_whole(
            &tests,
            format!("{}\n- {mark}: {what}\n", now.trim_end()).as_bytes(),
        );
    }
    let stand = dir.join("stand.json");
    let mut s: Value = std::fs::read(&stand)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or(json!({}));
    let bump = |v: &Value| v.as_u64().unwrap_or(0) + 1;
    s["compared"] = json!(bump(&s["compared"]));
    if equal {
        s["equal"] = json!(bump(&s["equal"]));
    }
    let _ = write_whole(&stand, &serde_json::to_vec_pretty(&s).unwrap_or_default());
}

/// `rebuild_compare`: compares an output of the original with the same output of the rebuild.
pub fn compare(
    place: &Place,
    order: &str,
    original: &str,
    rebuild: &str,
    ignore: &str,
) -> Result<String, String> {
    let dir = order_dir(place, order)?;
    let read = |f: &str| -> Result<String, String> {
        let p = place
            .path_of(f)
            .filter(|p| p.is_file())
            .ok_or(format!("{f} must be a file of the documents"))?;
        if std::fs::metadata(&p).map(|m| m.len()).unwrap_or(u64::MAX) > crate::compare::MAX_FILE {
            return Err(format!("{f} is too large to compare"));
        }
        std::fs::read(&p)
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .map_err(|_| format!("{f} cannot be read"))
    };
    let (a, b) = (read(original)?, read(rebuild)?);
    let csv = [original, rebuild].iter().all(|f| {
        let f = f.to_ascii_lowercase();
        f.ends_with(".csv") || f.ends_with(".tsv") || f.ends_with(".txt")
    });
    let diffs = crate::compare::differences(&a, &b, csv, ignore);
    let equal = diffs.is_empty();
    let what = format!(
        "{original} vs {rebuild}{}",
        if ignore.is_empty() {
            String::new()
        } else {
            format!(" (ignored: {ignore})")
        }
    );
    record(&dir, &what, equal);
    if equal {
        Ok(format!("equal: {what}; noted in tests.md"))
    } else {
        Err(format!(
            "different ({} places), noted in tests.md:\n{}",
            diffs.len(),
            diffs
                .iter()
                .take(20)
                .cloned()
                .collect::<Vec<_>>()
                .join("\n")
        ))
    }
}
