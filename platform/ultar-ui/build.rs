//! Generates the Rust design tokens of `ultar-ui` from `tokens.toml` (the one source of every
//! visual value, design spec §3). The output is included by `src/tokens/mod.rs`.

use std::fmt::{self, Write as _};
use std::path::PathBuf;
use toml::{Table, Value};

/// Why token generation failed.
#[derive(Debug)]
enum GenError {
    Io(std::io::Error),
    Parse(toml::de::Error),
    Missing(String),
    Invalid(String),
    Env(std::env::VarError),
}

impl fmt::Display for GenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GenError::Io(e) => write!(f, "tokens.toml: {e}"),
            GenError::Parse(e) => write!(f, "tokens.toml: {e}"),
            GenError::Missing(k) => write!(f, "tokens.toml: missing `{k}`"),
            GenError::Invalid(k) => write!(f, "tokens.toml: invalid value for `{k}`"),
            GenError::Env(e) => write!(f, "environment: {e}"),
        }
    }
}

impl std::error::Error for GenError {}

impl From<fmt::Error> for GenError {
    fn from(_: fmt::Error) -> Self {
        GenError::Invalid("formatting".into())
    }
}

type Res<T> = Result<T, GenError>;

fn main() -> Res<()> {
    println!("cargo:rerun-if-changed=tokens.toml");
    println!("cargo:rerun-if-changed=build.rs");
    let source = std::fs::read_to_string("tokens.toml").map_err(GenError::Io)?;
    let root: Table = source.parse().map_err(GenError::Parse)?;
    let mut out = String::new();
    gen_scale(&mut out, &root, "space", "values", "Space", "Spacing step")?;
    gen_scale(&mut out, &root, "type", "sizes", "TypeSize", "Type size")?;
    gen_radius(&mut out, &root)?;
    gen_numbers(
        &mut out,
        &root,
        "size",
        "f32",
        "Fixed sizes in logical points.",
    )?;
    gen_numbers(
        &mut out,
        &root,
        "motion",
        "u32",
        "Durations in milliseconds.",
    )?;
    gen_numbers(
        &mut out,
        &root,
        "layout",
        "f32",
        "Size-class limits (logical width).",
    )?;
    gen_numbers(&mut out, &root, "shadow", "f32", "The one elevation level.")?;
    gen_typography(&mut out, &root)?;
    gen_state(&mut out, &root)?;
    gen_themes(&mut out, &root)?;
    gen_contrast(&mut out, &root)?;
    gen_apps(&mut out, &root)?;
    let dir = std::env::var("OUT_DIR").map_err(GenError::Env)?;
    std::fs::write(PathBuf::from(dir).join("tokens_gen.rs"), out).map_err(GenError::Io)
}

fn table<'a>(root: &'a Table, path: &str) -> Res<&'a Table> {
    let mut current = root;
    for part in path.split('.') {
        current = current
            .get(part)
            .and_then(Value::as_table)
            .ok_or_else(|| GenError::Missing(path.to_string()))?;
    }
    Ok(current)
}

fn number(value: &Value, key: &str) -> Res<f64> {
    match value {
        Value::Integer(i) => Ok(*i as f64),
        Value::Float(f) => Ok(*f),
        _ => Err(GenError::Invalid(key.to_string())),
    }
}

fn numbers(root: &Table, section: &str, key: &str) -> Res<Vec<f64>> {
    let path = format!("{section}.{key}");
    let list = table(root, section)?
        .get(key)
        .and_then(Value::as_array)
        .ok_or_else(|| GenError::Missing(path.clone()))?;
    if list.is_empty() {
        return Err(GenError::Invalid(path));
    }
    list.iter().map(|v| number(v, &path)).collect()
}

fn float(value: f64) -> String {
    format!("{value:?}")
}

fn camel(name: &str) -> String {
    name.split('_')
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect()
}

/// An enum with one variant per scale value (`S4`, `S8`, …) so that no other value can be named.
fn gen_scale(
    out: &mut String,
    root: &Table,
    section: &str,
    key: &str,
    name: &str,
    doc: &str,
) -> Res<()> {
    let values = numbers(root, section, key)?;
    writeln!(
        out,
        "/// {doc}s from `[{section}] {key}`; no other value exists."
    )?;
    writeln!(
        out,
        "#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]"
    )?;
    writeln!(out, "pub enum {name} {{")?;
    for v in &values {
        writeln!(out, "    /// {doc} of {v} logical points.\n    S{v},")?;
    }
    writeln!(out, "}}\nimpl {name} {{")?;
    writeln!(out, "    /// All steps, smallest first.")?;
    write!(out, "    pub const ALL: [{name}; {}] = [", values.len())?;
    for v in &values {
        write!(out, "{name}::S{v}, ")?;
    }
    writeln!(out, "];\n    /// The value in logical points.")?;
    writeln!(
        out,
        "    pub const fn points(self) -> f32 {{\n        match self {{"
    )?;
    for v in &values {
        writeln!(out, "            {name}::S{v} => {},", float(*v))?;
    }
    writeln!(out, "        }}\n    }}\n}}")?;
    Ok(())
}

fn gen_radius(out: &mut String, root: &Table) -> Res<()> {
    let radii = table(root, "radius")?;
    writeln!(out, "/// Corner radii from `[radius]`.")?;
    writeln!(
        out,
        "#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]\npub enum Radius {{"
    )?;
    for key in radii.keys() {
        writeln!(out, "    /// Radius `{key}`.\n    {},", camel(key))?;
    }
    writeln!(
        out,
        "}}\nimpl Radius {{\n    /// The radius in logical points."
    )?;
    writeln!(
        out,
        "    pub const fn points(self) -> f32 {{\n        match self {{"
    )?;
    for (key, value) in radii {
        let v = float(number(value, key)?);
        writeln!(out, "            Radius::{} => {v},", camel(key))?;
    }
    writeln!(out, "        }}\n    }}\n}}")?;
    Ok(())
}

/// A module of numeric constants, one per key of a flat section.
fn gen_numbers(out: &mut String, root: &Table, section: &str, ty: &str, doc: &str) -> Res<()> {
    writeln!(out, "/// {doc}\npub mod {section} {{")?;
    for (key, value) in table(root, section)? {
        let n = number(value, key)?;
        let literal = if ty == "u32" {
            if n < 0.0 || n.fract() != 0.0 {
                return Err(GenError::Invalid(format!("{section}.{key}")));
            }
            format!("{}", n as u32)
        } else {
            float(n)
        };
        writeln!(out, "    /// Token `{section}.{key}`.")?;
        writeln!(
            out,
            "    pub const {}: {ty} = {literal};",
            key.to_ascii_uppercase()
        )?;
    }
    writeln!(out, "}}")?;
    Ok(())
}

fn gen_typography(out: &mut String, root: &Table) -> Res<()> {
    let ty = table(root, "type")?;
    writeln!(
        out,
        "/// Typography tokens from `[type]`.\npub mod typography {{"
    )?;
    for (key, value) in ty {
        let name = key.to_ascii_uppercase();
        match value {
            Value::String(s) => {
                writeln!(out, "    /// Token `type.{key}`.\n    pub const {name}: &str = {s:?};")?
            }
            Value::Float(f) => writeln!(
                out,
                "    /// Token `type.{key}`.\n    pub const {name}: f32 = {};",
                float(*f)
            )?,
            Value::Integer(i) if key == "body" => writeln!(
                out,
                "    /// Token `type.{key}`.\n    pub const {name}: super::TypeSize = super::TypeSize::S{i};"
            )?,
            Value::Integer(i) => writeln!(
                out,
                "    /// Token `type.{key}`.\n    pub const {name}: u16 = {i};"
            )?,
            _ => {}
        }
    }
    let weights = numbers(root, "type", "weights")?;
    write!(
        out,
        "    /// Token `type.weights`.\n    pub const WEIGHTS: [u16; {}] = [",
        weights.len()
    )?;
    for w in weights {
        write!(out, "{}, ", w as u16)?;
    }
    writeln!(out, "];\n}}")?;
    Ok(())
}

/// `[state]`: numbers become constants, strings name a colour role of the themes.
fn gen_state(out: &mut String, root: &Table) -> Res<()> {
    let roles = table(root, "theme.dark")?;
    writeln!(
        out,
        "/// How interaction states change a widget (`[state]`).\npub mod state {{"
    )?;
    for (key, value) in table(root, "state")? {
        let name = key.to_ascii_uppercase();
        writeln!(out, "    /// Token `state.{key}`.")?;
        match value {
            Value::String(role) if roles.contains_key(role) => writeln!(
                out,
                "    pub const {name}: super::ColorRole = super::ColorRole::{};",
                camel(role)
            )?,
            Value::String(_) => return Err(GenError::Invalid(format!("state.{key}"))),
            other => {
                let n = number(other, key)?;
                if !(0.0..=1.0).contains(&n) {
                    return Err(GenError::Invalid(format!("state.{key}")));
                }
                writeln!(out, "    pub const {name}: f32 = {};", float(n))?
            }
        }
    }
    writeln!(out, "}}")?;
    Ok(())
}

fn colour(text: &str, key: &str) -> Res<String> {
    let hex = text.strip_prefix('#').unwrap_or("");
    if hex.len() != 6 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(GenError::Invalid(key.to_string()));
    }
    Ok(format!(
        "Color::rgb(0x{}, 0x{}, 0x{})",
        &hex[0..2],
        &hex[2..4],
        &hex[4..6]
    ))
}

fn gen_themes(out: &mut String, root: &Table) -> Res<()> {
    let dark = table(root, "theme.dark")?;
    let light = table(root, "theme.light")?;
    if !dark.keys().eq(light.keys()) {
        return Err(GenError::Invalid(
            "theme.light (roles differ from theme.dark)".into(),
        ));
    }
    let contrast = table(root, "theme.contrast")?;
    if !dark.keys().eq(contrast.keys()) {
        return Err(GenError::Invalid(
            "theme.contrast (roles differ from theme.dark)".into(),
        ));
    }
    writeln!(
        out,
        "/// Colour roles from `[theme.*]`; code names roles, never values."
    )?;
    writeln!(
        out,
        "#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]\npub enum ColorRole {{"
    )?;
    for key in dark.keys() {
        writeln!(out, "    /// Role `{key}`.\n    {},", camel(key))?;
    }
    writeln!(
        out,
        "}}\nimpl ColorRole {{\n    /// All roles in index order."
    )?;
    write!(out, "    pub const ALL: [ColorRole; {}] = [", dark.len())?;
    for key in dark.keys() {
        write!(out, "ColorRole::{}, ", camel(key))?;
    }
    writeln!(
        out,
        "];\n    /// The role name as written in `tokens.toml`."
    )?;
    writeln!(
        out,
        "    pub const fn name(self) -> &'static str {{\n        match self {{"
    )?;
    for key in dark.keys() {
        writeln!(out, "            ColorRole::{} => {key:?},", camel(key))?;
    }
    writeln!(out, "        }}\n    }}\n}}")?;
    for (name, table_name, theme) in [
        ("DARK", "dark", dark),
        ("LIGHT", "light", light),
        ("HIGH_CONTRAST", "contrast", contrast),
    ] {
        writeln!(out, "/// Palette of `[theme.{table_name}]`.")?;
        write!(out, "pub const {name}: Palette = Palette::from_roles([")?;
        for (key, value) in theme {
            let text = value
                .as_str()
                .ok_or_else(|| GenError::Invalid(key.clone()))?;
            write!(out, "{}, ", colour(text, key)?)?;
        }
        writeln!(out, "]);")?;
    }
    Ok(())
}

/// A role list of `[contrast]` as Rust (`ColorRole::Text, …`); every name must be a role.
fn role_list(roles: &Table, list: &[Value], key: &str) -> Res<String> {
    let mut out = String::new();
    for value in list {
        let name = value
            .as_str()
            .filter(|n| roles.contains_key(*n))
            .ok_or_else(|| GenError::Invalid(format!("contrast.{key}")))?;
        write!(out, "super::ColorRole::{}, ", camel(name))?;
    }
    Ok(out)
}

/// `[contrast]`: the colour pairs the toolkit checks automatically (plan S26).
fn gen_contrast(out: &mut String, root: &Table) -> Res<()> {
    let roles = table(root, "theme.dark")?;
    let section = table(root, "contrast")?;
    writeln!(
        out,
        "/// The pairs of `[contrast]` checked in every theme (plan S26).\npub mod contrast {{"
    )?;
    for (key, value) in section {
        let name = key.to_ascii_uppercase();
        writeln!(out, "    /// Token `contrast.{key}`.")?;
        match value {
            Value::Array(list) if list.iter().all(Value::is_array) => {
                write!(
                    out,
                    "    pub const {name}: &[(super::ColorRole, super::ColorRole)] = &["
                )?;
                for pair in list.iter().filter_map(Value::as_array) {
                    if pair.len() != 2 {
                        return Err(GenError::Invalid(format!("contrast.{key}")));
                    }
                    write!(
                        out,
                        "({}), ",
                        role_list(roles, pair, key)?.trim_end_matches(", ")
                    )?;
                }
                writeln!(out, "];")?;
            }
            Value::Array(list) => writeln!(
                out,
                "    pub const {name}: &[super::ColorRole] = &[{}];",
                role_list(roles, list, key)?
            )?,
            Value::String(role) => writeln!(
                out,
                "    pub const {name}: super::ColorRole = {};",
                role_list(roles, &[Value::String(role.clone())], key)?.trim_end_matches(", ")
            )?,
            other => writeln!(
                out,
                "    pub const {name}: f32 = {};",
                float(number(other, key)?)
            )?,
        }
    }
    writeln!(out, "}}")?;
    Ok(())
}

/// `[app_groups]`, `[apps]`, `[app_categories]`: the one table of the app symbol family.
fn gen_apps(out: &mut String, root: &Table) -> Res<()> {
    let roles = table(root, "theme.dark")?;
    let groups = table(root, "app_groups")?;
    writeln!(
        out,
        "/// The app symbol family: `[app_groups]`, `[apps]`, `[app_categories]`.\npub mod apps {{"
    )?;
    writeln!(out, "    /// Group word → colour role (`[app_groups]`).")?;
    write!(
        out,
        "    pub const GROUPS: &[(&str, super::ColorRole)] = &["
    )?;
    for (group, role) in groups {
        let role = role
            .as_str()
            .filter(|r| roles.contains_key(*r))
            .ok_or_else(|| GenError::Invalid(format!("app_groups.{group}")))?;
        write!(out, "({group:?}, super::ColorRole::{}), ", camel(role))?;
    }
    writeln!(out, "];")?;
    writeln!(
        out,
        "    /// App id → (group word, sign icon name) (`[apps]`)."
    )?;
    write!(out, "    pub const TABLE: &[(&str, &str, &str)] = &[")?;
    for (id, value) in table(root, "apps")? {
        let pair: Vec<&str> = value
            .as_array()
            .map(|a| a.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        match pair.as_slice() {
            [group, sign] if groups.contains_key(*group) => {
                write!(out, "({id:?}, {group:?}, {sign:?}), ")?
            }
            _ => return Err(GenError::Invalid(format!("apps.{id}"))),
        }
    }
    writeln!(out, "];")?;
    writeln!(
        out,
        "    /// Store category → group word (`[app_categories]`)."
    )?;
    write!(out, "    pub const CATEGORIES: &[(&str, &str)] = &[")?;
    for (category, group) in table(root, "app_categories")? {
        let group = group
            .as_str()
            .filter(|g| groups.contains_key(*g))
            .ok_or_else(|| GenError::Invalid(format!("app_categories.{category}")))?;
        write!(out, "({category:?}, {group:?}), ")?;
    }
    writeln!(out, "];\n}}")?;
    Ok(())
}
