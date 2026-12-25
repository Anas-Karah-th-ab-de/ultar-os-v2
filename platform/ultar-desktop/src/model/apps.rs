//! Apps: the catalog (name, icon), the pinned ones of the bar and the windows that run,
//! grouped per app the way the bar shows them (pinned first, then running ones).

use ultar_i18n::{collation, Translator};
use ultar_surface::proto::ShellWindow;
use ultar_ui::icon::IconId;
use ultar_ui::widgets::Label;

/// Most apps the catalog holds.
pub const MAX_APPS: usize = 256;
/// Most tiles of the bar (the rest is reached through "all apps").
pub const MAX_BAR_TILES: usize = 16;

/// How an app is named.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum AppName {
    /// A catalog key of the base system (`desk.app.files`).
    Key(String),
    /// The name from the app's manifest (data, shown as it is).
    Data(String),
}

/// Categories of the app grid (CLICKS `apps.category`), in the order of its tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Category {
    /// Browsers, mail.
    Internet,
    /// Phone, messages.
    Communication,
    /// Files, editors, terminal, the assistant.
    Tools,
    /// Settings, store.
    System,
}

impl Category {
    /// Every category, in tab order.
    pub const ALL: [Category; 4] = [
        Category::Internet,
        Category::Communication,
        Category::Tools,
        Category::System,
    ];

    /// Catalog key of its name.
    pub const fn key(self) -> &'static str {
        match self {
            Category::Internet => "desk.apps.cat.internet",
            Category::Communication => "desk.apps.cat.communication",
            Category::Tools => "desk.apps.cat.tools",
            Category::System => "desk.apps.cat.system",
        }
    }
}

/// One app of the catalog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppInfo {
    /// Application id (`org.ultar.files`).
    pub id: String,
    /// Its name.
    pub name: AppName,
    /// Its icon.
    pub icon: IconId,
    /// Its category (none: listed under "All" only).
    pub category: Option<Category>,
    /// Part of the base system (cannot be removed).
    pub base: bool,
}

impl AppInfo {
    /// The name as a label.
    pub fn label(&self) -> Label {
        match &self.name {
            AppName::Key(k) => Label::key(k.clone()),
            AppName::Data(d) => Label::data(d),
        }
    }

    /// The name in the current language.
    pub fn display_name(&self, tr: &Translator) -> String {
        match &self.name {
            AppName::Key(k) => tr.t(k).into_owned(),
            AppName::Data(d) => d.clone(),
        }
    }
}

fn base(id: &str, key: &str, icon: IconId, category: Category) -> AppInfo {
    AppInfo {
        id: id.to_owned(),
        name: AppName::Key(key.to_owned()),
        icon,
        category: Some(category),
        base: true,
    }
}

/// Apps of the base system that are not pinned by default.
fn more_base_apps() -> Vec<AppInfo> {
    vec![
        base(
            "org.ultar.assistant",
            "desk.app.assistant",
            IconId::Spark,
            Category::Tools,
        ),
        base(
            "org.ultar.phone",
            "desk.app.phone",
            IconId::Phone,
            Category::Communication,
        ),
        base(
            "org.ultar.camera",
            "desk.app.camera",
            IconId::Video,
            Category::Tools,
        ),
        base(
            "org.ultar.remote",
            "desk.app.remote",
            IconId::Monitor,
            Category::Tools,
        ),
        // Ultar Office (external/ibis-office, package office-suite): documents, workbooks and presentations;
        // the small apps doc and sheet are the phone's only (tools/vm/system-apps.sh)
        base(
            "org.ultar.office-suite",
            "desk.app.office",
            IconId::Office,
            Category::Tools,
        ),
        base(
            "org.ultar.pdf",
            "desk.app.pdf",
            IconId::PlaceDocuments,
            Category::Tools,
        ),
        // the person's events (apps/ultar-calendar)
        base(
            CALENDAR,
            "desk.app.calendar",
            IconId::Calendar,
            Category::Tools,
        ),
    ]
}

/// The media and drive apps of the base system, named in the language like every base app
/// – not "Media", "Images", "Disks" from their ids (UI-UMBAU N3).
fn media_base_apps() -> Vec<AppInfo> {
    vec![
        base(
            "org.ultar.media",
            "desk.app.media",
            IconId::Media,
            Category::Tools,
        ),
        base(
            "org.ultar.images",
            "desk.app.images",
            IconId::KindImage,
            Category::Tools,
        ),
        base(
            "org.ultar.disks",
            "desk.app.disks",
            IconId::Disk,
            Category::System,
        ),
        base(
            "org.ultar.tasks",
            "desk.app.tasks",
            IconId::Chip,
            Category::System,
        ),
        // the handbook to read (apps/ultar-manual, board ManualReader)
        base(
            "org.ultar.manual",
            "desk.app.manual",
            IconId::Book,
            Category::System,
        ),
    ]
}

/// Id of the assistant. It is no package of the launcher (asking the launcher for it ends in
/// "unknown app"): starting it opens the shell's own helper sheet (CLICKS `qs.assistant`,
/// Super+H), and the catalog carries it beside the launcher's apps.
pub const ASSISTANT: &str = "org.ultar.assistant";

/// Id of the Calendar app the calendar sheet opens an appointment in (`calendar://event/<id>`);
/// while the launcher does not list it, the appointments are shown but not offered as buttons.
pub const CALENDAR: &str = "org.ultar.calendar";

/// Every app of the base system the shell names (18): the pinned ones of the bar, the
/// further ones, the media and drive apps.
pub fn all_base_apps() -> Vec<AppInfo> {
    base_apps()
        .into_iter()
        .chain(more_base_apps())
        .chain(media_base_apps())
        .collect()
}

/// The catalog from the launcher's apps (`launcher.list`, as shell ids): each one it reports,
/// then the shell's own assistant, which the launcher never lists – without it the grid, the
/// start surface and the search had no way to the assistant.
pub fn from_launcher(ids: &[String]) -> Vec<AppInfo> {
    let mut out: Vec<AppInfo> = ids
        .iter()
        .take(MAX_APPS - 1)
        .map(|id| installed(id))
        .collect();
    if !out.iter().any(|a| a.id == ASSISTANT) {
        out.push(installed(ASSISTANT));
    }
    out
}

/// An installed app the launcher reports (`launcher.list`): a base app keeps its name,
/// icon and category; any other is named by the last part of its id until its source said more
/// ([`super::faces::dress`]; the launcher's list carries no name, icon or category).
pub fn installed(id: &str) -> AppInfo {
    if let Some(known) = all_base_apps().into_iter().find(|a| a.id == id) {
        return known;
    }
    AppInfo {
        id: id.to_owned(),
        name: AppName::Data(super::faces::name_of_id(id)),
        icon: super::faces::sign(id).unwrap_or(IconId::Apps),
        category: None,
        base: false,
    }
}

/// The apps of the base system the boards show (DESKTOP-SPEC §7.1, §9) with their icons
/// (ICONS.md). The launcher's catalog replaces this list when it is available.
pub fn base_apps() -> Vec<AppInfo> {
    vec![
        base(
            "org.ultar.files",
            "desk.app.files",
            IconId::Folder,
            Category::Tools,
        ),
        base(
            "org.ultar.browser",
            "desk.app.browser",
            IconId::Browser,
            Category::Internet,
        ),
        base(
            "org.ultar.terminal",
            "desk.app.terminal",
            IconId::Terminal,
            Category::Tools,
        ),
        base(
            "org.ultar.editor",
            "desk.app.editor",
            IconId::Editor,
            Category::Tools,
        ),
        base(
            "org.ultar.store",
            "desk.app.store",
            IconId::Bag,
            Category::System,
        ),
        base(
            "org.ultar.settings",
            "desk.app.settings",
            IconId::Gear,
            Category::System,
        ),
    ]
}

/// The pinned apps of the standard bar (boards: Main, DesktopBottom).
pub fn default_pinned() -> Vec<String> {
    base_apps().into_iter().map(|a| a.id).collect()
}

/// One tile of the bar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BarApp {
    /// The app (from the catalog, or made up from the window for unknown ids).
    pub app: AppInfo,
    /// Pinned.
    pub pinned: bool,
    /// Its windows, bottom to top.
    pub windows: Vec<ShellWindow>,
}

impl BarApp {
    /// One of its windows has the focus.
    pub fn active(&self) -> bool {
        self.windows.iter().any(|w| w.focused)
    }

    /// Its window that opened behind the one in use and that nobody has turned to yet (the
    /// newest, when several wait).
    pub fn waiting(&self) -> Option<&ShellWindow> {
        self.windows
            .iter()
            .filter(|w| w.waiting)
            .max_by_key(|w| w.id)
    }
}

/// The app of a window the catalog does not hold (yet): what its id tells, else the window's
/// title.
fn of_window(window: &ShellWindow) -> AppInfo {
    let app = installed(&window.app_id);
    if app.base || app.icon != IconId::Apps {
        return app;
    }
    let name = if window.title.is_empty() {
        window.app_id.clone()
    } else {
        window.title.clone()
    };
    AppInfo {
        id: window.app_id.clone(),
        name: AppName::Data(name),
        icon: IconId::Apps,
        category: None,
        base: false,
    }
}

/// The apps that showed a window `before` and show none `after`, added to `closed` (kept until
/// they show one again); an app that shows a window is taken out.
pub fn closed_apps(closed: &mut Vec<String>, before: &[ShellWindow], after: &[ShellWindow]) {
    let shows = |id: &str| after.iter().any(|w| w.app_id == id);
    closed.retain(|id| !shows(id));
    for w in before {
        if !shows(&w.app_id) && !closed.contains(&w.app_id) {
            closed.push(w.app_id.clone());
        }
    }
}

/// The apps that show a window `after` and showed none `before`, in the order their windows came.
pub fn opened_apps(before: &[ShellWindow], after: &[ShellWindow]) -> Vec<String> {
    let mut new: Vec<&ShellWindow> = after
        .iter()
        .filter(|w| !w.app_id.is_empty() && before.iter().all(|b| b.app_id != w.app_id))
        .collect();
    new.sort_unstable_by_key(|w| w.id);
    let mut apps: Vec<String> = Vec::new();
    for w in new {
        if !apps.contains(&w.app_id) {
            apps.push(w.app_id.clone());
        }
    }
    apps
}

/// The tiles: pinned apps in their order, then apps that run without being pinned, in the
/// order their first window appeared; at most [`MAX_BAR_TILES`].
pub fn bar_apps(pinned: &[String], catalog: &[AppInfo], windows: &[ShellWindow]) -> Vec<BarApp> {
    let mut out: Vec<BarApp> = pinned
        .iter()
        .filter_map(|id| catalog.iter().find(|a| &a.id == id))
        .map(|app| BarApp {
            app: app.clone(),
            pinned: true,
            windows: Vec::new(),
        })
        .collect();
    let mut order: Vec<u32> = windows.iter().map(|w| w.id).collect();
    order.sort_unstable();
    for id in order {
        let Some(w) = windows.iter().find(|w| w.id == id) else {
            continue;
        };
        match out.iter_mut().find(|b| b.app.id == w.app_id) {
            Some(tile) => tile.windows.push(w.clone()),
            None => {
                let app = catalog
                    .iter()
                    .find(|a| a.id == w.app_id)
                    .cloned()
                    .unwrap_or_else(|| of_window(w));
                out.push(BarApp {
                    app,
                    pinned: false,
                    windows: vec![w.clone()],
                });
            }
        }
    }
    out.truncate(MAX_BAR_TILES);
    out
}

/// Catalog key of the neutral name of an app nothing else names ("App").
pub const UNKNOWN_APP_KEY: &str = "desk.app.unknown";

/// Senders of the system that are not apps: id, name, icon.
const SYSTEM_SENDERS: [(&str, &str, IconId); 6] = [
    ("org.ultar.devd", "desk.note.app.devd", IconId::Usb),
    ("org.ultar.power", "desk.note.app.power", IconId::Battery),
    ("org.ultar.shell", "brand.product", IconId::Mark),
    ("org.ultar.update", "desk.note.app.update", IconId::Download),
    ("org.ultar.volumed", "desk.note.app.volumed", IconId::Usb),
    ("org.ultar.session", "desk.note.app.session", IconId::Lock),
];

/// Icon and name of the app `id` wherever the shell names one (notifications, the lock
/// screen, search hits): the launcher's `catalog`, the parts of the system, the base
/// system; anything else reads the neutral "App" – the id itself is never shown.
pub fn named(catalog: &[AppInfo], id: &str) -> (IconId, Label) {
    if let Some(a) = catalog.iter().find(|a| a.id == id) {
        return (a.icon, a.label());
    }
    if let Some((_, key, icon)) = SYSTEM_SENDERS.iter().find(|(s, ..)| *s == id) {
        return (*icon, Label::key(*key));
    }
    all_base_apps()
        .into_iter()
        .find(|a| a.id == id)
        .map_or((IconId::Apps, Label::key(UNKNOWN_APP_KEY)), |a| {
            (a.icon, a.label())
        })
}

/// An Arabic name without its article "ال" (the grid ignores it when sorting, §5.1).
pub fn without_article(name: &str) -> &str {
    // Alef + lam: the article is a rule of the language, not a text to translate.
    match name.strip_prefix("\u{0627}\u{0644}") {
        Some(rest) if rest.chars().count() > 1 => rest,
        _ => name,
    }
}

/// The catalog in alphabetical order of the language (Arabic without the article).
pub fn sorted(catalog: &[AppInfo], tr: &Translator) -> Vec<AppInfo> {
    let mut list: Vec<(collation::CollationKey, AppInfo)> = catalog
        .iter()
        .take(MAX_APPS)
        .map(|a| {
            (
                collation::collation_key(without_article(&a.display_name(tr))),
                a.clone(),
            )
        })
        .collect();
    list.sort_by(|a, b| a.0.cmp(&b.0));
    list.into_iter().map(|(_, a)| a).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ultar_surface::proto::{OutputId, WindowState};

    #[test]
    fn closed_apps_are_those_whose_last_window_went_away() {
        let mut closed = Vec::new();
        let two = [win(1, "a", true), win(2, "a", false), win(3, "b", false)];
        // one of a's two windows goes: a still shows one
        closed_apps(&mut closed, &two, &[win(1, "a", true), win(3, "b", false)]);
        assert!(closed.is_empty());
        // b's only window goes
        closed_apps(
            &mut closed,
            &[win(1, "a", true), win(3, "b", false)],
            &[win(1, "a", true)],
        );
        assert_eq!(closed, ["b"]);
        // a new window of b: not closed any more
        closed_apps(
            &mut closed,
            &[win(1, "a", true)],
            &[win(1, "a", true), win(4, "b", true)],
        );
        assert!(closed.is_empty());
    }

    fn win(id: u32, app: &str, focused: bool) -> ShellWindow {
        ShellWindow {
            id,
            app_id: app.into(),
            title: format!("t{id}"),
            state: WindowState::Normal,
            focused,
            unresponsive: false,
            output: OutputId(0),
            workspace: 0,
            waiting: false,
        }
    }

    #[test]
    fn the_systems_own_apps_are_named_in_the_language() {
        let tr = crate::i18n::translator(ultar_i18n::Lang::Ar).unwrap();
        for id in ["org.ultar.media", "org.ultar.images", "org.ultar.disks"] {
            let name = installed(id).display_name(&tr);
            assert!(
                !name.chars().any(|c| c.is_ascii_alphabetic()),
                "{id}: {name}"
            );
        }
    }

    #[test]
    fn the_launchers_list_keeps_the_assistant_of_the_shell() {
        let ids: Vec<String> = ["org.ultar.files", "org.ultar.phone", "acme.notes"]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        let catalog = from_launcher(&ids);
        let listed: Vec<&str> = catalog.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(
            listed,
            [
                "org.ultar.files",
                "org.ultar.phone",
                "acme.notes",
                ASSISTANT
            ]
        );
        assert!(catalog[3].base && catalog[3].category == Some(Category::Tools));
        // listed by the launcher one day: still once
        let mut with = ids.clone();
        with.push(ASSISTANT.to_owned());
        let once = from_launcher(&with);
        assert_eq!(once.iter().filter(|a| a.id == ASSISTANT).count(), 1);
        // bounded, the assistant included
        let many: Vec<String> = (0..400).map(|i| format!("x.app{i}")).collect();
        assert_eq!(from_launcher(&many).len(), MAX_APPS);
        assert_eq!(all_base_apps().len(), 18);
    }

    #[test]
    fn named_never_shows_the_id() {
        let tr = crate::i18n::translator(ultar_i18n::Lang::Ar).unwrap();
        let name = |id: &str| named(&[], id).1.resolve(&tr).into_owned();
        assert_eq!(name("org.ultar.phone"), tr.t("desk.app.phone"));
        assert_eq!(name("org.ultar.update"), tr.t("desk.note.app.update"));
        let unknown = name("com.example.thing");
        assert!(!unknown.contains("com.example"), "{unknown}");
        assert_eq!(unknown, tr.t(UNKNOWN_APP_KEY));
    }

    #[test]
    fn pinned_first_then_running_grouped_by_app() {
        let catalog = base_apps();
        let pinned = vec!["org.ultar.files".to_owned(), "org.ultar.missing".to_owned()];
        let windows = [
            win(3, "org.ultar.terminal", false),
            win(1, "org.ultar.files", false),
            win(2, "org.ultar.files", true),
            win(4, "com.example.x", false),
        ];
        let tiles = bar_apps(&pinned, &catalog, &windows);
        let ids: Vec<&str> = tiles.iter().map(|t| t.app.id.as_str()).collect();
        assert_eq!(
            ids,
            ["org.ultar.files", "org.ultar.terminal", "com.example.x"]
        );
        assert_eq!(tiles[0].windows.len(), 2);
        assert!(tiles[0].pinned && tiles[0].active());
        assert!(!tiles[1].pinned && !tiles[1].active());
        assert_eq!(tiles[2].app.name, AppName::Data("t4".into()));
        let many: Vec<ShellWindow> = (0..40).map(|i| win(i, &format!("a{i}"), false)).collect();
        assert_eq!(bar_apps(&[], &catalog, &many).len(), MAX_BAR_TILES);
    }

    #[test]
    fn a_running_app_shows_its_own_symbol_before_the_launcher_listed_it() {
        // G1, 24.12.2026: the launcher's list came too early; every app that ran without being
        // pinned had the grid as its symbol and its window's title as its name
        let run = [
            "camera",
            "images",
            "pdf",
            "disks",
            "tasks",
            "manual",
            "office-suite",
        ];
        let windows: Vec<ShellWindow> = (1..)
            .zip(run)
            .map(|(i, id)| win(i, &format!("org.ultar.{id}"), false))
            .chain([win(20, "foreign.exe-paint", false), win(21, "x.y", false)])
            .collect();
        let tiles = bar_apps(&[], &base_apps(), &windows);
        let mut icons: Vec<IconId> = tiles.iter().map(|t| t.app.icon).collect();
        assert_eq!(
            icons.pop(),
            Some(IconId::Apps),
            "nothing is known about this one"
        );
        assert_eq!(icons.last(), Some(&IconId::Windows));
        assert!(!icons.contains(&IconId::Apps), "{icons:?}");
        let names: std::collections::HashSet<&str> = icons.iter().map(|i| i.name()).collect();
        assert_eq!(names.len(), icons.len(), "all differ: {icons:?}");
        assert!(tiles[0].app.base && tiles[0].app.name == AppName::Key("desk.app.camera".into()));
    }

    #[test]
    fn apps_sort_in_the_order_of_the_language() {
        let tr = crate::i18n::translator(ultar_i18n::Lang::En).unwrap();
        let names: Vec<String> = sorted(&base_apps(), &tr)
            .iter()
            .map(|a| a.display_name(&tr))
            .collect();
        let mut expected = names.clone();
        expected.sort();
        assert_eq!(names, expected);
        let ar = crate::i18n::translator(ultar_i18n::Lang::Ar).unwrap();
        let first = sorted(&base_apps(), &ar)[0].display_name(&ar);
        assert!(first.starts_with('ا'), "{first}");
        assert_eq!(default_pinned().len(), 6);
    }
}
