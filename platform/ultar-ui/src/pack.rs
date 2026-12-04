//! Theme packs: a look the person installs (from the Store) and switches to – for the phone and
//! the desktop alike. A pack is one text file (`theme.toml`):
//!
//! ```text
//! id = "sand"
//! version = "1"
//! name.en = "Sand"          # name.ar, name.de …
//!
//! [dark]                    # colour roles of `tokens.toml`; a role left out keeps the system's
//! ground = "#RRGGBB"
//! accent = "#RRGGBB"
//!
//! [light]
//! ground = "#RRGGBB"
//!
//! [layout]                  # how the shells arrange themselves (each key optional)
//! desktop_bar = "bottom"    # bottom | top
//! mobile_nav = "gestures"   # gestures | buttons
//! density = "comfortable"   # comfortable | compact
//! ```
//!
//! A pack only names values for roles the system already has: it cannot add code, and it is
//! refused unless text stays readable (the contrast rules of the design spec). High contrast
//! keeps its own palette whatever pack is active.

use crate::color::Color;
use crate::tokens::{ColorRole, Palette, ThemeKind, THEME};
use std::sync::RwLock;

/// Smallest contrast of text on its ground (design spec §3).
pub const TEXT_CONTRAST: f32 = 4.5;
/// Smallest contrast of a control's border on a surface.
pub const BORDER_CONTRAST: f32 = 3.0;
/// Environment variable with the path of the active pack, set by the app launcher.
pub const SESSION_PACK: &str = "ULTAR_THEME_PACK";
/// Longest pack file in bytes.
pub const MAX_PACK: usize = 16 * 1024;

/// Where the desktop's bar lies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BarEdge {
    /// At the bottom (standard).
    #[default]
    Bottom,
    /// At the top.
    Top,
}

/// How the phone is steered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MobileNav {
    /// Swipes from the edges (standard).
    #[default]
    Gestures,
    /// Three buttons.
    Buttons,
}

/// How much room rows and controls take.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Density {
    /// The system's spacing (standard).
    #[default]
    Comfortable,
    /// Tighter rows.
    Compact,
}

/// The arrangement a pack asks the shells for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Layout {
    /// Bar of the desktop (`None`: the pack leaves it to the setting `bar.layout`).
    pub desktop_bar: Option<BarEdge>,
    /// Steering of the phone.
    pub mobile_nav: MobileNav,
    /// Spacing.
    pub density: Density,
}

/// Why a pack was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PackError {
    /// Longer than [`MAX_PACK`].
    TooLong,
    /// A line that is neither `[section]`, `key = "value"` nor a comment (line number).
    Syntax(usize),
    /// No `id`, or one with other characters than `a-z`, `0-9`, `-` (1–32).
    BadId,
    /// A key the format does not know (its name).
    UnknownKey(String),
    /// A value that is not allowed for its key (the key).
    BadValue(String),
    /// Text would be hard to read: the pair of roles and the theme (`dark`/`light`).
    Contrast(&'static str, &'static str, &'static str),
}

impl std::fmt::Display for PackError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PackError::TooLong => f.write_str("pack too long"),
            PackError::Syntax(n) => write!(f, "line {n}: not understood"),
            PackError::BadId => f.write_str("id missing or not a-z, 0-9, -"),
            PackError::UnknownKey(k) => write!(f, "unknown key {k}"),
            PackError::BadValue(k) => write!(f, "bad value for {k}"),
            PackError::Contrast(a, b, t) => write!(f, "{t}: {a} on {b} is hard to read"),
        }
    }
}

impl std::error::Error for PackError {}

/// A theme pack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThemePack {
    /// Stable id (`a-z`, `0-9`, `-`).
    pub id: String,
    /// Version as the author wrote it.
    pub version: String,
    /// Names by language tag (`en`, `ar`, `de` …).
    pub names: Vec<(String, String)>,
    dark: Palette,
    light: Palette,
    /// The arrangement it asks for.
    pub layout: Layout,
}

/// A colour written `#RRGGBB`.
pub fn hex(text: &str) -> Option<Color> {
    let h = text
        .strip_prefix('#')
        .filter(|h| h.len() == 6 && h.is_ascii())?;
    let part = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
    Some(Color::rgb(part(0)?, part(2)?, part(4)?))
}

/// The pairs that must stay readable: (front, back, smallest contrast).
const PAIRS: [(ColorRole, ColorRole, f32); 9] = [
    (ColorRole::Text, ColorRole::Ground, TEXT_CONTRAST),
    (ColorRole::Text, ColorRole::Bar, TEXT_CONTRAST),
    (ColorRole::Text, ColorRole::Surface, TEXT_CONTRAST),
    (ColorRole::Text, ColorRole::Raised, TEXT_CONTRAST),
    (ColorRole::TextMuted, ColorRole::Surface, TEXT_CONTRAST),
    (ColorRole::OnAccent, ColorRole::Accent, TEXT_CONTRAST),
    (ColorRole::AccentText, ColorRole::Surface, TEXT_CONTRAST),
    (ColorRole::Danger, ColorRole::Surface, TEXT_CONTRAST),
    (
        ColorRole::ControlBorder,
        ColorRole::Surface,
        BORDER_CONTRAST,
    ),
];

fn readable(p: &Palette, theme: &'static str) -> Result<(), PackError> {
    for (front, back, least) in PAIRS {
        if p.get(front).contrast_ratio(p.get(back)) < least {
            return Err(PackError::Contrast(front.name(), back.name(), theme));
        }
    }
    Ok(())
}

fn choice<T: Copy>(key: &str, value: &str, of: &[(&str, T)]) -> Result<T, PackError> {
    of.iter()
        .find(|(w, _)| *w == value)
        .map(|(_, t)| *t)
        .ok_or_else(|| PackError::BadValue(key.to_owned()))
}

impl ThemePack {
    /// Reads and checks a pack.
    pub fn parse(text: &str) -> Result<ThemePack, PackError> {
        if text.len() > MAX_PACK {
            return Err(PackError::TooLong);
        }
        let mut pack = ThemePack {
            id: String::new(),
            version: String::new(),
            names: Vec::new(),
            dark: THEME.dark,
            light: THEME.light,
            layout: Layout::default(),
        };
        let (mut dark, mut light) = (roles(&THEME.dark), roles(&THEME.light));
        let mut section = String::new();
        for (n, raw) in text.lines().enumerate() {
            let line = raw.split('#').next().unwrap_or("").trim();
            // a colour value starts with '#': cut the comment only after the closing quote
            let line = if raw.contains("\"#") {
                raw.rsplit_once('"').map_or(line, |(a, _)| a).trim()
            } else {
                line
            };
            if line.is_empty() {
                continue;
            }
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                section = name.trim().to_owned();
                continue;
            }
            let (key, value) = line.split_once('=').ok_or(PackError::Syntax(n + 1))?;
            let (key, value) = (
                key.trim(),
                value.trim().trim_start_matches('"').trim_end_matches('"'),
            );
            pack.set(&section, key, value, &mut dark, &mut light)?;
        }
        let ok = !pack.id.is_empty()
            && pack.id.len() <= 32
            && pack
                .id
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
        if !ok {
            return Err(PackError::BadId);
        }
        pack.dark = Palette::from_roles(dark);
        pack.light = Palette::from_roles(light);
        readable(&pack.dark, "dark")?;
        readable(&pack.light, "light")?;
        Ok(pack)
    }

    fn set(
        &mut self,
        section: &str,
        key: &str,
        value: &str,
        dark: &mut Roles,
        light: &mut Roles,
    ) -> Result<(), PackError> {
        match (section, key) {
            ("", "id") => self.id = value.to_owned(),
            ("", "version") => self.version = value.chars().take(24).collect(),
            ("", k) if k.starts_with("name.") => self
                .names
                .push((k[5..].to_owned(), value.chars().take(48).collect())),
            ("dark" | "light", k) => {
                // The security colour is the system's alone (R8): a pack cannot name it, so
                // nothing it draws can look like a sign of the system.
                let role = ColorRole::ALL
                    .into_iter()
                    .filter(|r| *r != ColorRole::Protected)
                    .find(|r| r.name() == k)
                    .ok_or_else(|| PackError::UnknownKey(k.to_owned()))?;
                let colour = hex(value).ok_or_else(|| PackError::BadValue(k.to_owned()))?;
                let into = if section == "dark" { dark } else { light };
                into[role as usize] = colour;
            }
            ("layout", "desktop_bar") => {
                self.layout.desktop_bar = Some(choice(
                    key,
                    value,
                    &[("bottom", BarEdge::Bottom), ("top", BarEdge::Top)],
                )?)
            }
            ("layout", "mobile_nav") => {
                self.layout.mobile_nav = choice(
                    key,
                    value,
                    &[
                        ("gestures", MobileNav::Gestures),
                        ("buttons", MobileNav::Buttons),
                    ],
                )?
            }
            ("layout", "density") => {
                self.layout.density = choice(
                    key,
                    value,
                    &[
                        ("comfortable", Density::Comfortable),
                        ("compact", Density::Compact),
                    ],
                )?
            }
            (_, k) => return Err(PackError::UnknownKey(k.to_owned())),
        }
        Ok(())
    }

    /// Reads the pack file at `path`.
    pub fn load(path: &std::path::Path) -> Result<ThemePack, PackError> {
        let big = std::fs::metadata(path).is_ok_and(|m| m.len() > MAX_PACK as u64);
        if big {
            return Err(PackError::TooLong);
        }
        let text = std::fs::read_to_string(path).map_err(|_| PackError::Syntax(0))?;
        ThemePack::parse(&text)
    }

    /// The palette of a theme kind.
    pub const fn palette(&self, kind: ThemeKind) -> &Palette {
        match kind {
            ThemeKind::Dark => &self.dark,
            ThemeKind::Light => &self.light,
        }
    }

    /// The name in `lang` (else English, else the id).
    pub fn name(&self, lang: &str) -> &str {
        let of = |l: &str| {
            self.names
                .iter()
                .find(|(k, _)| k == l)
                .map(|(_, n)| n.as_str())
        };
        of(lang).or_else(|| of("en")).unwrap_or(&self.id)
    }
}

type Roles = [Color; ColorRole::ALL.len()];

fn roles(p: &Palette) -> Roles {
    ColorRole::ALL.map(|r| p.get(r))
}

/// The pack in use by this program (`None`: the system's own look).
static ACTIVE: RwLock<Option<&'static ThemePack>> = RwLock::new(None);

/// Switches this program to `pack` (`None`: back to the system's look). A pack stays in memory
/// for the life of the program: palettes are handed out as `'static`.
pub fn activate(pack: Option<ThemePack>) {
    let leaked = pack.map(|p| &*Box::leak(Box::new(p)));
    if let Ok(mut a) = ACTIVE.write() {
        *a = leaked;
    }
}

/// The pack in use.
pub fn active() -> Option<&'static ThemePack> {
    ACTIVE.read().ok().and_then(|a| *a)
}

/// The palette in use for a theme kind: the active pack's, else the system's.
pub fn palette(kind: ThemeKind) -> &'static Palette {
    match active() {
        Some(p) => p.palette(kind),
        None => THEME.palette(kind),
    }
}

/// The arrangement in use (the system's without a pack).
pub fn layout() -> Layout {
    active().map(|p| p.layout).unwrap_or_default()
}

/// Activates the pack the app launcher names in [`SESSION_PACK`], if it is a good one; a missing
/// or refused pack leaves the system's look.
pub fn activate_from_session() {
    let pack = std::env::var(SESSION_PACK)
        .ok()
        .filter(|p| !p.is_empty())
        .and_then(|p| ThemePack::load(std::path::Path::new(&p)).ok());
    if pack.is_some() || active().is_some() {
        activate(pack);
    }
}

/// Where packs live: `<root>/<id>/theme.toml`, the person's (installed from the Store) before
/// the system's.
pub const DIRS: [&str; 2] = ["/data/ultar/themes", "/usr/share/ultar/themes"];

/// The file of pack `id` below one of `dirs` (`None`: not installed, or not an id).
pub fn find(id: &str, dirs: &[&str]) -> Option<std::path::PathBuf> {
    let ok = !id.is_empty()
        && id.len() <= 32
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    if !ok {
        return None;
    }
    dirs.iter()
        .map(|d| std::path::Path::new(d).join(id).join("theme.toml"))
        .find(|p| p.is_file())
}

/// Switches this program to the installed pack `id` (`ultar`, an unknown or a refused pack:
/// the system's own look); `true` when the pack in use changed.
pub fn switch_to(id: &str, dirs: &[&str]) -> bool {
    let before = active().map(|p| p.id.clone());
    let pack = find(id, dirs).and_then(|f| ThemePack::load(&f).ok());
    let after = pack.as_ref().map(|p| p.id.clone());
    if before != after {
        activate(pack);
    }
    before != after
}

/// Every good pack installed below `dirs` (a pack of the same id in an earlier directory wins).
pub fn installed(dirs: &[&str]) -> Vec<ThemePack> {
    let mut out: Vec<ThemePack> = Vec::new();
    for d in dirs {
        let Ok(list) = std::fs::read_dir(d) else {
            continue;
        };
        for e in list.flatten().take(256) {
            if let Ok(p) = ThemePack::load(&e.path().join("theme.toml")) {
                let same_dir = e.file_name().to_str() == Some(p.id.as_str());
                if same_dir && !out.iter().any(|o| o.id == p.id) {
                    out.push(p);
                }
            }
        }
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}
