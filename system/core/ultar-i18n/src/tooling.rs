//! The work behind the `ultar-i18n` tool (feature `std`): find the program parts of the source
//! tree, lay out a new language pack, measure how much of a language is translated, and make the
//! test languages `xx-long` (every text 40 % longer) and `xx-rtl` (mirrored layout, Latin text).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::catalog::Catalog;
use crate::lang::Direction;
use crate::langinfo::{valid_tag, LangInfo, ENGLISH};
use crate::parser::split_entries;
use crate::plural;

/// Folders never searched for parts.
const SKIP: [&str; 5] = ["target", ".git", "tests", "node_modules", "rootfs"];
/// Deepest folder searched below the root.
const MAX_DEPTH: usize = 6;
/// How much longer the texts of `xx-long` are, in percent.
pub const LONG_PERCENT: usize = 40;

/// A program part in the source tree: a crate with `locales/ar.ftl`, or a folder
/// `locales/<sub>/ar.ftl` of a crate (part `<package>-<sub>`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct PartSource {
    /// Package name of the crate = file name in a pack (`<name>.ftl`).
    pub name: String,
    /// The crate's `locales/` folder.
    pub dir: PathBuf,
}

fn package_name(manifest: &Path) -> Option<String> {
    let text = fs::read_to_string(manifest).ok()?;
    let package = text.split("[package]").nth(1)?;
    package.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        (key.trim() == "name").then(|| value.trim().trim_matches('"').to_string())
    })
}

/// The parts of a crate: `locales/` itself, and every folder `locales/<sub>/` with an `ar.ftl`
/// (texts that come with a contract, such as `ultar-bus`'s `locales/agent`), named
/// `<package>-<sub>`.
fn crate_parts(dir: &Path, out: &mut Vec<PartSource>) {
    let locales = dir.join("locales");
    let Some(name) = package_name(&dir.join("Cargo.toml")) else {
        return;
    };
    if locales.join("ar.ftl").is_file() {
        out.push(PartSource {
            name: name.clone(),
            dir: locales.clone(),
        });
    }
    let Ok(list) = fs::read_dir(&locales) else {
        return;
    };
    for entry in list.flatten() {
        let sub = entry.path();
        let named = entry.file_name().to_str().map(str::to_owned);
        if let (Some(sub_name), true) = (named, sub.join("ar.ftl").is_file()) {
            out.push(PartSource {
                name: format!("{name}-{sub_name}"),
                dir: sub,
            });
        }
    }
}

fn walk(dir: &Path, depth: usize, out: &mut Vec<PartSource>) {
    crate_parts(dir, out);
    let Ok(list) = fs::read_dir(dir) else {
        return;
    };
    if depth == 0 {
        return;
    }
    for entry in list.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let skip = SKIP.iter().any(|s| name.to_str() == Some(s));
        if path.is_dir() && !skip && !path.is_symlink() {
            walk(&path, depth - 1, out);
        }
    }
}

/// Every part of the source tree below `root`, sorted by name.
pub fn find_parts(root: &Path) -> Vec<PartSource> {
    let mut out = Vec::new();
    walk(root, MAX_DEPTH, &mut out);
    out.sort();
    out.dedup_by(|a, b| a.name == b.name);
    out
}

fn read_catalog(file: &Path) -> Option<Catalog> {
    Catalog::parse(&fs::read_to_string(file).ok()?).ok()
}

/// How much of a language is translated.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Coverage {
    /// The language's tag.
    pub tag: String,
    /// Keys of the Arabic reference that the language has.
    pub present: usize,
    /// Keys of the Arabic reference.
    pub total: usize,
    /// The same per part: `(name, present, total)`.
    pub parts: Vec<(String, usize, usize)>,
}

impl Coverage {
    /// Coverage in whole percent, rounded down (100 only when complete).
    pub fn percent(&self) -> usize {
        (self.present * 100).checked_div(self.total).unwrap_or(100)
    }
}

/// Coverage of the language `tag`, whose part files `file(part)` returns (a pack folder or the
/// source tree).
pub fn coverage(
    parts: &[PartSource],
    tag: &str,
    file: impl Fn(&PartSource) -> PathBuf,
) -> Coverage {
    let mut result = Coverage {
        tag: tag.to_string(),
        ..Coverage::default()
    };
    for part in parts {
        let Some(reference) = read_catalog(&part.dir.join("ar.ftl")) else {
            continue;
        };
        let other = read_catalog(&file(part)).unwrap_or_default();
        let total = reference.len();
        let present = reference.keys().filter(|key| other.contains(key)).count();
        result.present += present;
        result.total += total;
        result.parts.push((part.name.clone(), present, total));
    }
    result
}

/// Coverage of the pack in `pack_dir` (`<root>/<tag>/`).
pub fn pack_coverage(parts: &[PartSource], pack_dir: &Path) -> Coverage {
    let tag = pack_dir.file_name().and_then(|n| n.to_str()).unwrap_or("");
    coverage(parts, tag, |part| {
        pack_dir.join(format!("{}.ftl", part.name))
    })
}

/// Coverage of a language kept in the source tree (`<crate>/locales/<tag>.ftl`, like German).
pub fn tree_coverage(parts: &[PartSource], tag: &str) -> Coverage {
    coverage(parts, tag, |part| part.dir.join(format!("{tag}.ftl")))
}

/// The `lang.toml` of a new language: the CLDR plural rule of its tag, the given direction and
/// script, everything else as in English until the translator changes it.
pub fn new_info(tag: &str, name: &str, direction: Direction, script: &'static str) -> LangInfo {
    LangInfo {
        tag: String::from(tag).leak(),
        name: String::from(name).leak(),
        direction,
        script,
        plural: plural::rule_for_tag(tag),
        locale: format!("{}.UTF-8", tag.replace('-', "_")).leak(),
        keyboard: String::from(tag).leak(),
        version: "1",
        ..ENGLISH
    }
}

fn write_value(out: &mut String, key: &str, value: &str) {
    out.push_str(key);
    out.push_str(" = ");
    out.push_str(&value.replace('\n', "\n    "));
    out.push('\n');
}

/// Creates `<out_root>/<info.tag>/` with `lang.toml` and one `<part>.ftl` per part that lists
/// every key of the Arabic reference as a comment to fill in (the Arabic text above it).
pub fn scaffold(parts: &[PartSource], info: &LangInfo, out_root: &Path) -> io::Result<PathBuf> {
    if !valid_tag(info.tag) {
        return Err(io::Error::from(io::ErrorKind::InvalidInput));
    }
    let dir = out_root.join(info.tag);
    fs::create_dir_all(&dir)?;
    fs::write(dir.join("lang.toml"), info.to_toml())?;
    for part in parts {
        let source = fs::read_to_string(part.dir.join("ar.ftl"))?;
        let entries = split_entries(&source).unwrap_or_default();
        let mut out = format!("# {} – {}. Reference: ar.ftl.\n", part.name, info.tag);
        for entry in entries {
            out.push_str(&format!(
                "\n# ar: {}\n# {} =\n",
                entry.value.replace('\n', " ⏎ "),
                entry.key
            ));
        }
        fs::write(dir.join(format!("{}.ftl", part.name)), out)?;
    }
    Ok(dir)
}

/// `text` 40 % longer: the letters of the text (placeholders left out) repeated after it.
pub fn lengthen(text: &str) -> String {
    let mut letters = String::new();
    let mut depth = 0usize;
    for c in text.chars() {
        match c {
            '{' => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            c if depth == 0 && !c.is_whitespace() => letters.push(c),
            _ => {}
        }
    }
    if letters.is_empty() {
        letters.push('x');
    }
    let extra = (text.chars().count() * LONG_PERCENT).div_ceil(100).max(2);
    let padding: String = letters.chars().cycle().take(extra - 1).collect();
    format!("{text} {padding}")
}

/// Writes a test pack made from the English catalogs: `xx-long` (texts 40 % longer, left to
/// right) or `xx-rtl` (texts as in English, layout right to left).
pub fn test_pack(parts: &[PartSource], tag: &str, out_root: &Path) -> io::Result<PathBuf> {
    let long = tag == "xx-long";
    let (direction, name) = if long {
        (Direction::Ltr, "Long test")
    } else {
        (Direction::Rtl, "RTL test")
    };
    let info = new_info(tag, name, direction, "Latn");
    let info = LangInfo {
        plural: plural::rule_for_tag("en"),
        ..info
    };
    let dir = out_root.join(tag);
    fs::create_dir_all(&dir)?;
    fs::write(dir.join("lang.toml"), info.to_toml())?;
    for part in parts {
        let source = fs::read_to_string(part.dir.join("en.ftl"))?;
        let mut out = format!("# {} – test language {tag}, made from en.ftl.\n", part.name);
        for entry in split_entries(&source).unwrap_or_default() {
            let simple = !entry.value.contains("->") && !entry.value.contains('\n');
            let value = if long && simple {
                lengthen(&entry.value)
            } else {
                entry.value
            };
            write_value(&mut out, &entry.key, &value);
        }
        fs::write(dir.join(format!("{}.ftl", part.name)), out)?;
    }
    Ok(dir)
}

#[cfg(test)]
#[path = "tooling_tests.rs"]
mod tests;
