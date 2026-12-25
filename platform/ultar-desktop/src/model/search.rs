//! The overview search (DESKTOP-SPEC §5.1 "Suche"): one field, results grouped – apps,
//! settings (jumps to the panel), calculation, commands, characters, Store apps. Arabic matches
//! without regard to vowel marks and letter variants (`ultar_i18n::arabic::search_matches`). The
//! characters come from a table that ships with the shell (`model::characters`); the Store apps
//! come from the Store's cached, signature-checked catalogue (`model::store`), offered when not
//! installed. The files are the names of the person's file areas the shell walked last
//! (`model::file_search`), matched by name.

use super::apps::AppInfo;
use super::file_search::{FileIndex, FoundFile};
use ultar_catalog::Catalog;
use ultar_i18n::{arabic, Translator};

/// The calculator lives in its own module; re-exported so the search and its callers use one
/// name (`search.source.calculator`).
pub use super::calc::calculate;

/// Most results per group.
pub const MAX_PER_GROUP: usize = 6;
/// Longest query in characters.
pub const MAX_QUERY: usize = 200;
/// Shortest query offered to the helper (characters).
pub const MIN_HELPER: usize = 3;

/// A command the search offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Command {
    /// Lock the screen.
    Lock,
    /// Open the power menu.
    Power,
    /// Open the display mode panel (Super+P).
    DisplayMode,
    /// Open the quick settings.
    QuickSettings,
}

impl Command {
    /// All commands.
    pub const ALL: [Command; 4] = [
        Command::Lock,
        Command::Power,
        Command::DisplayMode,
        Command::QuickSettings,
    ];

    /// Catalog key of its name (words to match are in the same entry).
    pub fn key(self) -> &'static str {
        match self {
            Command::Lock => "desk.cmd.lock",
            Command::Power => "desk.cmd.power",
            Command::DisplayMode => "desk.cmd.display_mode",
            Command::QuickSettings => "desk.cmd.quick",
        }
    }
}

/// Panels of Settings the search can jump to (DESKTOP-SPEC §8; `settingsd` panels).
pub const SETTING_PANELS: [&str; 10] = [
    "display",
    "appearance",
    "desktop_bar",
    "windows",
    "notifications",
    "power",
    "region",
    "date_time",
    "privacy",
    "account",
];

/// The area of the Settings app that shows a panel (`settings://<area>`): the launcher
/// hands it to Settings as `--area <area>`, which accepts only the ids of its areas.
pub fn panel_area(panel: &str) -> &str {
    match panel {
        "display" => "displays",
        "desktop_bar" => "desktop",
        "date_time" => "datetime",
        "account" => "accounts",
        other => other,
    }
}

/// One result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Hit {
    /// Start or raise an app.
    App(String),
    /// An app from the Store's catalogue that is not installed; choosing it opens the Store
    /// on that app (`store://app/<id>`).
    Store(String),
    /// Open Settings at a panel.
    Setting(&'static str),
    /// A file of the person's areas, found by its name; choosing it opens it with its default
    /// app.
    File(FoundFile),
    /// A calculation and its result (digits 0–9).
    Calc(String),
    /// Run a command.
    Command(Command),
    /// A character (emoji, symbol, Arabic letter) from the table; choosing it inserts it.
    Character(String),
    /// A remembered search or opened result; choosing it runs it again.
    History(super::history::Record),
    /// Ask the helper this (the whole query, in the person's words).
    Helper(String),
}

/// What the search looks through: the switches of Settings > Search (`search.source.*`,
/// `search.arabic_variants`). Everything is on until the settings say otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sources {
    /// Installed apps.
    pub apps: bool,
    /// Apps from the Store's catalogue that are not installed (`search.source.store`).
    pub store: bool,
    /// Panels of Settings.
    pub settings: bool,
    /// Files of the person's areas, by name (`search.source.files`).
    pub files: bool,
    /// Calculations.
    pub calculator: bool,
    /// Commands (lock, power, display mode, quick settings).
    pub commands: bool,
    /// Characters (emoji, symbols, Arabic letters) from the shell's table.
    pub characters: bool,
    /// Remembered searches and opened results (`search.history`).
    pub history: bool,
    /// Opened files among them (`privacy.file_history`).
    pub opened_files: bool,
    /// Arabic matches without regard to vowel marks and letter variants.
    pub arabic_variants: bool,
    /// The helper answers on this device (`agent.state` was seen).
    pub helper: bool,
}

impl Default for Sources {
    fn default() -> Self {
        Sources {
            apps: true,
            store: true,
            settings: true,
            files: true,
            calculator: true,
            commands: true,
            characters: true,
            history: true,
            opened_files: true,
            arabic_variants: true,
            helper: false,
        }
    }
}

impl Sources {
    /// The settings the search follows.
    pub const KEYS: [&'static str; 10] = [
        "search.source.apps",
        "search.source.store",
        "search.source.settings",
        "search.source.files",
        "search.source.calculator",
        "search.source.commands",
        "search.source.characters",
        "search.history",
        "privacy.file_history",
        "search.arabic_variants",
    ];

    /// Takes the value of one of [`Sources::KEYS`]; `false` for any other key.
    pub fn set(&mut self, key: &str, on: bool) -> bool {
        let field = match key {
            "search.source.apps" => &mut self.apps,
            "search.source.store" => &mut self.store,
            "search.source.settings" => &mut self.settings,
            "search.source.files" => &mut self.files,
            "search.source.calculator" => &mut self.calculator,
            "search.source.commands" => &mut self.commands,
            "search.source.characters" => &mut self.characters,
            "search.history" => &mut self.history,
            "privacy.file_history" => &mut self.opened_files,
            "search.arabic_variants" => &mut self.arabic_variants,
            _ => return false,
        };
        *field = on;
        true
    }
}

fn matches(text: &str, query: &str, variants: bool) -> bool {
    (variants && arabic::search_matches(text, query))
        || text.to_lowercase().contains(&query.to_lowercase())
}

/// Searches every source; an empty (or only blank) query has no results.
pub fn search(query: &str, apps: &[AppInfo], tr: &Translator) -> Vec<Hit> {
    search_in(query, apps, tr, Sources::default())
}

/// Searches the sources that are switched on; an empty (or only blank) query has no results.
/// No history is offered (see [`search_in_with_history`] for the shell's own list).
pub fn search_in(query: &str, apps: &[AppInfo], tr: &Translator, sources: Sources) -> Vec<Hit> {
    search_in_with_history(
        query,
        apps,
        tr,
        sources,
        &super::history::History::default(),
        None,
    )
}

/// Like [`search_in`], also offering the remembered searches and opened results that match
/// (`search.history`), newest first, before the helper, and the Store's catalogue apps that
/// are not installed (`store`, `search.source.store`).
pub fn search_in_with_history(
    query: &str,
    apps: &[AppInfo],
    tr: &Translator,
    sources: Sources,
    history: &super::history::History,
    store: Option<&Catalog>,
) -> Vec<Hit> {
    let kept = Kept {
        history,
        store,
        files: &FileIndex::default(),
    };
    search_kept(query, apps, tr, sources, &kept)
}

/// What the shell keeps for the search beside its own tables: the remembered entries, the
/// Store's catalogue and the names of the person's files.
#[derive(Debug, Clone, Copy)]
pub struct Kept<'a> {
    /// The remembered searches and opened results (`search.history`).
    pub history: &'a super::history::History,
    /// The Store's verified catalogue (`search.source.store`).
    pub store: Option<&'a Catalog>,
    /// The names of the last walk through the person's areas (`search.source.files`).
    pub files: &'a FileIndex,
}

/// Like [`search_in_with_history`], also offering the files whose names match, after the
/// settings (DESKTOP-SPEC §5.1: apps · settings · files · …), at most [`MAX_PER_GROUP`].
pub fn search_kept(
    query: &str,
    apps: &[AppInfo],
    tr: &Translator,
    sources: Sources,
    kept: &Kept<'_>,
) -> Vec<Hit> {
    let query: String = query.chars().take(MAX_QUERY).collect();
    let query = query.trim();
    if query.is_empty() {
        return Vec::new();
    }
    let variants = sources.arabic_variants;
    let mut out = Vec::new();
    if sources.apps {
        out.extend(
            apps.iter()
                .filter(|a| matches(&a.display_name(tr), query, variants) || a.id.contains(query))
                .take(MAX_PER_GROUP)
                .map(|a| Hit::App(a.id.clone())),
        );
    }
    if let Some(catalog) = kept.store.filter(|_| sources.store) {
        out.extend(store_hits(query, catalog, apps, variants));
    }
    out.extend(settings_and_files(query, tr, sources, kept.files));
    if let Some(value) = calculate(query).filter(|_| sources.calculator) {
        out.push(Hit::Calc(value));
    }
    if sources.commands {
        out.extend(
            Command::ALL
                .into_iter()
                .filter(|c| {
                    matches(&tr.t(c.key()), query, variants)
                        || matches(&tr.t(&format!("{}.words", c.key())), query, variants)
                })
                .map(Hit::Command),
        );
    }
    out.extend(table_hits(query, variants, sources, kept.history));
    // Always last: whatever was typed can be asked of the helper.
    if sources.helper && query.chars().count() >= MIN_HELPER {
        out.push(Hit::Helper(query.to_owned()));
    }
    out
}

/// The panels of Settings and the person's files whose names match, each bounded to
/// [`MAX_PER_GROUP`] and only while its source is on.
fn settings_and_files(
    query: &str,
    tr: &Translator,
    sources: Sources,
    files: &FileIndex,
) -> Vec<Hit> {
    let variants = sources.arabic_variants;
    let mut out = Vec::new();
    if sources.settings {
        out.extend(
            SETTING_PANELS
                .iter()
                .filter(|p| matches(&tr.t(&format!("desk.search.panel.{p}")), query, variants))
                .take(MAX_PER_GROUP)
                .map(|p| Hit::Setting(p)),
        );
    }
    if sources.files {
        out.extend(
            files
                .files
                .iter()
                .filter(|f| matches(&f.name, query, variants))
                .take(MAX_PER_GROUP)
                .map(|f| Hit::File(f.clone())),
        );
    }
    out
}

/// The Store's catalogue apps that match and are **not installed** (an installed app is
/// already offered by the apps source). The catalogue id is mapped to the shell's app id
/// (`org.ultar.<id>` for one-part ids) before comparing with the installed list. Bounded to
/// [`MAX_PER_GROUP`]; choosing one opens the Store on that app.
fn store_hits(query: &str, catalog: &Catalog, apps: &[AppInfo], variants: bool) -> Vec<Hit> {
    catalog
        .apps
        .iter()
        .filter(|a| {
            let shell_id = crate::ports::bus::shell_id(&a.id);
            !apps.iter().any(|i| i.id == shell_id)
        })
        .filter(|a| {
            a.name.texts().iter().any(|t| matches(t, query, variants))
                || matches(&a.summary.en, query, variants)
                || matches(&a.summary.ar, query, variants)
                || a.id.contains(query)
        })
        .take(MAX_PER_GROUP)
        .map(|a| Hit::Store(a.id.clone()))
        .collect()
}

/// The characters and the remembered entries that match (the shell's own tables), each
/// bounded to [`MAX_PER_GROUP`].
fn table_hits(
    query: &str,
    variants: bool,
    sources: Sources,
    history: &super::history::History,
) -> Vec<Hit> {
    let mut out = Vec::new();
    if sources.characters {
        out.extend(
            super::characters::search(query, variants)
                .into_iter()
                // no empty box is offered: a character no installed font has is left out
                .filter(|c| ultar_ui::text::font_packs::drawable(&c.ch))
                .take(MAX_PER_GROUP)
                .map(|c| Hit::Character(c.ch.clone())),
        );
    }
    if sources.history {
        out.extend(
            history
                .matching(query, variants)
                .take(MAX_PER_GROUP)
                .map(|r| Hit::History(r.clone())),
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::apps::base_apps;
    use ultar_i18n::Lang;

    #[test]
    fn apps_settings_commands_and_sums_are_found() {
        let ar = crate::i18n::translator(Lang::Ar).unwrap();
        let hits = search("الملفات", &base_apps(), &ar);
        assert_eq!(hits[0], Hit::App("org.ultar.files".into()));
        // Without vowel marks or with them, the same.
        assert!(search("المِلفات", &base_apps(), &ar).contains(&Hit::App("org.ultar.files".into())));
        let en = crate::i18n::translator(Lang::En).unwrap();
        assert!(search("display", &base_apps(), &en).contains(&Hit::Setting("display")));
        assert!(search("lock", &base_apps(), &en).contains(&Hit::Command(Command::Lock)));
        assert!(search("  ", &base_apps(), &en).is_empty());
        assert_eq!(
            search("12*3", &base_apps(), &en),
            vec![Hit::Calc("36".into())]
        );
    }

    #[test]
    fn characters_are_found_by_name_and_the_source_switches_them_off() {
        let en = crate::i18n::translator(Lang::En).unwrap();
        let ar = crate::i18n::translator(Lang::Ar).unwrap();
        let heart = Hit::Character("❤".into());
        assert!(search("heart", &base_apps(), &en).contains(&heart));
        assert!(search("قلب", &base_apps(), &ar).contains(&heart));
        // The source switched off in Settings: no characters.
        let mut sources = Sources::default();
        assert!(sources.set("search.source.characters", false));
        assert!(!search_in("heart", &base_apps(), &en, sources).contains(&heart));
        // Apps still found with characters off.
        assert!(search_in("files", &base_apps(), &en, sources)
            .iter()
            .any(|h| matches!(h, Hit::App(_))));
    }

    #[test]
    fn history_is_offered_when_on_and_gone_when_off() {
        use super::super::history::{History, Record};
        let en = crate::i18n::translator(Lang::En).unwrap();
        let mut history = History::default();
        history.record(Record::Search("weather".into()));
        history.record(Record::App("org.ultar.files".into()));
        let hit = Hit::History(Record::Search("weather".into()));
        let sources = Sources::default();
        assert!(
            search_in_with_history("weather", &base_apps(), &en, sources, &history, None)
                .contains(&hit)
        );
        // The plain search (no history) does not offer it.
        assert!(!search_in("weather", &base_apps(), &en, sources).contains(&hit));
        // Switched off in Settings: no history hits.
        let mut off = Sources::default();
        assert!(off.set("search.history", false));
        assert!(
            !search_in_with_history("weather", &base_apps(), &en, off, &history, None)
                .contains(&hit)
        );
    }

    /// A catalogue with one app not installed (km-office) and one already installed (files,
    /// which the shell names org.ultar.files).
    fn store_fixture() -> Catalog {
        use ultar_catalog::{CatalogApp, Loc, PackagePin, Source};
        let loc = |ar: &str, en: &str| Loc {
            ar: ar.into(),
            en: en.into(),
            de: None,
        };
        let entry = |id: &str, ar: &str, name: &str| CatalogApp {
            id: id.into(),
            name: loc(ar, name),
            summary: loc("s", "s"),
            description: loc("d", "d"),
            publisher: "p".into(),
            category: "office".into(),
            icon: "office".into(),
            source: Source::Ultar,
            version: Some("1.0.0".into()),
            size_download: None,
            size_installed: None,
            file_types: Vec::new(),
            permissions: Vec::new(),
            requires: Vec::new(),
            pin: PackagePin::default(),
        };
        Catalog {
            format_version: ultar_catalog::FORMAT_VERSION,
            generated: None,
            news: None,
            components: Vec::new(),
            apps: vec![
                entry("km-office", "مكتب", "Office"),
                entry("files", "الملفات", "Files"),
            ],
        }
    }

    #[test]
    fn store_apps_are_offered_by_name_and_installed_ones_are_left_out() {
        let en = crate::i18n::translator(Lang::En).unwrap();
        let ar = crate::i18n::translator(Lang::Ar).unwrap();
        let catalog = store_fixture();
        let hit = Hit::Store("km-office".into());
        let sources = Sources::default();
        let find = |query: &str, tr: &Translator| {
            search_in_with_history(
                query,
                &base_apps(),
                tr,
                sources,
                &Default::default(),
                Some(&catalog),
            )
        };
        // Found by its English and its real Arabic name.
        assert!(find("office", &en).contains(&hit));
        assert!(find("مكتب", &ar).contains(&hit));
        // The installed Files app is offered as an app, never again as a Store hit.
        let files = find("files", &en);
        assert!(files.contains(&Hit::App("org.ultar.files".into())));
        assert!(!files.contains(&Hit::Store("files".into())));
    }

    #[test]
    fn the_store_source_switch_gates_the_hits() {
        let en = crate::i18n::translator(Lang::En).unwrap();
        let catalog = store_fixture();
        let hit = Hit::Store("km-office".into());
        let mut off = Sources::default();
        assert!(off.set("search.source.store", false));
        // Switched off in Settings: no Store hits.
        assert!(!search_in_with_history(
            "office",
            &base_apps(),
            &en,
            off,
            &Default::default(),
            Some(&catalog)
        )
        .contains(&hit));
        // No catalogue (no verified cache): nothing offered.
        assert!(!search_in_with_history(
            "office",
            &base_apps(),
            &en,
            Sources::default(),
            &Default::default(),
            None
        )
        .contains(&hit));
    }

    /// OFFEN-PLAN 1.5: what no installed font can draw is not offered (it showed as an empty box).
    #[test]
    fn only_characters_with_a_glyph_are_offered() {
        let en = crate::i18n::translator(Lang::En).unwrap();
        let mut offered = 0;
        for c in super::super::characters::table() {
            let hits = search_in(&c.en, &[], &en, Sources::default());
            let shown = hits.contains(&Hit::Character(c.ch.clone()));
            let can = ultar_ui::text::font_packs::drawable(&c.ch);
            assert!(can || !shown, "{} is offered without a glyph", c.ch);
            offered += usize::from(shown);
        }
        assert!(offered >= 15, "only {offered}");
    }

    #[test]
    fn a_source_switched_off_in_settings_is_not_searched() {
        let ar = crate::i18n::translator(Lang::Ar).unwrap();
        let en = crate::i18n::translator(Lang::En).unwrap();
        let files = Hit::App("org.ultar.files".into());
        let find = |query: &str, tr: &Translator, key: &str| {
            let mut sources = Sources::default();
            assert!(sources.set(key, false), "{key}");
            search_in(query, &base_apps(), tr, sources)
        };
        assert!(!find("الملفات", &ar, "search.source.apps").contains(&files));
        assert!(find("الملفات", &ar, "search.source.commands").contains(&files));
        assert!(!find("display", &en, "search.source.settings").contains(&Hit::Setting("display")));
        assert!(!find("lock", &en, "search.source.commands").contains(&Hit::Command(Command::Lock)));
        assert!(find("12*3", &en, "search.source.calculator").is_empty());
        // Without the Arabic variants only the exact spelling matches.
        assert!(find("الملفات", &ar, "search.arabic_variants").contains(&files));
        assert!(!find("المِلفات", &ar, "search.arabic_variants").contains(&files));
        // The places of the file search are no switch (`OverviewState::follow`).
        assert!(!Sources::default().set("search.file_places", false));
    }
}
